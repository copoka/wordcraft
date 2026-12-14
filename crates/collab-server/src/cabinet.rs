//! The cabinet's commit callback, as the listener uses it.
//!
//! The room never builds the file: the window that holds the lease sends its `.docx` over the wire
//! and the listener hands the bytes to a [`CommitSink`]. A deployment points the sink at the
//! cabinet's callback (an HTTP `PUT`/`POST` with the expected etag); a process that has no cabinet
//! behind it installs [`RefusingSink`] and every commit answers `unavailable`, never a fake
//! success. [`MemoryCabinet`] is the file store the listener's cases commit to: it keeps a version,
//! an etag and the bytes, and refuses a commit whose expected etag is not the current one, the same
//! contract the adapter's in-process `MockCabinet` models.

use std::sync::{Arc, Mutex, MutexGuard};

/// The cabinet's file version and the etag the next commit is checked against.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Committed {
    pub version: u64,
    pub etag: String,
}

/// Why the cabinet did not take the room's file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommitFailureCode {
    /// The cabinet holds a file version this session did not see; nothing was overwritten.
    Conflict,
    /// The callback was not authenticated; retrying cannot help.
    Unauthorized,
    /// The cabinet refused the body as too large.
    TooLarge,
    /// The cabinet or the network failed; the next commit may retry with the same expected etag.
    Unavailable,
    /// Any other answer.
    Refused,
}

/// A refused commit with the cabinet's reason in words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitFailure {
    pub code: CommitFailureCode,
    pub detail: String,
}

impl CommitFailure {
    pub fn new(code: CommitFailureCode, detail: impl Into<String>) -> CommitFailure {
        CommitFailure { code, detail: detail.into() }
    }

    /// The wire code the listener answers a refused commit with.
    pub fn wire_code(&self) -> &'static str {
        match self.code {
            CommitFailureCode::Conflict => "conflict",
            CommitFailureCode::Unauthorized => "unauthorized",
            CommitFailureCode::TooLarge => "too_large",
            CommitFailureCode::Unavailable => "unavailable",
            CommitFailureCode::Refused => "cabinet_refused",
        }
    }
}

/// The cabinet's commit callback: store `file` as the document's next version.
///
/// `expected` is the etag the previous accepted commit returned, or `None` when the session has
/// none. A sink must never overwrite a version the session did not see: a mismatch is
/// [`CommitFailureCode::Conflict`] and stores nothing.
pub trait CommitSink: Send + Sync {
    fn commit(&self, document: &str, file: &[u8], expected: Option<&str>) -> Result<Committed, CommitFailure>;
}

/// A listener with no cabinet behind it: every commit is `unavailable`, and nothing is stored.
pub struct RefusingSink;

impl CommitSink for RefusingSink {
    fn commit(&self, _document: &str, _file: &[u8], _expected: Option<&str>) -> Result<Committed, CommitFailure> {
        Err(CommitFailure::new(CommitFailureCode::Unavailable, "the listener has no cabinet commit callback configured"))
    }
}

/// An in-process file store behind the callback: one version, one etag and the last bytes.
///
/// The cases use it as the cabinet's own file version: it starts at version 1 with etag `"1"` and
/// counts up, exactly as the adapter's `MockCabinet` does.
#[derive(Clone, Debug)]
pub struct MemoryCabinet {
    state: Arc<Mutex<CabinetState>>,
}

#[derive(Debug)]
struct CabinetState {
    version: u64,
    etag: String,
    bytes: Vec<u8>,
}

impl Default for MemoryCabinet {
    fn default() -> MemoryCabinet {
        MemoryCabinet::new()
    }
}

impl MemoryCabinet {
    pub fn new() -> MemoryCabinet {
        MemoryCabinet { state: Arc::new(Mutex::new(CabinetState { version: 1, etag: "1".to_owned(), bytes: Vec::new() })) }
    }

    fn lock(&self) -> MutexGuard<'_, CabinetState> {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn version(&self) -> u64 {
        self.lock().version
    }

    pub fn etag(&self) -> String {
        self.lock().etag.clone()
    }

    pub fn bytes(&self) -> Vec<u8> {
        self.lock().bytes.clone()
    }

    /// The file was edited outside the session: a new version and etag, so the etag a session holds
    /// is stale and its next commit is a conflict.
    pub fn edited_outside(&self) -> Committed {
        let mut state = self.lock();
        state.version = state.version.saturating_add(1);
        state.etag = state.version.to_string();
        Committed { version: state.version, etag: state.etag.clone() }
    }
}

impl CommitSink for MemoryCabinet {
    fn commit(&self, _document: &str, file: &[u8], expected: Option<&str>) -> Result<Committed, CommitFailure> {
        let mut state = self.lock();
        if let Some(expected) = expected
            && expected != state.etag
        {
            return Err(CommitFailure::new(
                CommitFailureCode::Conflict,
                format!("the cabinet holds version {} (etag {}), not the expected {expected}", state.version, state.etag),
            ));
        }
        state.version = state.version.saturating_add(1);
        state.etag = state.version.to_string();
        state.bytes = file.to_vec();
        Ok(Committed { version: state.version, etag: state.etag.clone() })
    }
}
