//! The window's authoring side of the lock-free `Texts` line.
//!
//! A [`DocSession`](crate::session::DocSession) carries the room's structured edits and passes a
//! `crdt.*` body through untouched: the adapter never translates a document command into text
//! operations, because the shared layer owns the character engine ([`craft_live::Texts`]). This
//! module is the missing half the increments owed: the window's own bridge from its paragraph text
//! to the `TextOp`s the room sequences beside the edit line.
//!
//! The rules are the ones the rest of the adapter already obeys:
//!
//! - **The base text is seeded once.** Every paragraph of the document a replica joins on gets a
//!   [`TextId`] keyed by its stable [`BlockId`] (`block:<id>`), and its characters are seeded with
//!   one reserved replica, the highest (`ReplicaId(u64::MAX)`), so every replica numbers the base
//!   identically and an authored character sorts before the seeded one it follows. A
//!   character created later is minted by its author on its own replica ([`IdMap::replica`] + 1,
//!   keeping `0` for the seed) and travels on the text line.
//! - **Offsets are mapped against the pre-command reading.** A local [`Edit::InsertText`] or
//!   [`Edit::DeleteRange`] names a byte offset into the paragraph *before* the command ran. The
//!   caller passes that reading; the bridge refuses to map an offset when its own reading differs
//!   (a structural change it did not follow), so the text line falls behind rather than moving a
//!   character to the wrong place. The document line is always authoritative.
//! - **Applying is idempotent.** Every local operation is merged into the replica immediately, and
//!   a remote entry is merged on arrival; the engine deduplicates a repeat and reorders safely, so
//!   a replay leaves the reading where it was.
//!
//! The bridge is the projection between a replica's document and the room's text line. Typed
//! characters have one author — the text line: a typing change is applied to the local document and
//! its paragraph difference goes out as `TextOp`s, never as a second textual structured edit.
//! Structural changes (a restored block, a comment marker, a paragraph insertion) still travel on
//! the structured line, and [`TextBridge::reconcile`] carries the characters they bring onto the
//! text line so both lines read the same document. [`TextBridge::project`] is the other direction:
//! a replica applies the merged text reading to its document, so a peer's typed characters reach
//! the page without a structured edit at all.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use craft_live::{DocumentId, ElementId, ReplicaId, TextId, TextOp};

use crate::edit::{Edit, TextFragment, apply, paragraph_paths};
use crate::ids::{BlockId, IdMap};
use crate::texts::{TextStore, TextUpdate};
use wordcraft_doc::{Blocks, Document, Path, Pos, StoryRef};

/// Why the text line could not bring a paragraph into the document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProjectError {
    /// The document primitive refused the change.
    Apply(String),
}

impl fmt::Display for ProjectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProjectError::Apply(detail) => write!(f, "the text line could not change the document: {detail}"),
        }
    }
}

impl std::error::Error for ProjectError {}

/// The replica the base text is seeded on. It is the **highest** replica, not `0`, because the
/// reference engine orders siblings by [`ElementId`] (replica, then counter): a character authored
/// on a real peer must sort *before* the seeded character that follows its anchor, or an insert in
/// the middle of the base text would land after the whole seeded run. A real peer's element ids use
/// `replica + 1`, so a seed character and an authored character never share an id.
const SEED_REPLICA: ReplicaId = ReplicaId(u64::MAX);

/// The stable text identity of one paragraph, keyed by the block id every replica numbers alike.
pub fn text_id(block: BlockId) -> TextId {
    TextId::new(format!("block:{block}"))
}

/// One paragraph's characters, ordered the way [`craft_live::RgaEngine`] renders them.
///
/// The engine keeps the state opaque; the bridge reconstructs the same pre-order it uses (children
/// sorted by [`ElementId`], tombstones skipped) from the operations so it can turn a byte offset
/// into the element a new insert anchors after and the elements a delete names.
#[derive(Default)]
struct Order {
    children: BTreeMap<Option<ElementId>, BTreeSet<ElementId>>,
    chars: BTreeMap<ElementId, char>,
    deleted: BTreeSet<ElementId>,
}

