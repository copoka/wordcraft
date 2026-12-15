//! The cabinet's commit callback, as the listener uses it.
//!
//! The room never builds the file: the window that holds the lease sends its `.docx` over the wire
//! and the listener hands the bytes to a [`CommitSink`]. A deployment points the sink at the
//! cabinet's callback (an HTTP `PUT`/`POST` with the expected etag); a process that has no cabinet
//! behind it installs [`RefusingSink`] and every commit answers `unavailable`, never a fake
//! success. [`MemoryCabinet`] is the file store the listener's cases commit to: it keeps a version,
//! an etag and the bytes, and refuses a commit whose expected etag is not the current one, the same
//! contract the adapter's in-process `MockCabinet` models.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use serde::Deserialize;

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

    /// Commit the document from a reference the cabinet issued for a file the window staged
    /// there. The default refuses `unavailable`: a sink that has no way to resolve a reference
    /// must say so, never accept and store nothing.
    fn commit_reference(&self, _document: &str, _reference: &str, _size: usize, _expected: Option<&str>) -> Result<Committed, CommitFailure> {
        Err(CommitFailure::new(CommitFailureCode::Unavailable, "the cabinet commit callback does not accept a commit by reference"))
    }
}

/// A listener with no cabinet behind it: every commit is `unavailable`, and nothing is stored.
pub struct RefusingSink;

impl CommitSink for RefusingSink {
    fn commit(&self, _document: &str, _file: &[u8], _expected: Option<&str>) -> Result<Committed, CommitFailure> {
        Err(CommitFailure::new(CommitFailureCode::Unavailable, "the listener has no cabinet commit callback configured"))
    }

