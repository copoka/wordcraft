//! Turn the effect of a local engine command into the adapter's own edits.
//!
//! The window runs a command on its document — typing, formatting, a paragraph — the way it does
//! for a single user. When a room is attached, that effect must also reach the replica and, from
//! there, the other windows. This module is the bridge: it compares the document before the
//! command with the document after it and reports the [`Edit`] values that reproduce the difference
//! through the same primitives every replica applies.
//!
//! The comparison is pointer-based. A [`wordcraft_doc::Document`] is a tree of `Arc<Block>`s and a
//! command shares every block it does not change, so an untouched block is the same `Arc` in both
//! images and costs one pointer compare. Text and character/paragraph formatting inside a paragraph
//! become [`Edit::InsertText`], [`Edit::DeleteRange`] and [`Edit::SetFormat`]; a paragraph that
//! appears or disappears becomes [`Edit::InsertBlock`]/[`Edit::RemoveBlock`]; a table whose content
//! changed is replaced whole by [`Edit::ReplaceTable`]. Every edit is addressed by the session ids
//! of the nodes the document already has ([`crate::ids`]) or by ids this replica mints for the
//! nodes it creates, so the editing window and the replica agree on every node's identity.
//!
//! What cannot be reproduced through these primitives — a change to a comment, a tracked revision,
//! a list definition, the style sheet, an inline object, a section break — is refused
//! ([`DiffError::Unsupported`]) instead of being silently dropped: the caller then leaves the
//! document as it was, so two replicas never quietly diverge. A refusal is a statement about this
//! increment, not about the model: the primitives exist, the next increment can carry them.

use std::collections::BTreeMap;
use std::sync::Arc;

use wordcraft_doc::{Block, Blocks, Document, StoryRef};

use crate::edit::{Edit, FormatPatch};
use crate::ids::{BlockId, IdMap, block_node_paths};

/// Why a document difference cannot be expressed as this increment's edits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiffError {
    /// A change the edits do not cover: a comment, a revision, a list, a style, an inline object,
    /// a section break, a block whose kind changed, or several blocks reshuffled at once.
    Unsupported(String),
    /// A paragraph the session has no id for: the replica is not the one the ids were bound to.
    MissingId(String),
    /// This replica has minted every id of its slice and cannot create the node.
    Exhausted,
}

impl std::fmt::Display for DiffError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DiffError::Unsupported(what) => write!(f, "the live session cannot carry {what}"),
            DiffError::MissingId(where_) => write!(f, "no session id for {where_}"),
            DiffError::Exhausted => f.write_str("this replica has no id left to create a node"),
        }
    }
}

impl std::error::Error for DiffError {}

/// The edits that turn `before` into `after`, addressed by `ids`.
///
/// `ids` is the replica's map of the document the command started from; the ids this function
/// mints for nodes the command created are drawn from the same replica's slice and recorded in the
/// edits, so applying them leaves the replica's map in step. Nothing is applied here and `ids` is
/// only advanced by the mint: the caller submits the edits in order.
pub fn diff(before: &Document, after: &Document, ids: &mut IdMap) -> Result<Vec<Edit>, DiffError> {
    out_of_band(before, after)?;
    let mut edits = Vec::new();
    diff_blocks(StoryRef::Body, &before.body, &after.body, ids, &mut edits)?;
    for (&part, old) in &before.parts {
        let Some(new) = after.parts.get(&part) else {
            return Err(DiffError::Unsupported(format!("the removal of part {part}")));
        };
        diff_blocks(StoryRef::Part(part), &old.blocks, &new.blocks, ids, &mut edits)?;
    }
    for part in after.parts.keys() {
        if !before.parts.contains_key(part) {
            return Err(DiffError::Unsupported(format!("the addition of part {part}")));
        }
    }
    Ok(edits)
}