impl Order {
    fn insert(&mut self, id: ElementId, after: Option<ElementId>, scalar: char) {
        self.chars.entry(id).or_insert(scalar);
        self.children.entry(after).or_default().insert(id);
    }

    fn delete(&mut self, id: ElementId) {
        self.deleted.insert(id);
    }

    /// Every element, in RGA pre-order.
    fn ordered(&self) -> Vec<ElementId> {
        let mut out = Vec::new();
        let mut stack: Vec<ElementId> = match self.children.get(&None) {
            Some(roots) => roots.iter().rev().copied().collect(),
            None => Vec::new(),
        };
        while let Some(id) = stack.pop() {
            out.push(id);
            if let Some(kids) = self.children.get(&Some(id)) {
                stack.extend(kids.iter().rev().copied());
            }
        }
        out
    }

    /// The elements of the characters that read, in order.
    fn visible(&self) -> Vec<ElementId> {
        self.ordered().into_iter().filter(|id| !self.deleted.contains(id)).collect()
    }

    /// The reading of the text.
    fn text(&self) -> String {
        let mut out = String::new();
        for id in self.ordered() {
            if !self.deleted.contains(&id)
                && let Some(scalar) = self.chars.get(&id)
            {
                out.push(*scalar);
            }
        }
        out
    }
}

/// One replica's authoring bridge: the paragraph characters as `TextOp`s on the room's text line.
pub struct TextBridge {
    store: TextStore,
    /// The replica this bridge mints authored characters on: the relay's replica + 1.
    local: ReplicaId,
    /// The next element counter for authored characters; element ids are scoped by the text.
    next: u64,
    orders: BTreeMap<TextId, Order>,
    /// Texts that received a merged update and may need projecting into the document. A paragraph
    /// the document changed through a structured edit is not here until the line's own update
    /// arrives, so a projection never undoes a structured change that is still in flight.
    dirty: BTreeSet<TextId>,
}

impl TextBridge {
    /// Seed a bridge from `doc` for the room `document`.
    ///
    /// Every paragraph of the body and of each part gets a text keyed by its stable block id; the
    /// characters are seeded on [`SEED_REPLICA`] in document order, so two replicas that join on
    /// the same base produce the same text state byte for byte. `replica` is the number the relay
    /// grants this peer; authored characters use `replica + 1`.
    pub fn seed(document: impl Into<DocumentId>, replica: u8, doc: &wordcraft_doc::Document) -> TextBridge {
        // Authored counters start at the top and only decrease, so a fresh character is the first
        // child of its anchor and an insertion sorts before the author's earlier character that
        // currently follows that anchor (the RGA sibling order key is the element id).
        let mut bridge = TextBridge {
            store: TextStore::new(document),
            local: ReplicaId(u64::from(replica).saturating_add(1)),
            next: u64::MAX,
            orders: BTreeMap::new(),
            dirty: BTreeSet::new(),
        };
        let ids = IdMap::bind(doc, 0);
        let mut counter = 0u64;
        bridge.seed_blocks(wordcraft_doc::StoryRef::Body, &doc.body, &ids, 0, &mut counter);
        for (&part, data) in &doc.parts {
            bridge.seed_blocks(wordcraft_doc::StoryRef::Part(part), &data.blocks, &ids, 0, &mut counter);
        }
        bridge
    }

    /// The text this replica reads for `block`, when the bridge has it.
    pub fn text(&self, block: BlockId) -> Option<String> {
        self.orders.get(&text_id(block)).map(Order::text)
    }

    /// The store below, so a caller can inspect a text's state or read a text id directly.
    pub fn store(&self) -> &TextStore {
        &self.store
    }

    /// The replica authored characters are minted on.
    pub fn local_replica(&self) -> ReplicaId {
        self.local
    }

    fn seed_blocks(&mut self, story: wordcraft_doc::StoryRef, blocks: &wordcraft_doc::Blocks, ids: &IdMap, depth: usize, counter: &mut u64) {
        let mut path = Vec::new();
        self.seed_children(story, blocks, ids, &mut path, depth, counter);
    }

