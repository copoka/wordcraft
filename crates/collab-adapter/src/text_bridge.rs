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
//! The bridge does not drive the document. The structured line still changes the document, and
//! this replica mirrors the character content of the paragraphs so that the room has real text
//! operations from the app, not only from the tests. That is the increment: a later one can make
//! the text line the only author of typed characters.

use std::collections::{BTreeMap, BTreeSet};

use craft_live::{DocumentId, ElementId, ReplicaId, TextId, TextOp};

use crate::edit::{Edit, TextFragment};
use crate::ids::{BlockId, IdMap};
use crate::texts::{TextStore, TextUpdate};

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
}

impl TextBridge {
    /// Seed a bridge from `doc` for the room `document`.
    ///
    /// Every paragraph of the body and of each part gets a text keyed by its stable block id; the
    /// characters are seeded on [`SEED_REPLICA`] in document order, so two replicas that join on
    /// the same base produce the same text state byte for byte. `replica` is the number the relay
    /// grants this peer; authored characters use `replica + 1`.
    pub fn seed(document: impl Into<DocumentId>, replica: u8, doc: &wordcraft_doc::Document) -> TextBridge {
        let mut bridge =
            TextBridge { store: TextStore::new(document), local: ReplicaId(u64::from(replica).saturating_add(1)), next: 0, orders: BTreeMap::new() };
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
            self.next = self.next.saturating_add(1);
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

#[cfg(test)]
mod tests {
    use super::{TextBridge, text_id};
    use crate::edit::{Edit, TextFragment};
    use crate::ids::IdMap;
    use craft_live::DocumentId;
    use wordcraft_doc::Document;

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
}