/// Refuse a change outside the stories this increment edits. Everything here is a value a command
/// can change that no [`Edit`] names: rather than lose it, the caller is told to leave the document
/// alone and say so.
fn out_of_band(before: &Document, after: &Document) -> Result<(), DiffError> {
    if !Arc::ptr_eq(&before.styles, &after.styles) {
        return Err(DiffError::Unsupported("a change to the document's styles".into()));
    }
    if !Arc::ptr_eq(&before.numbering, &after.numbering) {
        return Err(DiffError::Unsupported("a change to the document's numbering definitions".into()));
    }
    if before.comments != after.comments {
        return Err(DiffError::Unsupported("a change to a comment".into()));
    }
    if before.revisions != after.revisions {
        return Err(DiffError::Unsupported("a change to a tracked revision".into()));
    }
    if before.settings != after.settings {
        return Err(DiffError::Unsupported("a change to the document's settings".into()));
    }
    if before.core != after.core {
        return Err(DiffError::Unsupported("a change to the document's properties".into()));
    }
    if before.sources != after.sources || before.custom_props != after.custom_props || before.glossary != after.glossary {
        return Err(DiffError::Unsupported("a change to the document's custom parts".into()));
    }
    if before.last_section != after.last_section {
        return Err(DiffError::Unsupported("a change to the last section".into()));
    }
    if before.footnote_separators != after.footnote_separators || before.endnote_separators != after.endnote_separators {
        return Err(DiffError::Unsupported("a change to the note separators".into()));
    }
    if !bytes_equal(&before.media, &after.media) {
        return Err(DiffError::Unsupported("a change to embedded media".into()));
    }
    if !bytes_equal(&before.passthrough, &after.passthrough) {
        return Err(DiffError::Unsupported("a change to a part kept verbatim".into()));
    }
    Ok(())
}

/// Whether two byte maps are the same: same keys and the same shared buffers (a command that does
/// not touch media shares every `Arc`, so equal content elsewhere is not a change of this image).
fn bytes_equal(before: &BTreeMap<String, Arc<Vec<u8>>>, after: &BTreeMap<String, Arc<Vec<u8>>>) -> bool {
    before.len() == after.len() && before.iter().all(|(key, value)| after.get(key).is_some_and(|other| Arc::ptr_eq(value, other)))
}

/// Diff one story's top-level block list.
fn diff_blocks(story: StoryRef, before: &Blocks, after: &Blocks, ids: &mut IdMap, out: &mut Vec<Edit>) -> Result<(), DiffError> {
    let mut prefix = 0usize;
    while prefix < before.len() && prefix < after.len() && Arc::ptr_eq(&before[prefix], &after[prefix]) {
        prefix += 1;
    }
    let mut suffix = 0usize;
    while suffix < before.len().saturating_sub(prefix)
        && suffix < after.len().saturating_sub(prefix)
        && Arc::ptr_eq(&before[before.len() - 1 - suffix], &after[after.len() - 1 - suffix])
    {
        suffix += 1;
    }
    let old_end = before.len() - suffix;
    let new_end = after.len() - suffix;
    let old_mid = old_end - prefix;
    let new_mid = new_end - prefix;
    let paired = old_mid.min(new_mid);

    for i in 0..paired {
        let index = prefix + i;
        if !Arc::ptr_eq(&before[index], &after[index]) {
            diff_block(story, &[Index::of(index)?], &before[index], &after[index], ids, out)?;
        }
    }

    if new_mid > old_mid {
        // The blocks the command added, in order, each anchored after the block that stays before
        // it. The last kept block before the run is named by its id; each added block then anchors
        // the next one.
        let mut anchor = if paired > 0 {
            id_at(ids, story, prefix + paired - 1)?
        } else if prefix > 0 {
            id_at(ids, story, prefix - 1)?
        } else {
            None
        };
        for block in &after[prefix + paired..new_end] {
            let minted = allocate_block(ids, block)?;
            let top = minted.first().copied();
            out.push(Edit::InsertBlock { story, after: anchor, block: Box::new((**block).clone()), ids: minted });
            anchor = top;
        }
    } else if old_mid > new_mid {
        // The blocks the command removed. Addressed by id, the removals are order-independent, and
        // the ids are read from the map of the document before the command, not shifted paths.
        for index in prefix + paired..old_end {
            let id = id_at(ids, story, index)?.ok_or_else(|| DiffError::MissingId(format!("block {index} of {story:?}")))?;
            out.push(Edit::RemoveBlock { block: id });
        }
    }
    Ok(())
}