    fn seed_children(
        &mut self,
        story: wordcraft_doc::StoryRef,
        blocks: &wordcraft_doc::Blocks,
        ids: &IdMap,
        path: &mut Vec<u32>,
        depth: usize,
        counter: &mut u64,
    ) {
        if depth > wordcraft_doc::table::MAX_TABLE_DEPTH {
            return;
        }
        for (index, block) in blocks.iter().enumerate() {
            let Ok(at) = u32::try_from(index) else { continue };
            path.push(at);
            if let Some(id) = ids.id_for_story(story, path) {
                match block.as_ref() {
                    wordcraft_doc::Block::Para(para) => self.seed_text(text_id(id), &para.text, counter),
                    wordcraft_doc::Block::Table(table) => self.seed_rows(story, &table.rows, ids, path, depth.saturating_add(1), counter),
                }
            }
            path.pop();
        }
    }

    fn seed_rows(
        &mut self,
        story: wordcraft_doc::StoryRef,
        rows: &[wordcraft_doc::Row],
        ids: &IdMap,
        table_path: &mut Vec<u32>,
        depth: usize,
        counter: &mut u64,
    ) {
        if depth > wordcraft_doc::table::MAX_TABLE_DEPTH {
            return;
        }
        for (r, row) in rows.iter().enumerate() {
            let Ok(rr) = u32::try_from(r) else { continue };
            table_path.push(rr);
            for (c, cell) in row.cells.iter().enumerate() {
                let Ok(cc) = u32::try_from(c) else { continue };
                table_path.push(cc);
                self.seed_children(story, &cell.blocks, ids, table_path, depth, counter);
                table_path.pop();
            }
            table_path.pop();
        }
    }

    fn seed_text(&mut self, text: TextId, value: &str, counter: &mut u64) {
        let order = self.orders.entry(text.clone()).or_default();
        self.store.ensure_text(&text);
        let mut after = None;
        for scalar in value.chars() {
            let id = ElementId { replica: SEED_REPLICA, counter: *counter };
            *counter = counter.saturating_add(1);
            order.insert(id, after, scalar);
            self.store.merge(&TextUpdate { text: text.clone(), op: TextOp::Insert { id, after, text: scalar } });
            after = Some(id);
        }
    }

    /// Merge one remote or local update into the replica and its order model.
    pub fn merge(&mut self, update: &TextUpdate) {
        self.store.merge(update);
        let order = self.orders.entry(update.text.clone()).or_default();
        match update.op {
            TextOp::Insert { id, after, text } => order.insert(id, after, text),
            TextOp::Delete { id } => order.delete(id),
        }
        self.dirty.insert(update.text.clone());
    }

    /// The text operations that bring the bridge to the paragraphs this command changed, already
    /// merged into the bridge.
    ///
    /// `before`/`ids_before` and `after`/`ids_after` are the local images around one command (one
    /// edit or a run of edits). Only blocks whose text differs between the two are reconciled, so a
    /// peer's change that happened to be replayed meanwhile is never minted a second time: the
    /// characters a structural edit brings — a restored block, a comment marker, a paragraph
    /// insertion — are authored here once, and a typed change is authored here and nowhere else.
    pub fn reconcile(&mut self, before: &Document, ids_before: &IdMap, after: &Document, ids_after: &IdMap) -> Vec<TextUpdate> {
        let before_texts = paragraph_texts(before, ids_before);
        let mut updates = Vec::new();
        let mut seen = BTreeSet::new();
        for (block, story, path) in paragraph_entries(after, ids_after) {
            let Some(para) = after.para(story, &Path(path)) else { continue };
            let id = text_id(block);
            seen.insert(id.clone());
            let changed = before_texts.get(&block).map(String::as_str) != Some(para.text.as_str()) || !self.orders.contains_key(&id);
            if changed {
                updates.extend(self.reconcile_text(&id, &para.text));
            }
        }
        let gone: Vec<TextId> = self.orders.keys().filter(|id| !seen.contains(*id)).cloned().collect();
        for id in gone {
            if self.orders.get(&id).is_some_and(|order| !order.visible().is_empty()) {
                updates.extend(self.reconcile_text(&id, ""));
            }
        }
        updates
    }

