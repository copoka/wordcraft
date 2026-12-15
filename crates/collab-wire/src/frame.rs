//! The JSON frames a client and the room speak, and the RFC 6455 helpers both sides write them
//! with. A frame carries an opaque [`Body`] as base64; neither the envelope nor this crate parses a
//! command or a text operation.

use std::fmt;
use std::io::{self, Read, Write};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use craft_live::{Body, Entry, Frame, Join, Joined, Lock, Peer, Role, Scope, Sequence, SessionId};
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};

pub const TEXT: u8 = 0x1;
pub const BINARY: u8 = 0x2;
pub const CLOSE: u8 = 0x8;
pub const PING: u8 = 0x9;
pub const PONG: u8 = 0xA;

/// The size cap a frame is checked against before its payload is allocated.
pub const MAX_FRAME: usize = 1 << 20;

/// The largest `.docx` a single commit frame can carry: base64 and the envelope must still fit
/// [`MAX_FRAME`]. A larger file travels in [`ClientMsg::CommitChunk`] frames, each carrying at most
/// [`MAX_COMMIT_CHUNK`] raw bytes; the client sends one `Commit` frame for a small file and the
/// begin/chunk/end sequence for a larger one.
pub const MAX_COMMIT_FILE: usize = MAX_FRAME / 4 * 3 - 4096;

/// The most raw bytes one chunk of a chunked commit carries: base64 and the envelope stay inside
/// [`MAX_FRAME`] with the same margin as [`MAX_COMMIT_FILE`].
pub const MAX_COMMIT_CHUNK: usize = MAX_COMMIT_FILE;

/// The largest `.docx` a chunked commit may carry in total. The listener bounds the assembly buffer
/// by this; a larger file is carried by reference (`ClientMsg::CommitRef`) through the cabinet
/// instead of inline, or refused `too_large` when no reference is given.
pub const MAX_COMMIT_TOTAL: usize = 16 * 1024 * 1024;

/// The longest reference a commit by reference may carry: visible ASCII only, so it is safe as a
/// header value to the cabinet's callback.
pub const MAX_COMMIT_REFERENCE: usize = 2048;

/// The `101` answer to a client's upgrade request. The method, path and headers were checked.
pub fn upgrade_response(key: &str) -> String {
    format!("HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n", accept_key(key))
}