/// Diff one top-level block that changed in place.
fn diff_block(story: StoryRef, path: &[u32], before: &Block, after: &Block, ids: &mut IdMap, out: &mut Vec<Edit>) -> Result<(), DiffError> {
    match (before, after) {
        (Block::Para(old), Block::Para(new)) => {
            let id = ids.id_for_story(story, path).ok_or_else(|| DiffError::MissingId(format!("paragraph {}", path_text(path))))?;
            if old.section != new.section {
                return Err(DiffError::Unsupported("a section break".into()));
            }
            if old.objects != new.objects {
                return Err(DiffError::Unsupported("an inline object".into()));
            }
            let text_changed = old.text != new.text;
            if let Some((at, len, text)) = text_change(&old.text, &new.text) {
                if len > 0 {
                    out.push(Edit::DeleteRange { block: id, from: at, to: at + len });
                }
                if !text.is_empty() {
                    out.push(Edit::InsertText { block: id, at, text });
                }
            }
            // The inserted characters carry default formatting in the primitive, so the paragraph's
            // run list is set exactly whenever the text moved — even when the run list looks the
            // same, the primitive's result would not.
            let mut patch = FormatPatch::default();
            let mut any = false;
            if text_changed || old.runs != new.runs {
                patch.runs = Some(new.runs.clone());
                any = true;
            }
            if old.mark != new.mark {
                patch.mark = Some(new.mark.clone());
                any = true;
            }
            if old.props != new.props {
                patch.props = Some(new.props.clone());
                any = true;
            }
            if any {
                out.push(Edit::SetFormat { block: id, patch: Box::new(patch) });
            }
            Ok(())
        }
        (Block::Table(old), Block::Table(new)) => {
            if old == new {
                return Ok(());
            }
            let table = ids.id_for_story(story, path).ok_or_else(|| DiffError::MissingId(format!("table {}", path_text(path))))?;
            let mut minted = allocate_block(ids, &Block::Table(new.clone()))?;
            if let Some(first) = minted.first_mut() {
                *first = table;
            }
            out.push(Edit::ReplaceTable { table, content: Box::new(new.clone()), ids: minted });
            Ok(())
        }
        _ => Err(DiffError::Unsupported(format!("the block {} changing kind", path_text(path)))),
    }
}

/// Mint the ids an inserted block's nodes need, in the order [`block_node_paths`] walks them.
fn allocate_block(ids: &mut IdMap, block: &Block) -> Result<Vec<BlockId>, DiffError> {
    ids.allocate_many(block_node_paths(block).len()).map_err(|_| DiffError::Exhausted)
}

/// The id at top-level `index` of `story`, when that block is addressed.
fn id_at(ids: &IdMap, story: StoryRef, index: usize) -> Result<Option<BlockId>, DiffError> {
    Ok(ids.id_for_story(story, &[Index::of(index)?]))
}

/// One block index as a path element, refusing an index the model cannot address.
struct Index;

impl Index {
    fn of(index: usize) -> Result<u32, DiffError> {
        u32::try_from(index).map_err(|_| DiffError::Unsupported(format!("an index past the addressable range: {index}")))
    }
}

/// A short rendering of a path for a refusal's detail.
fn path_text(path: &[u32]) -> String {
    path.iter().map(u32::to_string).collect::<Vec<_>>().join("/")
}

/// The single edit that turns `before` into `after`: the byte offset, how many bytes to remove and
/// the text to insert there. `None` when the strings are equal. The prefix and suffix are cut on
/// character boundaries, so the offset is always a valid insertion point.
fn text_change(before: &str, after: &str) -> Option<(usize, usize, String)> {
    if before == after {
        return None;
    }
    let mut prefix = 0usize;
    let mut left = before.char_indices().peekable();
    let mut right = after.char_indices().peekable();
    while let (Some(&(at, a)), Some(&(_, b))) = (left.peek(), right.peek()) {
        if a != b {
            break;
        }
        prefix = at + a.len_utf8();
        left.next();
        right.next();
    }
    // The suffix is what both tails share after the prefix.
    let before_tail = &before[prefix..];
    let after_tail = &after[prefix..];
    let mut suffix = 0usize;
    let mut a_chars = before_tail.char_indices().rev();
    let mut b_chars = after_tail.char_indices().rev();
    while let (Some((at_a, ca)), Some((_, cb))) = (a_chars.next(), b_chars.next()) {
        if ca != cb {
            break;
        }
        suffix = before_tail.len() - at_a;
    }
    let removed = before.len() - prefix - suffix;
    let inserted = after[prefix..after.len() - suffix].to_owned();
    Some((prefix, removed, inserted))
}