    /// Bring the document's paragraph texts to what this replica reads on the text line.
    ///
    /// A typed character reaches a peer only as a `TextOp`; this is where it lands on the page.
    /// Each changed paragraph gets the minimal delete/insert through the document's own primitives,
    /// and an insertion takes the formatting in effect at its offset. A difference that would add
    /// or remove an inline object is left for the structured line, whose edit already carries it.
    pub fn project(&mut self, doc: &mut Document, ids: &mut IdMap) -> Result<usize, ProjectError> {
        let targets = paragraph_entries(doc, ids);
        let mut changed = 0usize;
        for (block, story, path) in targets {
            let id = text_id(block);
            if !self.dirty.contains(&id) {
                continue;
            }
            let Some(desired) = self.text(block) else { continue };
            let Some(para) = doc.para(story, &Path(path.clone())) else { continue };
            if para.text == desired {
                self.dirty.remove(&id);
                continue;
            }
            let (prefix, end, inserted) = byte_change(&para.text, &desired);
            let removed = para.text.get(prefix..end).unwrap_or_default();
            if inserted.contains('\u{FFFC}') || removed.contains('\u{FFFC}') {
                // An object placeholder arrives or leaves with its structured edit; projecting it
                // as plain text would drop the object. Keep the text dirty until the document
                // line has caught up and the readings agree.
                continue;
            }
            if end > prefix {
                apply(doc, ids, &Edit::DeleteRange { block, from: prefix, to: end }).map_err(|error| ProjectError::Apply(error.to_string()))?;
            }
            if !inserted.is_empty() {
                let props = doc.para(story, &Path(path.clone())).map(|para| para.props_at(prefix).clone()).unwrap_or_default();
                doc.insert_text(&Pos::new(story, Path(path), prefix), &inserted, &props).map_err(|error| ProjectError::Apply(error.to_string()))?;
            }
            self.dirty.remove(&id);
            changed = changed.saturating_add(1);
        }
        Ok(changed)
    }

    fn reconcile_text(&mut self, text: &TextId, desired: &str) -> Vec<TextUpdate> {
        if !self.orders.contains_key(text) {
            self.orders.entry(text.clone()).or_default();
            self.store.ensure_text(text);
            return self.mint_inserts(text, 0, desired);
        }
        let current = self.orders.get(text).map(Order::text).unwrap_or_default();
        if current == desired {
            return Vec::new();
        }
        let old: Vec<char> = current.chars().collect();
        let new: Vec<char> = desired.chars().collect();
        let mut prefix = 0usize;
        while prefix < old.len() && prefix < new.len() && old[prefix] == new[prefix] {
            prefix = prefix.saturating_add(1);
        }
        let mut suffix = 0usize;
        while suffix < old.len().saturating_sub(prefix)
            && suffix < new.len().saturating_sub(prefix)
            && old[old.len().saturating_sub(1).saturating_sub(suffix)] == new[new.len().saturating_sub(1).saturating_sub(suffix)]
        {
            suffix = suffix.saturating_add(1);
        }
        let new_mid: String = new[prefix..new.len().saturating_sub(suffix)].iter().collect();
        let visible = self.orders.get(text).map(Order::visible).unwrap_or_default();
        let end = old.len().saturating_sub(suffix).min(visible.len());
        let start = prefix.min(end);
        let doomed: Vec<ElementId> = visible[start..end].to_vec();
        let mut updates = Vec::new();
        for id in doomed {
            let op = TextOp::Delete { id };
            self.merge(&TextUpdate { text: text.clone(), op });
            updates.push(TextUpdate { text: text.clone(), op });
        }
        updates.extend(self.mint_inserts(text, prefix, &new_mid));
        updates
    }