/// RFC 6455 §4.2.2: SHA-1 of the client key and the fixed GUID, base64.
pub fn accept_key(client_key: &str) -> String {
    let mut hasher = Sha1::new();
    hasher.update(client_key.as_bytes());
    hasher.update(b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11");
    STANDARD.encode(hasher.finalize())
}

pub fn write_frame(stream: &mut impl Write, opcode: u8, payload: &[u8]) -> io::Result<()> {
    let mut frame = Vec::with_capacity(payload.len() + 10);
    frame.push(0x80 | opcode);
    let length = payload.len();
    if length < 126 {
        frame.push(length as u8);
    } else if length <= usize::from(u16::MAX) {
        frame.push(126);
        frame.extend_from_slice(&(length as u16).to_be_bytes());
    } else {
        frame.push(127);
        frame.extend_from_slice(&(length as u64).to_be_bytes());
    }
    frame.extend_from_slice(payload);
    stream.write_all(&frame)
}

/// One whole client frame. `None` is the poll window elapsing before a frame started; a frame that
/// exceeds `max`, claims to be unmasked or is fragmented is an error, and the caller closes.
pub fn read_frame(stream: &mut impl Read, max: usize) -> io::Result<Option<(u8, Vec<u8>)>> {
    let mut head = [0u8; 2];
    if !read_or_idle(stream, &mut head)? {
        return Ok(None);
    }
    let fin = head[0] & 0x80 != 0;
    let opcode = head[0] & 0x0f;
    if head[1] & 0x80 == 0 || (!fin && opcode < CLOSE) {
        return Err(io::Error::from(io::ErrorKind::InvalidData));
    }
    let length = match head[1] & 0x7f {
        126 => {
            let mut extended = [0u8; 2];
            read_full(stream, &mut extended)?;
            usize::from(u16::from_be_bytes(extended))
        }
        127 => {
            let mut extended = [0u8; 8];
            read_full(stream, &mut extended)?;
            usize::try_from(u64::from_be_bytes(extended)).map_err(|_| io::Error::from(io::ErrorKind::InvalidData))?
        }
        short => usize::from(short),
    };
    if length > max {
        return Err(io::Error::from(io::ErrorKind::InvalidData));
    }
    let mut mask = [0u8; 4];
    read_full(stream, &mut mask)?;
    let mut payload = vec![0u8; length];
    read_full(stream, &mut payload)?;
    for (index, byte) in payload.iter_mut().enumerate() {
        *byte ^= mask[index % 4];
    }
    Ok(Some((opcode, payload)))
}

fn read_or_idle(stream: &mut impl Read, buffer: &mut [u8]) -> io::Result<bool> {
    loop {
        match stream.read(buffer) {
            Ok(0) => return Err(io::Error::from(io::ErrorKind::UnexpectedEof)),
            Ok(read) => return read_full(stream, &mut buffer[read..]).map(|()| true),
            Err(error) if is_idle(&error) => return Ok(false),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        }
    }
}

fn read_full(stream: &mut impl Read, buffer: &mut [u8]) -> io::Result<()> {
    let mut filled = 0;
    while filled < buffer.len() {
        match stream.read(&mut buffer[filled..]) {
            Ok(0) => return Err(io::Error::from(io::ErrorKind::UnexpectedEof)),
            Ok(read) => filled += read,
            Err(error) if is_idle(&error) || error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

fn is_idle(error: &io::Error) -> bool {
    matches!(error.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut)
}

/// What a client asks the room. `Join` is the first frame on every socket.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMsg {
    Join {
        token: String,
        display: String,
        #[serde(default)]
        resume: Resume,
    },
    Acquire {
        scope: String,
        #[serde(default = "default_ttl_ms")]
        ttl_ms: u64,
    },
    Refresh {
        scope: String,
        #[serde(default = "default_ttl_ms")]
        ttl_ms: u64,
    },
    Release {
        scope: String,
    },
    Submit {
        body: WireBody,
    },
    /// Publish the room's `.docx` to the cabinet. The listener holds no document model, so the
    /// window that holds the lease builds the file and sends it; `expected` is the etag the last
    /// accepted commit returned. Only a session holding the document's lease may commit.
    Commit {
        expected: Option<String>,
        file: String,
    },
    /// The first frame of a chunked commit: the file is `total` bytes, sent in `CommitChunk`
    /// frames and finished by `CommitEnd`. The listener checks the role and the total here, holds
    /// the bytes for this connection only, and calls the cabinet once at the end.
    CommitBegin {
        expected: Option<String>,
        total: usize,
    },
    /// One chunk of a chunked commit: base64 of at most [`MAX_COMMIT_CHUNK`] bytes, in order.
    CommitChunk {
        data: String,
    },
    /// The last frame of a chunked commit: the assembled file must be the declared total.
    CommitEnd,
    /// Commit the room's `.docx` by reference instead of inline: `reference` is the cabinet's own
    /// opaque link to the staged file and `size` its byte length. No file bytes cross the room;
    /// the listener hands the reference to the cabinet callback. A sink that cannot resolve a
    /// reference refuses `unavailable` explicitly.
    CommitRef {
        expected: Option<String>,
        reference: String,
        size: usize,
    },
    Presence {
        kind: String,
        payload: String,
    },
    Leave,
    Ping,
}

fn default_ttl_ms() -> u64 {
    30_000
}

/// Where a joining client says its state already is.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "from", rename_all = "snake_case")]
pub enum Resume {
    #[default]
    New,
    After {
        sequence: u64,
    },
    Session {
        session: String,
    },
}

impl Resume {
    pub fn to_join(&self) -> Join {
        match self {
            Resume::New => Join::New,
            Resume::After { sequence } => Join::After(Sequence(*sequence)),
            Resume::Session { session } => Join::Session(SessionId::new(session.clone())),
        }
    }
}

/// An opaque body on the wire. The payload is base64; the room never reads it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "form", rename_all = "snake_case")]
pub enum WireBody {
    Command { scope: String, payload: String },
    Crdt { kind: String, payload: String },
    Frame { payload: String },
}

impl WireBody {
    pub fn from_body(body: &Body) -> WireBody {
        match body {
            Body::Command { scope, payload } => WireBody::Command { scope: scope.as_str().to_owned(), payload: STANDARD.encode(payload) },
            Body::Crdt { kind, payload } => WireBody::Crdt { kind: kind.clone(), payload: STANDARD.encode(payload) },
            Body::Frame(frame) => WireBody::Frame { payload: STANDARD.encode(frame.bytes()) },
        }
    }

    pub fn to_body(&self) -> Result<Body, FrameError> {
        let decode = |payload: &str| STANDARD.decode(payload).map_err(|_| FrameError::Payload);
        Ok(match self {
            WireBody::Command { scope, payload } => Body::Command { scope: Scope::new(scope.clone()), payload: decode(payload)? },
            WireBody::Crdt { kind, payload } => Body::Crdt { kind: kind.clone(), payload: decode(payload)? },
            WireBody::Frame { payload } => Body::Frame(Frame::new(decode(payload)?)),
        })
    }
}

/// What the room answers a client.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMsg {
    Joined {
        session: String,
        /// The cabinet session the ticket names; the client compares it with the lease.
        cabinet: String,
        peer: PeerView,
        relay: String,
        sequence: u64,
        replica: u64,
        resumed: bool,
        tail: Vec<EntryView>,
        locks: Vec<LockView>,
        /// The cabinet session that holds the document's lease, if any.
        lease: Option<String>,
        presence: Vec<PresenceView>,
    },
    Entry {
        sequence: u64,
        body: WireBody,
    },
    Accepted {
        sequence: u64,
    },
    /// The cabinet's copy of an accepted commit: its own file version and the etag the next
    /// commit sends as `expected`.
    Committed {
        version: u64,
        etag: String,
    },
    /// A writer joined or left: this cabinet session now holds the document's lease, or `None`
    /// when the lease is free.
    Lease {
        session: Option<String>,
    },
    Presence {
        peer: String,
        display: String,
        role: String,
        kind: String,
        payload: String,
    },
    PeerJoined {
        peer: PeerView,
    },
    PeerLeft {
        session: String,
    },
    Pong,
    Refused {
        code: String,
        detail: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerView {
    pub id: String,
    pub display: String,
    pub role: String,
    pub at: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryView {
    pub sequence: u64,
    pub body: WireBody,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockView {
    pub scope: String,
    pub session: String,
    pub expires_in_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresenceView {
    pub peer: String,
    pub display: String,
    pub role: String,
    pub kind: String,
    pub payload: String,
}

pub fn role_name(role: Role) -> &'static str {
    match role {
        Role::Edit => "edit",
        Role::Comment => "comment",
        Role::View => "view",
    }
}

pub fn peer_view(peer: &Peer) -> PeerView {
    PeerView { id: peer.id.as_str().to_owned(), display: peer.display.clone(), role: role_name(peer.role).to_owned(), at: peer.at.clone() }
}

pub fn entry_view(entry: &Entry) -> EntryView {
    EntryView { sequence: entry.sequence.0, body: WireBody::from_body(&entry.body) }
}

pub fn lock_view(lock: &Lock) -> LockView {
    LockView { scope: lock.scope.as_str().to_owned(), session: lock.session.as_str().to_owned(), expires_in_ms: lock.expires_in_ms }
}

pub fn joined_view(joined: &Joined, cabinet: &str, lease: Option<&str>, presence: Vec<PresenceView>) -> ServerMsg {
    ServerMsg::Joined {
        session: joined.session.as_str().to_owned(),
        cabinet: cabinet.to_owned(),
        peer: peer_view(&joined.peer),
        relay: joined.relay.as_str().to_owned(),
        sequence: joined.sequence.0,
        replica: joined.replica.0,
        resumed: joined.resumed,
        tail: joined.tail.iter().map(entry_view).collect(),
        locks: joined.locks.iter().map(lock_view).collect(),
        lease: lease.map(str::to_owned),
        presence,
    }
}

/// Encode one message as a text frame payload.
pub fn encode(message: &ServerMsg) -> io::Result<Vec<u8>> {
    serde_json::to_vec(message).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

/// Decode one client frame payload; a message over [`MAX_FRAME`] never gets here.
pub fn decode(payload: &[u8]) -> Result<ClientMsg, FrameError> {
    if payload.len() > MAX_FRAME {
        return Err(FrameError::TooLarge);
    }
    serde_json::from_slice(payload).map_err(|error| FrameError::Json(error.to_string()))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrameError {
    Json(String),
    Payload,
    TooLarge,
}

impl fmt::Display for FrameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FrameError::Json(error) => write!(f, "the frame is not a client message: {error}"),
            FrameError::Payload => f.write_str("a body payload is not base64"),
            FrameError::TooLarge => f.write_str("the frame is larger than the limit"),
        }
    }
}

impl std::error::Error for FrameError {}