    fn commit_reference(&self, _document: &str, _reference: &str, _size: usize, _expected: Option<&str>) -> Result<Committed, CommitFailure> {
        Err(CommitFailure::new(CommitFailureCode::Unavailable, "the listener has no cabinet commit callback configured for a reference"))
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

/// How long a cabinet callback exchange may take in total.
const COMMIT_TIMEOUT: Duration = Duration::from_secs(30);
/// The longest answer head or body this sink reads from the cabinet.
const MAX_ANSWER_HEAD: usize = 64 * 1024;
const MAX_ANSWER_BODY: usize = 64 * 1024;

/// The cabinet's HTTP commit callback: the listener's [`CommitSink`] over the cabinet's own URL.
///
/// `base_url` is the cabinet's file-content endpoint root (`http://host:port/api/v1/files`); a
/// commit is `PUT {base_url}/{document}/content` with the `.docx` as the body,
/// `Content-Type: application/vnd.openxmlformats-officedocument.wordprocessingml.document` and
/// `If-Match: {expected}` when the window already holds an etag. The cabinet answers `200`/`201`
/// with `{"version": N, "etag": "..."}`; `409` is [`CommitFailureCode::Conflict`], `401`/`403`
/// [`CommitFailureCode::Unauthorized`], `413` [`CommitFailureCode::TooLarge`], a `5xx` or an
/// unreachable callback [`CommitFailureCode::Unavailable`], and any other answer
/// [`CommitFailureCode::Refused`]. The sink never stores anything itself.
#[derive(Clone, Debug)]
pub struct HttpCabinetSink {
    host: String,
    port: u16,
    base_path: String,
    timeout: Duration,
}

impl HttpCabinetSink {
    /// A callback for `base_url`; only plain `http://` is spoken here.
    pub fn new(base_url: &str) -> Result<HttpCabinetSink, String> {
        let rest = base_url.strip_prefix("http://").ok_or_else(|| format!("the cabinet callback URL must start with http:// (got {base_url:?})"))?;
        let (authority, path) = match rest.split_once('/') {
            Some((authority, path)) => (authority, format!("/{}", path.trim_matches('/'))),
            None => (rest, String::new()),
        };
        if authority.is_empty() {
            return Err("the cabinet callback URL has no host".to_owned());
        }
        let (host, port) = split_authority(authority)?;
        Ok(HttpCabinetSink { host, port, base_path: path.trim_end_matches('/').to_owned(), timeout: COMMIT_TIMEOUT })
    }

    /// Replace the exchange timeout (the tests point their local callback at a short one).
    pub fn with_timeout(mut self, timeout: Duration) -> HttpCabinetSink {
        self.timeout = timeout;
        self
    }

    /// One `PUT` exchange: the status and the answer body.
    fn exchange(
        &self,
        target: &str,
        body: &[u8],
        expected: Option<&str>,
        content_type: Option<&str>,
        extra: &[(&str, &str)],
    ) -> Result<(u16, Vec<u8>), CommitFailure> {
        let addresses: Vec<_> = (self.host.as_str(), self.port)
            .to_socket_addrs()
            .map_err(|error| CommitFailure::new(CommitFailureCode::Unavailable, format!("the cabinet callback address does not resolve: {error}")))?
            .collect();
        let mut last_error = None;
        let mut socket = None;
        for address in addresses {
            match TcpStream::connect_timeout(&address, self.timeout) {
                Ok(stream) => {
                    socket = Some(stream);
                    break;
                }
                Err(error) => last_error = Some(error),
            }
        }
        let mut socket = socket.ok_or_else(|| {
            let reason = last_error.map(|error| error.to_string()).unwrap_or_else(|| "no address".to_owned());
            CommitFailure::new(CommitFailureCode::Unavailable, format!("the cabinet callback cannot be reached: {reason}"))
        })?;
        socket.set_read_timeout(Some(self.timeout)).map_err(unavailable)?;
        socket.set_write_timeout(Some(self.timeout)).map_err(unavailable)?;
        let host_header = if self.port == 80 { self.host.clone() } else { format!("{}:{}", self.host, self.port) };
        let mut head = format!("PUT {target} HTTP/1.1\r\nHost: {host_header}\r\n");
        if let Some(content_type) = content_type {
            head.push_str(&format!("Content-Type: {content_type}\r\n"));
        }
        head.push_str(&format!("Content-Length: {}\r\n", body.len()));
        if let Some(expected) = expected {
            head.push_str(&format!("If-Match: {expected}\r\n"));
        }
        for (name, value) in extra {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        head.push_str("Connection: close\r\n\r\n");
        socket.write_all(head.as_bytes()).map_err(unavailable)?;
        socket.write_all(body).map_err(unavailable)?;
        socket.flush().map_err(unavailable)?;

        let mut raw = Vec::new();
        let head_end = loop {
            if raw.len() > MAX_ANSWER_HEAD {
                return Err(CommitFailure::new(CommitFailureCode::Refused, "the cabinet's answer head is larger than the limit"));
            }
            let mut buffer = [0u8; 4096];
            let read = socket.read(&mut buffer).map_err(unavailable)?;
            if read == 0 {
                return Err(CommitFailure::new(CommitFailureCode::Unavailable, "the cabinet closed the connection before answering the commit"));
            }
            raw.extend_from_slice(&buffer[..read]);
            if let Some(index) = raw.windows(4).position(|window| window == b"\r\n\r\n") {
                break index + 4;
            }
        };
        let head = String::from_utf8_lossy(&raw[..head_end]).into_owned();
        let mut lines = head.split("\r\n");
        let status_line = lines.next().unwrap_or("");
        let mut parts = status_line.split_whitespace();
        let version = parts.next().unwrap_or("");
        let status = parts.next().unwrap_or("");
        if !version.starts_with("HTTP/") {
            return Err(CommitFailure::new(CommitFailureCode::Refused, format!("the cabinet answered {status_line:?}, which is not HTTP")));
        }
        let status: u16 = status
            .parse()
            .map_err(|_| CommitFailure::new(CommitFailureCode::Refused, format!("the cabinet's status line is not a status: {status_line:?}")))?;
        let mut content_length = None;
        for line in lines {
            if let Some((name, value)) = line.split_once(':')
                && name.trim().eq_ignore_ascii_case("content-length")
            {
                content_length = value.trim().parse::<usize>().ok();
            }
        }
        if content_length.is_some_and(|length| length > MAX_ANSWER_BODY) {
            return Err(CommitFailure::new(CommitFailureCode::Refused, "the cabinet's answer body is larger than the limit"));
        }
        let mut answer = raw[head_end..].to_vec();
        if let Some(length) = content_length {
            while answer.len() < length {
                let mut buffer = [0u8; 4096];
                let read = socket.read(&mut buffer).map_err(unavailable)?;
                if read == 0 {
                    break;
                }
                answer.extend_from_slice(&buffer[..read]);
            }
            answer.truncate(length);
        } else {
            loop {
                if answer.len() > MAX_ANSWER_BODY {
                    return Err(CommitFailure::new(CommitFailureCode::Refused, "the cabinet's answer body is larger than the limit"));
                }
                let mut buffer = [0u8; 4096];
                let read = socket.read(&mut buffer).map_err(unavailable)?;
                if read == 0 {
                    break;
                }
                answer.extend_from_slice(&buffer[..read]);
            }
        }
        Ok((status, answer))
    }
}

impl HttpCabinetSink {
    /// What a callback status means as the window's refusal vocabulary.
    fn answer(status: u16, body: &[u8]) -> Result<Committed, CommitFailure> {
        let detail = || answer_detail(body);
        match status {
            200 | 201 => {
                #[derive(Deserialize)]
                struct Answer {
                    version: u64,
                    etag: String,
                }
                let answer: Answer = serde_json::from_slice(body).map_err(|error| {
                    CommitFailure::new(CommitFailureCode::Refused, format!("the cabinet's commit answer is not {{version, etag}}: {error}"))
                })?;
                Ok(Committed { version: answer.version, etag: answer.etag })
            }
            409 => Err(CommitFailure::new(CommitFailureCode::Conflict, format!("the cabinet answered 409 Conflict: {}", detail()))),
            401 | 403 => Err(CommitFailure::new(CommitFailureCode::Unauthorized, format!("the cabinet answered {status}: {}", detail()))),
            413 => Err(CommitFailure::new(CommitFailureCode::TooLarge, format!("the cabinet answered 413: {}", detail()))),
            410 | 415 => {
                Err(CommitFailure::new(CommitFailureCode::Unavailable, format!("the cabinet cannot take the commit ({status}): {}", detail())))
            }
            500..=599 => Err(CommitFailure::new(CommitFailureCode::Unavailable, format!("the cabinet answered {status}: {}", detail()))),
            other => Err(CommitFailure::new(CommitFailureCode::Refused, format!("the cabinet answered {other}: {}", detail()))),
        }
    }
}

/// The content type of the `.docx` the callback receives inline.
const DOCX_CONTENT_TYPE: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";

impl CommitSink for HttpCabinetSink {
    fn commit(&self, document: &str, file: &[u8], expected: Option<&str>) -> Result<Committed, CommitFailure> {
        let target = format!("{}/{}/content", self.base_path, percent_encode(document));
        let (status, body) = self.exchange(&target, file, expected, Some(DOCX_CONTENT_TYPE), &[])?;
        HttpCabinetSink::answer(status, &body)
    }

    fn commit_reference(&self, document: &str, reference: &str, size: usize, expected: Option<&str>) -> Result<Committed, CommitFailure> {
        if reference.is_empty()
            || reference.len() > wordcraft_collab_wire::frame::MAX_COMMIT_REFERENCE
            || reference.bytes().any(|byte| !(0x21..=0x7e).contains(&byte))
        {
            return Err(CommitFailure::new(
                CommitFailureCode::Refused,
                format!("the commit reference must be 1..={} visible ASCII bytes", wordcraft_collab_wire::frame::MAX_COMMIT_REFERENCE),
            ));
        }
        let target = format!("{}/{}/content", self.base_path, percent_encode(document));
        let size = size.to_string();
        let extra = [("X-Wordcraft-Reference", reference), ("X-Wordcraft-Reference-Size", size.as_str())];
        let (status, body) = self.exchange(&target, &[], expected, None, &extra)?;
        HttpCabinetSink::answer(status, &body)
    }
}

fn unavailable(error: std::io::Error) -> CommitFailure {
    CommitFailure::new(CommitFailureCode::Unavailable, format!("the cabinet callback failed: {error}"))
}

fn answer_detail(body: &[u8]) -> String {
    String::from_utf8_lossy(body).trim().chars().take(240).collect()
}

/// Split an authority into host and port, understanding bracketed IPv6 and an absent port.
fn split_authority(authority: &str) -> Result<(String, u16), String> {
    let (host, port) = if let Some(rest) = authority.strip_prefix('[') {
        let (host, tail) = rest.split_once(']').ok_or_else(|| "the cabinet callback URL has an unclosed IPv6 host".to_owned())?;
        let port = match tail {
            "" => 80,
            _ => tail
                .strip_prefix(':')
                .ok_or_else(|| "the cabinet callback URL has trailing text after the IPv6 host".to_owned())?
                .parse::<u16>()
                .map_err(|_| "the cabinet callback URL has a port that is not a number".to_owned())?,
        };
        (host.to_owned(), port)
    } else {
        match authority.rsplit_once(':') {
            Some((host, port)) => {
                (host.to_owned(), port.parse::<u16>().map_err(|_| "the cabinet callback URL has a port that is not a number".to_owned())?)
            }
            None => (authority.to_owned(), 80),
        }
    };
    if host.is_empty() {
        return Err("the cabinet callback URL has no host".to_owned());
    }
    Ok((host, port))
}

/// Percent-encode one path segment: everything but the RFC 3986 unreserved characters.
fn percent_encode(segment: &str) -> String {
    let mut encoded = String::with_capacity(segment.len());
    for byte in segment.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}