    /// The text operations a local [`Edit`] contributes, in order, already merged into the bridge.
    ///
    /// `before` is the paragraph's stored text in the window's document before the command ran.
    /// For the first edit of a command that touches a block (`first`), the bridge verifies its own
    /// reading is exactly `before`; when it is not, the offsets cannot be trusted and the edit
    /// contributes nothing, so the text line falls behind the structured line rather than moving a
    /// character. A later edit of the same command maps its offset against the bridge's current
    /// reading (the diff builds the delete and the insert of one block against the same prefix).
    /// Edits that carry no character content (formatting, structure, revisions) contribute nothing.
    pub fn observe(&mut self, edit: &Edit, before: Option<&str>, first: bool) -> Vec<TextUpdate> {
        match edit {
            Edit::InsertText { block, at, text } => self.insert_text(*block, *at, text, before, first),
            Edit::InsertFragment { block, at, fragment } => self.insert_fragment(*block, *at, fragment, before, first),
            Edit::DeleteRange { block, from, to } => self.delete_range(*block, *from, *to, before, first),
            Edit::InsertParagraph { id, text, .. } => self.insert_paragraph(*id, text),
            _ => Vec::new(),
        }
    }

    fn insert_paragraph(&mut self, block: BlockId, text: &str) -> Vec<TextUpdate> {
        let id = text_id(block);
        self.orders.entry(id.clone()).or_default();
        self.store.ensure_text(&id);
        self.mint_inserts(&id, 0, text)
    }

    fn insert_text(&mut self, block: BlockId, at: usize, text: &str, before: Option<&str>, first: bool) -> Vec<TextUpdate> {
        let Some(current) = self.verified(block, before, first) else { return Vec::new() };
        let Some(index) = char_index(&current, at) else { return Vec::new() };
        let id = text_id(block);
        self.orders.entry(id.clone()).or_default();
        self.mint_inserts(&id, index, text)
    }

    fn insert_fragment(&mut self, block: BlockId, at: usize, fragment: &TextFragment, before: Option<&str>, first: bool) -> Vec<TextUpdate> {
        let Some(current) = self.verified(block, before, first) else { return Vec::new() };
        let Some(index) = char_index(&current, at) else { return Vec::new() };
        let id = text_id(block);
        self.orders.entry(id.clone()).or_default();
        self.mint_inserts(&id, index, &fragment.text)
    }

    fn delete_range(&mut self, block: BlockId, from: usize, to: usize, before: Option<&str>, first: bool) -> Vec<TextUpdate> {
        let Some(current) = self.verified(block, before, first) else { return Vec::new() };
        let (Some(first_char), Some(end)) = (char_index(&current, from), char_index(&current, to)) else { return Vec::new() };
        if first_char > end {
            return Vec::new();
        }
        let id = text_id(block);
        let visible = self.orders.get(&id).map(Order::visible).unwrap_or_default();
        if end > visible.len() {
            return Vec::new();
        }
        let doomed: Vec<ElementId> = visible[first_char..end].to_vec();
        let mut updates = Vec::with_capacity(doomed.len());
        for element in doomed {
            let op = TextOp::Delete { id: element };
            self.merge(&TextUpdate { text: id.clone(), op });
            updates.push(TextUpdate { text: id.clone(), op });
        }
        updates
    }

    /// The bridge's current reading of `block`, after verifying it matches the command's first
    /// pre-reading when this is the first edit of the command to touch the block.
    fn verified(&self, block: BlockId, before: Option<&str>, first: bool) -> Option<String> {
        let current = self.text(block)?;
        if first && before != Some(current.as_str()) {
            return None;
        }
        Some(current)
    }

    fn mint_inserts(&mut self, text: &TextId, index: usize, value: &str) -> Vec<TextUpdate> {
        let visible = self.orders.get(text).map(Order::visible).unwrap_or_default();
        if index > visible.len() {
            return Vec::new();
        }
        let mut after = if index == 0 { None } else { Some(visible[index - 1]) };
        let mut updates = Vec::new();
        for scalar in value.chars() {
            let id = ElementId { replica: self.local, counter: self.next };
            self.next = self.next.saturating_sub(1);
            let op = TextOp::Insert { id, after, text: scalar };
            self.merge(&TextUpdate { text: text.clone(), op });
            updates.push(TextUpdate { text: text.clone(), op });
            after = Some(id);
        }
        updates
    }
}