/// Run `apply` on a copy of `before` (with a fresh map) and compare its text — a convenience for
/// the module's own tests and any caller that wants to prove two images agree before submitting.
#[cfg(test)]
fn reproduces(before: &Document, ids: &IdMap, edits: &[Edit], after: &Document) -> bool {
    let mut doc = before.clone();
    let mut map = ids.clone();
    for edit in edits {
        if crate::edit::apply(&mut doc, &mut map, edit).is_err() {
            return false;
        }
    }
    for story in [StoryRef::Body].into_iter().chain(before.parts.keys().map(|id| StoryRef::Part(*id))) {
        if doc.plain_text(story) != after.plain_text(story) {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use wordcraft_doc::props::CharProps;

    fn bind(doc: &Document) -> IdMap {
        IdMap::bind(doc, 1)
    }

    /// Typing one character into the first paragraph is one insert at the caret, and applying it
    /// to a copy reproduces the typed document.
    #[test]
    fn a_typed_character_is_one_insert() {
        let before = Document::from_text("Hello");
        let canonical = bind(&before);
        let mut after = before.clone();
        after.insert_text(&wordcraft_doc::Pos::body(0, 0), "Hi ", &CharProps::default()).expect("the primitive inserts");
        let mut ids = canonical.clone();
        let edits = diff(&before, &after, &mut ids).expect("a typed character is expressible");
        assert!(matches!(edits.first(), Some(Edit::InsertText { .. })), "{edits:?}");
        assert!(!edits.iter().any(|edit| matches!(edit, Edit::DeleteRange { .. })), "typing removes nothing: {edits:?}");
        assert!(reproduces(&before, &canonical, &edits, &after), "the edit reproduces the typed text");
    }

    /// Deleting a span inside a paragraph is one delete of exactly that span.
    #[test]
    fn a_deleted_span_is_one_range() {
        let before = Document::from_text("Hello world");
        let canonical = bind(&before);
        let mut after = before.clone();
        after.delete_range(&wordcraft_doc::Pos::body(0, 0), &wordcraft_doc::Pos::body(0, 6)).expect("the primitive deletes");
        let mut ids = canonical.clone();
        let edits = diff(&before, &after, &mut ids).expect("a deletion is expressible");
        assert!(edits.iter().any(|edit| matches!(edit, Edit::DeleteRange { from: 0, to: 6, .. })), "{edits:?}");
        assert!(reproduces(&before, &canonical, &edits, &after));
    }

    /// Making text bold changes the runs and no text; the edit carries the exact new run list.
    #[test]
    fn a_format_change_carries_the_runs() {
        let before = Document::from_text("Hello");
        let canonical = bind(&before);
        let mut after = before.clone();
        {
            let para = after.para_mut(StoryRef::Body, &wordcraft_doc::Path(vec![0])).expect("the paragraph");
            for run in &mut para.runs {
                run.props.bold = Some(true);
            }
            para.touch();
        }
        let mut ids = canonical.clone();
        let edits = diff(&before, &after, &mut ids).expect("formatting is expressible");
        assert!(edits.iter().any(|edit| matches!(edit, Edit::SetFormat { .. })), "{edits:?}");
        assert!(reproduces(&before, &canonical, &edits, &after));
    }

    /// An untouched document is no edit at all.
    #[test]
    fn callers_can_also_pass_through() {
        let before = Document::from_text("Hello");
        let mut ids = bind(&before);
        let edits = diff(&before, &before.clone(), &mut ids).expect("nothing changed");
        assert!(edits.is_empty(), "{edits:?}");
    }

    /// A change to a comment is refused, not silently dropped.
    #[test]
    fn a_comment_change_is_refused() {
        let before = Document::from_text("Hello");
        let mut ids = bind(&before);
        let mut after = before.clone();
        after.comments.insert(1, wordcraft_doc::Comment::default());
        let error = diff(&before, &after, &mut ids).expect_err("a comment is not a text edit here");
        assert!(matches!(error, DiffError::Unsupported(_)), "{error:?}");
    }
}
