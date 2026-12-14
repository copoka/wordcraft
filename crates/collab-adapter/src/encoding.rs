//! The app's [`Edit`] on the wire: one versioned JSON envelope and the scope names the room's
//! lock table holds.
//!
//! The shared envelope (`wordcraft-collab-wire`) carries a command as opaque bytes and a scope
//! string; it never parses either. This module is the adapter's half: [`encode_edit`] turns the
//! app's intent into a versioned envelope with the base version it was built on, and
//! [`decode_edit`] refuses anything it does not know rather than guessing. A body a peer wrote with
//! another version of the app is a refusal, not a half-applied edit.
//!
//! The scope names are not a second encoding: [`Edit::scopes`] already names the paragraph or the
//! table shape two writes must be ordered by. [`wire_scopes`] spells those names for the listener's
//! lock table and [`body_scope`] picks the one the command body carries. A structural edit has no
//! scope; it is addressed by the ids it carries, so its body uses [`EDIT_SCOPE`].
//!
//! The payload is JSON because every value an [`Edit`] carries is a document type that already
//! round-trips through serde (`Run`, `InlineObject`, `Block`, `Table`, `Comment`, `Revision`);
//! adding a binary codec would be a second serializer of the same model. The envelope is versioned
//! so a later change can add a field without a peer mistaking one form for the other.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::edit::{Edit, Scope};

/// The scope a body without its own scope holds: the cabinet's edit scope, also used by the
/// in-process contract wrapper.
pub const EDIT_SCOPE: &str = "wordcraft:edit";

/// The envelope version this build writes and reads. An envelope with another version is refused:
/// a peer that does not know the form must not guess how to apply it.
pub const ENVELOPE_VERSION: u8 = 1;

/// The envelope one command body carries.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Envelope {
    /// The form's version, [`ENVELOPE_VERSION`].
    v: u8,
    /// The adapter version the author had applied when it built the edit.
    base: u64,
    edit: Edit,
}

/// Why an edit body was not read: the bytes are not this envelope, or its version is another
/// build's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EncodingError {
    /// The bytes are not the envelope's JSON.
    Json(String),
    /// The envelope names a form this build does not read.
    Version(u8),
}

impl fmt::Display for EncodingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EncodingError::Json(detail) => write!(f, "the edit body is not the envelope's JSON: {detail}"),
            EncodingError::Version(version) => write!(f, "the edit body is version {version}, this build reads {ENVELOPE_VERSION}"),
        }
    }
}

impl std::error::Error for EncodingError {}

/// Encode `edit`, built on `base`, as the bytes a command body carries.
pub fn encode_edit(edit: &Edit, base: u64) -> Result<Vec<u8>, EncodingError> {
    serde_json::to_vec(&Envelope { v: ENVELOPE_VERSION, base, edit: edit.clone() }).map_err(|error| EncodingError::Json(error.to_string()))
}

/// Decode a command body into the edit it carries and the version it was built on.
pub fn decode_edit(bytes: &[u8]) -> Result<(u64, Edit), EncodingError> {
    let envelope: Envelope = serde_json::from_slice(bytes).map_err(|error| EncodingError::Json(error.to_string()))?;
    if envelope.v != ENVELOPE_VERSION {
        return Err(EncodingError::Version(envelope.v));
    }
    Ok((envelope.base, envelope.edit))
}

/// The lock-table names the edits' scopes are ordered by, sorted and without repeats.
pub fn wire_scopes(edit: &Edit) -> Vec<String> {
    let mut names: Vec<String> = edit.scopes().into_iter().map(scope_name).collect();
    names.sort_unstable();
    names.dedup();
    names
}

/// The one scope a command body carries: the first of the edit's scopes, or [`EDIT_SCOPE`] for an
/// edit that has none.
pub fn body_scope(edit: &Edit) -> String {
    wire_scopes(edit).into_iter().next().unwrap_or_else(|| EDIT_SCOPE.to_owned())
}

/// The lock-table name of one adapter scope.
pub fn scope_name(scope: Scope) -> String {
    match scope {
        Scope::Paragraph(block) => format!("wordcraft:paragraph:{}", block.0),
        Scope::Shape(block) => format!("wordcraft:shape:{}", block.0),
    }
}

#[cfg(test)]
mod tests {
    use super::{EDIT_SCOPE, EncodingError, body_scope, decode_edit, encode_edit, wire_scopes};
    use crate::edit::{Edit, Scope};
    use crate::ids::BlockId;

    fn insert(block: u32, at: usize, text: &str) -> Edit {
        Edit::InsertText { block: BlockId(block), at, text: text.into() }
    }

    #[test]
    fn an_edit_round_trips_with_the_base_it_was_built_on() {
        let edit = insert(7, 3, "hi");
        let bytes = encode_edit(&edit, 4).expect("the edit encodes");
        assert_eq!(decode_edit(&bytes), Ok((4, edit)));
    }

    #[test]
    fn an_unknown_envelope_version_is_refused_rather_than_guessed() {
        let bytes = encode_edit(&insert(1, 0, "x"), 0).expect("the edit encodes");
        let mut value: serde_json::Value = serde_json::from_slice(&bytes).expect("the envelope is JSON");
        value["v"] = serde_json::Value::from(9);
        let other = serde_json::to_vec(&value).expect("the envelope encodes");
        assert_eq!(decode_edit(&other), Err(EncodingError::Version(9)));
    }

    #[test]
    fn bytes_that_are_not_the_envelope_are_refused() {
        assert!(matches!(decode_edit(b"[1,2,3]"), Err(EncodingError::Json(_))));
    }

    #[test]
    fn body_scope_names_the_paragraph_and_falls_back_for_structural_edits() {
        let edit = insert(7, 0, "hi");
        assert_eq!(wire_scopes(&edit), vec!["wordcraft:paragraph:7".to_owned()]);
        assert_eq!(body_scope(&edit), "wordcraft:paragraph:7");
        assert_eq!(wire_scopes(&Edit::RemoveBlock { block: BlockId(3) }), Vec::<String>::new());
        assert_eq!(body_scope(&Edit::RemoveBlock { block: BlockId(3) }), EDIT_SCOPE);
        assert_eq!(super::scope_name(Scope::Shape(BlockId(2))), "wordcraft:shape:2");
    }
}