/// The scalar index of byte offset `at` in `text`, when `at` is a character boundary inside it.
fn char_index(text: &str, at: usize) -> Option<usize> {
    if at > text.len() || !text.is_char_boundary(at) {
        return None;
    }
    Some(text[..at].chars().count())
}

/// Every paragraph of the document's stories with its session id: the body and each part, tables
/// included.
fn paragraph_entries(doc: &Document, ids: &IdMap) -> Vec<(BlockId, StoryRef, Vec<u32>)> {
    let mut entries = Vec::new();
    let mut stories: Vec<(StoryRef, &Blocks)> = vec![(StoryRef::Body, &doc.body)];
    for (&part, data) in &doc.parts {
        stories.push((StoryRef::Part(part), &data.blocks));
    }
    for (story, blocks) in stories {
        for path in paragraph_paths(blocks) {
            if let Some(block) = ids.id_for_story(story, &path) {
                entries.push((block, story, path));
            }
        }
    }
    entries
}

/// The paragraph texts of `doc`, keyed by their session ids.
fn paragraph_texts(doc: &Document, ids: &IdMap) -> BTreeMap<BlockId, String> {
    let mut texts = BTreeMap::new();
    for (block, story, path) in paragraph_entries(doc, ids) {
        if let Some(para) = doc.para(story, &Path(path)) {
            texts.insert(block, para.text.clone());
        }
    }
    texts
}

/// The minimal byte change from `current` to `desired`: the shared prefix length, the byte offset
/// where the removed span ends, and the inserted text.
fn byte_change(current: &str, desired: &str) -> (usize, usize, String) {
    let old: Vec<char> = current.chars().collect();
    let new: Vec<char> = desired.chars().collect();
    let mut prefix = 0usize;
    while prefix < old.len() && prefix < new.len() && old[prefix] == new[prefix] {
        prefix = prefix.saturating_add(1);
    }
    let mut suffix = 0usize;
    while suffix < old.len().saturating_sub(prefix)
        && suffix < new.len().saturating_sub(prefix)
        && old[old.len().saturating_sub(1).saturating_sub(suffix)] == new[new.len().saturating_sub(1).saturating_sub(suffix)]
    {
        suffix = suffix.saturating_add(1);
    }
    let prefix_bytes: usize = old[..prefix].iter().map(|scalar| scalar.len_utf8()).sum();
    let suffix_bytes: usize = old[old.len().saturating_sub(suffix)..].iter().map(|scalar| scalar.len_utf8()).sum();
    let end_bytes = current.len().saturating_sub(suffix_bytes);
    let inserted: String = new[prefix..new.len().saturating_sub(suffix)].iter().collect();
    (prefix_bytes, end_bytes, inserted)
}

#[cfg(test)]
mod tests {
    use super::{TextBridge, text_id};
    use crate::edit::{CommentAnchor, Edit, TextFragment, apply};
    use crate::ids::IdMap;
    use craft_live::DocumentId;
    use wordcraft_doc::props::CharProps;
    use wordcraft_doc::{Block, Comment, Document, Paragraph, Path, Pos, StoryRef};

    fn seeded(text: &str, replica: u8) -> (Document, TextBridge) {
        let doc = Document::from_text(text);
        let bridge = TextBridge::seed(DocumentId::new("doc"), replica, &doc);
        (doc, bridge)
    }

    #[test]
    fn two_replicas_seed_the_same_base_text() {
        let (doc, alice) = seeded("hello world", 1);
        let bob = TextBridge::seed(DocumentId::new("doc"), 2, &doc);
        let block = IdMap::bind(&doc, 0).id_at(0).expect("the paragraph");
        assert_eq!(alice.text(block).as_deref(), Some("hello world"));
        assert_eq!(bob.text(block).as_deref(), Some("hello world"));
        assert_eq!(alice.store().snapshot(&text_id(block)), bob.store().snapshot(&text_id(block)), "the seed is byte-identical");
    }

    #[test]
    fn a_typing_run_and_a_delete_move_the_bridge() {
        let (doc, mut bridge) = seeded("hello", 1);
        let block = IdMap::bind(&doc, 0).id_at(0).expect("the paragraph");
        let typed = bridge.observe(&Edit::InsertText { block, at: 5, text: " world".into() }, Some("hello"), true);
        assert_eq!(typed.len(), 6, "one operation per inserted scalar");
        assert_eq!(bridge.text(block).as_deref(), Some("hello world"));
        let deleted = bridge.observe(&Edit::DeleteRange { block, from: 5, to: 11 }, Some("hello world"), true);
        assert_eq!(deleted.len(), 6);
        assert_eq!(bridge.text(block).as_deref(), Some("hello"));
    }

    #[test]
    fn a_mid_text_insert_lands_at_its_anchor() {
        let (doc, mut bridge) = seeded("Hello", 1);
        let block = IdMap::bind(&doc, 0).id_at(0).expect("the paragraph");
        // The diff's actual shape for "Hello" → "Hi Hello": no delete, an insert after the shared
        // prefix. The authored characters must sort before the seeded character they follow, or
        // the engine would append them after the whole seeded run.
        let ops = bridge.observe(&Edit::InsertText { block, at: 1, text: "i H".into() }, Some("Hello"), true);
        assert_eq!(ops.len(), 3);
        assert_eq!(bridge.text(block).as_deref(), Some("Hi Hello"));
    }

    #[test]
    fn a_fragment_restores_the_deleted_text() {
        let (doc, mut bridge) = seeded("hi", 1);
        let block = IdMap::bind(&doc, 0).id_at(0).expect("the paragraph");
        let fragment = TextFragment { text: " there".into(), runs: Vec::new(), objects: Vec::new() };
        let ops = bridge.observe(&Edit::InsertFragment { block, at: 2, fragment: Box::new(fragment) }, Some("hi"), true);
        assert_eq!(ops.len(), 6);
        assert_eq!(bridge.text(block).as_deref(), Some("hi there"));
    }

    #[test]
    fn an_offset_against_a_stale_reading_is_refused() {
        let (doc, mut bridge) = seeded("hello", 1);
        let block = IdMap::bind(&doc, 0).id_at(0).expect("the paragraph");
        let refusal = bridge.observe(&Edit::InsertText { block, at: 5, text: "!".into() }, Some("HELLO"), true);
        assert!(refusal.is_empty(), "a reading the bridge does not hold maps no offset");
        assert_eq!(bridge.text(block).as_deref(), Some("hello"), "the bridge did not move");
    }

    #[test]
    fn a_remote_entry_merges_in_either_order() {
        let (doc, mut alice) = seeded("", 1);
        let mut bob = TextBridge::seed(DocumentId::new("doc"), 2, &doc);
        let block = IdMap::bind(&doc, 0).id_at(0).expect("the paragraph");
        let from_alice = alice.observe(&Edit::InsertText { block, at: 0, text: "abc".into() }, Some(""), true);
        let from_bob = bob.observe(&Edit::InsertText { block, at: 0, text: "XY".into() }, Some(""), true);
        for entry in from_alice.iter().chain(from_bob.iter()) {
            bob.merge(entry);
            alice.merge(entry);
        }
        assert_eq!(alice.text(block), bob.text(block), "both replicas read the same text");
        // A replay changes nothing.
        for entry in from_bob.iter().rev().chain(from_alice.iter()) {
            alice.merge(entry);
        }
        assert_eq!(alice.text(block), bob.text(block));
    }

    #[test]
    fn a_remote_delete_of_a_seed_character_is_named_by_id() {
        let (doc, mut alice) = seeded("abc", 1);
        let mut bob = TextBridge::seed(DocumentId::new("doc"), 2, &doc);
        let block = IdMap::bind(&doc, 0).id_at(0).expect("the paragraph");
        let ops = alice.observe(&Edit::DeleteRange { block, from: 0, to: 1 }, Some("abc"), true);
        assert_eq!(ops.len(), 1);
        for entry in &ops {
            bob.merge(entry);
        }
        assert_eq!(bob.text(block).as_deref(), Some("bc"));
        assert_eq!(alice.text(block), bob.text(block));
    }

    #[test]
    fn a_typed_change_is_authored_on_the_line_and_projects_into_a_peer_document() {
        let base = Document::from_text("hello");
        let ids = IdMap::bind(&base, 0);
        let block = ids.id_at(0).expect("the paragraph");
        let mut alice = TextBridge::seed(DocumentId::new("doc"), 1, &base);
        let mut bob = TextBridge::seed(DocumentId::new("doc"), 2, &base);
        let mut after = base.clone();
        after.insert_text(&Pos::body(0, 0), "Hi ", &CharProps::default()).expect("the characters land");
        let updates = alice.reconcile(&base, &ids, &after, &ids);
        assert_eq!(updates.len(), 3, "one text operation per typed scalar, and nothing structured");
        for update in &updates {
            bob.merge(update);
        }
        assert_eq!(bob.text(block).as_deref(), Some("Hi hello"));
        let mut bob_doc = base.clone();
        let mut bob_ids = ids.clone();
        assert_eq!(bob.project(&mut bob_doc, &mut bob_ids).expect("the text line reaches the page"), 1);
        assert_eq!(bob_doc.para(StoryRef::Body, &Path(vec![0])).map(|para| para.text.clone()), Some("Hi hello".into()));
        assert_eq!(bob_doc.plain_text(StoryRef::Body), "Hi hello");
    }

    #[test]
    fn reconcile_carries_a_restored_block_and_a_comment_marker_onto_the_line() {
        let base = Document::from_text("hello");
        let ids = IdMap::bind(&base, 0);
        let block = ids.id_at(0).expect("the paragraph");
        let mut bridge = TextBridge::seed(DocumentId::new("doc"), 1, &base);

        let mut after = base.clone();
        let mut after_ids = ids.clone();
        let restored = after_ids.allocate_many(1).expect("one id");
        apply(
            &mut after,
            &mut after_ids,
            &Edit::InsertBlock {
                story: StoryRef::Body,
                after: Some(block),
                block: Box::new(Block::Para(Paragraph::with_text("restored", CharProps::default()))),
                ids: restored.clone(),
            },
        )
        .expect("the block is restored");
        let updates = bridge.reconcile(&base, &ids, &after, &after_ids);
        assert_eq!(updates.len(), 8, "the restored block's characters are carried onto the line");
        assert_eq!(bridge.text(restored[0]).as_deref(), Some("restored"));

        let mut with_comment = after.clone();
        let mut comment_ids = after_ids.clone();
        let node = comment_ids.allocate_many(1).expect("the comment paragraph id");
        let comment = Comment { author: "ann".into(), date: "2026-12-14T00:00:00Z".into(), part: 1, ..Comment::default() };
        let blocks = vec![wordcraft_doc::para_block(Paragraph::with_text("note", CharProps::default()))];
        let anchors = vec![CommentAnchor { block, at: 1, end: false }, CommentAnchor { block, at: 4, end: true }];
        apply(
            &mut with_comment,
            &mut comment_ids,
            &Edit::InsertComment { id: 1, comment: Box::new(comment), blocks: Box::new(blocks), ids: node.clone(), anchors },
        )
        .expect("the comment is inserted");
        bridge.reconcile(&after, &after_ids, &with_comment, &comment_ids);
        let marked = with_comment.para(StoryRef::Body, &Path(vec![0])).expect("the paragraph").text.clone();
        assert!(marked.contains('\u{FFFC}'), "the markers are in the paragraph's stored text");
        assert_eq!(bridge.text(block), Some(marked), "the markers reach the text line");
        assert_eq!(bridge.text(node[0]).as_deref(), Some("note"), "the comment story's text is on the line");
    }
}
