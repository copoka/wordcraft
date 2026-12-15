//! WordCraft's live room behind a network listener.
//!
//! The shared contract (`craft-live`) names ordered submission, opaque scope locks, presence and a
//! durable sequence; `craft-live-relay` provides the in-memory room, its versioned envelope and the
//! journal trait. This crate is the deployment half TASK §7 asks for: a room map keyed by the
//! document a ticket names, a journal on disk so the sequence survives a restart, one listener for
//! RFC 6455 with a JSON frame per client message, HS256 tickets verified before the first call, and
//! limits on rooms, peers and frame size. `/healthz` and `/metrics` answer a plain GET with no
//! ticket.
//!
//! The room never parses a payload: a command, a `crdt.*` body and a frame cross it as opaque
//! bytes, so the adapter's edits and the shared `Texts` journal keep their own encodings. A commit
//! is the exception the cabinet asked for: the window that holds the lease sends the room's
//! `.docx` (in one frame, or in chunks for a larger file), the listener checks the lease and role,
//! and hands the bytes to the [`CommitSink`] that stands for the cabinet's callback — the
//! deployment installs [`HttpCabinetSink`] over its HTTP endpoint. A listener without a callback
//! refuses every commit `unavailable` rather than pretending to store it.
//!
//! The envelope and the ticket are not defined here: they are `wordcraft-collab-wire`, the same
//! definition the cabinet's client speaks, re-exported below so a listener and its tests keep one
//! path.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

pub use wordcraft_collab_wire::{auth, frame};

pub mod cabinet;
pub mod health;
pub mod server;
pub mod store;
pub mod tls;

pub use cabinet::{CommitFailure, CommitFailureCode, CommitSink, Committed, HttpCabinetSink, MemoryCabinet, RefusingSink};
pub use tls::TlsFiles;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{SyncSender, TrySendError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use craft_live::{Body, DocumentId, Join, JoinRequest, Joined, PeerPresence, Scope, Sequence, SessionError, SessionId};
use craft_live::{Presence as _, Session as _};
use craft_live_relay::{Relay, RelayError};

use frame::{PresenceView, ServerMsg, peer_view};
use health::{Counters, Status};
use store::FileJournal;

/// The default bound on rooms one listener holds.
pub const DEFAULT_MAX_ROOMS: usize = 64;
/// The default bound on authenticated sockets in one room.
pub const DEFAULT_MAX_PEERS: usize = 64;
/// Frames a peer's outbox holds before one is dropped. The peer can reconnect from its sequence.
pub const PEER_QUEUE: usize = 256;
/// How long the document's lease may go unheard before another cabinet session may commit.
/// Matches the adapter's in-process relay (`ADR WC-0008`).
pub const LEASE_TTL: Duration = Duration::from_secs(120);

/// What a listener is configured with. A ticket key is required; there is no anonymous mode.
#[derive(Clone, Debug)]
pub struct Config {
    pub bind: String,
    pub jwt_secret: Vec<u8>,
    pub data_dir: PathBuf,
    pub max_rooms: usize,
    pub max_peers: usize,
    /// The certificate and key the port presents. `None` is a plain listener, as on a loopback
    /// socket behind a terminating proxy; `Some` refuses a handshake the certificate cannot serve.
    pub tls: Option<TlsFiles>,
}

impl Config {
    /// The environment `wordcraft-collab-server` reads.
    ///
    /// `COLLAB_BIND` (default `127.0.0.1:8087`), `COLLAB_JWT_SECRET` (HS256, required),
    /// `COLLAB_DATA_DIR` (default `collab-data`), `COLLAB_MAX_ROOMS`, `COLLAB_MAX_PEERS`, and the
    /// pair `COLLAB_TLS_CERT`/`COLLAB_TLS_KEY` (PEM) when the port itself terminates TLS.
    pub fn from_env() -> Result<Config, String> {
        let bind = std::env::var("COLLAB_BIND").unwrap_or_else(|_| "127.0.0.1:8087".to_owned());
        let secret = std::env::var("COLLAB_JWT_SECRET").map_err(|_| "set COLLAB_JWT_SECRET (HS256)".to_owned())?;
        if secret.is_empty() {
            return Err("COLLAB_JWT_SECRET is empty".to_owned());
        }
        let data_dir = std::env::var("COLLAB_DATA_DIR").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("collab-data"));
        let max_rooms = env_usize("COLLAB_MAX_ROOMS", DEFAULT_MAX_ROOMS)?;
        let max_peers = env_usize("COLLAB_MAX_PEERS", DEFAULT_MAX_PEERS)?;
        let tls = tls_from_env()?;
        Ok(Config { bind, jwt_secret: secret.into_bytes(), data_dir, max_rooms: max_rooms.max(1), max_peers: max_peers.max(1), tls })
    }
}

/// The certificate and key of a TLS port: both, or neither. One without the other is a deployment
/// mistake, and a listener that guessed would serve the wrong thing.
fn tls_from_env() -> Result<Option<TlsFiles>, String> {
    let cert = std::env::var("COLLAB_TLS_CERT").ok().filter(|value| !value.is_empty());
    let key = std::env::var("COLLAB_TLS_KEY").ok().filter(|value| !value.is_empty());
    match (cert, key) {
        (None, None) => Ok(None),
        (Some(cert), Some(key)) => Ok(Some(TlsFiles { cert: PathBuf::from(cert), key: PathBuf::from(key) })),
        (Some(_), None) => Err("COLLAB_TLS_CERT is set and COLLAB_TLS_KEY is not".to_owned()),
        (None, Some(_)) => Err("COLLAB_TLS_KEY is set and COLLAB_TLS_CERT is not".to_owned()),
    }
}

fn env_usize(name: &str, default: usize) -> Result<usize, String> {
    match std::env::var(name) {
        Ok(value) => value.parse().map_err(|_| format!("{name} is not a number")),
        Err(_) => Ok(default),
    }
}

/// Why a join could not reach its room.
#[derive(Debug, PartialEq, Eq)]
pub enum RoomError {
    /// The configured room limit is reached.
    TooManyRooms,
    /// The room's journal cannot be opened or restored.
    Storage(String),
    /// The room's peer limit is reached.
    TooManyPeers,
    /// A rejoining client asked for a sequence this room's journal cannot serve: the replica
    /// starts from the document instead.
    Sequence { ahead: u64, held: u64 },
}

impl std::fmt::Display for RoomError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RoomError::TooManyRooms => f.write_str("the listener serves as many rooms as it may"),
            RoomError::Storage(error) => write!(f, "the room journal cannot be opened: {error}"),
            RoomError::TooManyPeers => f.write_str("the room holds as many peers as it may"),
            RoomError::Sequence { ahead, held } => {
                write!(f, "the client asked to resume after {ahead} and the room's sequence is {held}")
            }
        }
    }
}

impl std::error::Error for RoomError {}

struct PeerSlot {
    session: SessionId,
    /// The cabinet session the ticket names: the lease is granted to it, not to one socket.
    cabinet: String,
    tx: SyncSender<ServerMsg>,
}

/// The cabinet session that holds the document's lease, and when it last spoke.
struct LeaseEntry {
    session: String,
    seen: Instant,
}

/// One document's authoritative room: the shared relay over a journal on disk and its peer outboxes.
pub struct Room {
    document: DocumentId,
    relay: Relay,
    journal: Arc<FileJournal>,
    peers: Mutex<Vec<PeerSlot>>,
    max_peers: usize,
    next_connection: AtomicU64,
    /// One cabinet session at a time may commit the document; a writer's join offers the lease
    /// and a disconnect of its last socket frees it.
    lease: Mutex<Option<LeaseEntry>>,
}

impl Room {
    fn open(document: &str, config: &Config) -> Result<Room, RoomError> {
        let directory = config.data_dir.join(sanitize(document));
        let journal = Arc::new(FileJournal::open(directory.join("journal.clv")).map_err(RoomError::Storage)?);
        let relay = Relay::with_journal(DocumentId::new(document), Arc::clone(&journal) as Arc<dyn craft_live_relay::Journal>)
            .map_err(|error: RelayError| RoomError::Storage(error.to_string()))?;
        Ok(Room {
            document: DocumentId::new(document),
            relay,
            journal,
            peers: Mutex::new(Vec::new()),
            max_peers: config.max_peers,
            next_connection: AtomicU64::new(0),
            lease: Mutex::new(None),
        })
    }

    pub fn document(&self) -> &str {
        self.document.as_str()
    }

    /// The persistent counter, without joining.
    pub fn sequence(&self) -> u64 {
        self.relay.sequence().0
    }

    pub fn records(&self) -> u64 {
        self.journal.records()
    }

    pub fn bytes(&self) -> u64 {
        self.journal.bytes()
    }

    pub fn peers(&self) -> usize {
        self.lock_peers().len()
    }

    fn lock_peers(&self) -> MutexGuard<'_, Vec<PeerSlot>> {
        self.peers.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn lock_lease(&self) -> MutexGuard<'_, Option<LeaseEntry>> {
        self.lease.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The cabinet session that holds the document's lease, if a writer joined.
    pub fn lease_session(&self) -> Option<String> {
        self.lock_lease().as_ref().map(|entry| entry.session.clone())
    }

    /// A writer's join offers it the lease: the first one takes it, a second cabinet session waits
    /// until the holder is gone or silent. A viewer joins and leaves the lease where it is. The
    /// join itself is not refused: a second window reads and writes, only its commit waits.
    fn offer_lease(&self, cabinet: &str, role: craft_live::Role) {
        if matches!(role, craft_live::Role::View) {
            return;
        }
        let changed = {
            let mut lease = self.lock_lease();
            match lease.as_mut() {
                Some(entry) if entry.session != cabinet && entry.seen.elapsed() < LEASE_TTL => return,
                Some(entry) if entry.session == cabinet => {
                    entry.seen = Instant::now();
                    false
                }
                _ => {
                    *lease = Some(LeaseEntry { session: cabinet.to_owned(), seen: Instant::now() });
                    true
                }
            }
        };
        if changed {
            self.broadcast(&ServerMsg::Lease { session: Some(cabinet.to_owned()) }, None);
        }
    }

    /// Join a room and register this connection's outbox. The answer's tail is what the client's
    /// resume point asked for; presence travels as a separate list.
    pub fn join(&self, request: &JoinRequest, cabinet: &str, tx: SyncSender<ServerMsg>) -> Result<(Joined, Vec<PresenceView>), RoomError> {
        if self.peers() >= self.max_peers {
            return Err(RoomError::TooManyPeers);
        }
        let joined = self.relay.join(&self.document, request).map_err(|error| {
            if matches!(error, SessionError::SequenceAhead)
                && let Join::After(Sequence(ahead)) = &request.resume
            {
                return RoomError::Sequence { ahead: *ahead, held: self.relay.sequence().0 };
            }
            RoomError::Storage(error.to_string())
        })?;
        let presence = self.relay.snapshot(&self.document).unwrap_or_default();
        self.next_connection.fetch_add(1, Ordering::Relaxed);
        self.lock_peers().push(PeerSlot { session: joined.session.clone(), cabinet: cabinet.to_owned(), tx });
        self.broadcast(&ServerMsg::PeerJoined { peer: peer_view(&joined.peer) }, Some(&joined.session));
        self.offer_lease(cabinet, request.role);
        Ok((joined, presence.iter().map(presence_view).collect()))
    }

    /// Sequence one operation and fan it out to every socket, the author included: the author's
    /// acknowledgement is the entry with its durable sequence.
    pub fn submit(&self, session: &SessionId, body: Body) -> Result<Sequence, SessionError> {
        let sequence = self.relay.submit(&self.document, session, body.clone())?;
        self.broadcast(&ServerMsg::Entry { sequence: sequence.0, body: frame::WireBody::from_body(&body) }, None);
        Ok(sequence)
    }

    pub fn acquire(&self, session: &SessionId, scope: &Scope, ttl_ms: u64) -> Result<(), SessionError> {
        self.relay.acquire(&self.document, session, scope, ttl_ms).map(|_| ())
    }

    pub fn refresh(&self, session: &SessionId, scope: &Scope, ttl_ms: u64) -> Result<(), SessionError> {
        self.relay.refresh(&self.document, session, scope, ttl_ms).map(|_| ())
    }

    pub fn release(&self, session: &SessionId, scope: &Scope) -> Result<(), SessionError> {
        self.relay.release(&self.document, session, scope)
    }

    /// Commit the room's file to the cabinet, the session holding the lease only.
    ///
    /// The window builds the `.docx` — the listener keeps no document model — and the sink stores
    /// it against `expected`. A commit from another cabinet session while the lease lives is
    /// refused `lease`; a lease silent for [`LEASE_TTL`] is taken by the next commit. An accepted
    /// commit answers the cabinet's `{version, etag}`; the room journals nothing.
    pub fn commit(&self, cabinet: &str, expected: Option<&str>, file: &[u8], sink: &dyn CommitSink) -> Result<Committed, (String, String)> {
        self.take_lease(cabinet)?;
        sink.commit(self.document.as_str(), file, expected).map_err(|failure| (failure.wire_code().to_owned(), failure.detail))
    }

    /// Commit the room's file by reference: the window staged the `.docx` with the cabinet and
    /// sends its reference and length; the listener builds no file and hands the reference to the
    /// sink. The lease check is the same as an inline commit.
    pub fn commit_reference(
        &self,
        cabinet: &str,
        expected: Option<&str>,
        reference: &str,
        size: usize,
        sink: &dyn CommitSink,
    ) -> Result<Committed, (String, String)> {
        self.take_lease(cabinet)?;
        sink.commit_reference(self.document.as_str(), reference, size, expected).map_err(|failure| (failure.wire_code().to_owned(), failure.detail))
    }

    /// Take (or refresh) the document's lease for `cabinet`, broadcasting a handoff only when the
    /// holder changes.
    fn take_lease(&self, cabinet: &str) -> Result<(), (String, String)> {
        let taken = {
            let mut lease = self.lock_lease();
            match lease.as_mut() {
                Some(entry) if entry.session != cabinet => {
                    if entry.seen.elapsed() < LEASE_TTL {
                        return Err(("lease".to_owned(), "another cabinet session holds this document".to_owned()));
                    }
                    entry.session = cabinet.to_owned();
                    entry.seen = Instant::now();
                    true
                }
                Some(entry) => {
                    entry.seen = Instant::now();
                    false
                }
                None => {
                    *lease = Some(LeaseEntry { session: cabinet.to_owned(), seen: Instant::now() });
                    true
                }
            }
        };
        if taken {
            self.broadcast(&ServerMsg::Lease { session: Some(cabinet.to_owned()) }, None);
        }
        Ok(())
    }

    /// Replace this session's ephemeral state and tell every other peer.
    pub fn publish(&self, session: &SessionId, peer_id: &str, display: &str, role: &str, kind: &str, payload: Vec<u8>) -> Result<(), String> {
        self.relay.publish(&self.document, session, kind, payload.clone()).map_err(|error| error.to_string())?;
        self.broadcast(
            &ServerMsg::Presence {
                peer: peer_id.to_owned(),
                display: display.to_owned(),
                role: role.to_owned(),
                kind: kind.to_owned(),
                payload: base64_encode(&payload),
            },
            Some(session),
        );
        Ok(())
    }

    /// Drop the connection: presence and locks go, the sequence stays. A cabinet session's last
    /// socket frees the document's lease, so a reconnect or the next window may commit.
    pub fn leave(&self, session: &SessionId) {
        let _ = craft_live::Session::leave(&self.relay, &self.document, session);
        let _ = craft_live::Presence::leave(&self.relay, &self.document, session);
        let cabinet = {
            let mut peers = self.lock_peers();
            let cabinet = peers.iter().find(|slot| slot.session == *session).map(|slot| slot.cabinet.clone());
            peers.retain(|slot| slot.session != *session);
            cabinet
        };
        if let Some(cabinet) = cabinet {
            let still_here = self.lock_peers().iter().any(|slot| slot.cabinet == cabinet);
            if !still_here {
                let freed = {
                    let mut lease = self.lock_lease();
                    if lease.as_ref().is_some_and(|entry| entry.session == cabinet) {
                        *lease = None;
                        true
                    } else {
                        false
                    }
                };
                if freed {
                    self.broadcast(&ServerMsg::Lease { session: None }, Some(session));
                }
            }
        }
        self.broadcast(&ServerMsg::PeerLeft { session: session.as_str().to_owned() }, Some(session));
    }

    fn broadcast(&self, message: &ServerMsg, except: Option<&SessionId>) {
        let peers = self.lock_peers();
        for slot in peers.iter() {
            if except == Some(&slot.session) {
                continue;
            }
            match slot.tx.try_send(message.clone()) {
                Ok(()) | Err(TrySendError::Full(_)) | Err(TrySendError::Disconnected(_)) => {}
            }
        }
    }
}

fn presence_view(presence: &PeerPresence) -> PresenceView {
    PresenceView {
        peer: presence.peer.id.as_str().to_owned(),
        display: presence.peer.display.clone(),
        role: frame::role_name(presence.peer.role).to_owned(),
        kind: presence.kind.clone(),
        payload: base64_encode(&presence.payload),
    }
}

fn base64_encode(bytes: &[u8]) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// The listener's whole state: the room map, the counters and the ticket key.
pub struct AppState {
    config: Arc<Config>,
    rooms: Mutex<HashMap<String, Arc<Room>>>,
    counters: Counters,
    started: Instant,
    stop: AtomicBool,
    /// The cabinet behind a commit: `RefusingSink` until a deployment installs a callback.
    sink: Arc<dyn CommitSink>,
}

impl AppState {
    pub fn new(config: Config) -> AppState {
        AppState {
            config: Arc::new(config),
            rooms: Mutex::new(HashMap::new()),
            counters: Counters::default(),
            started: Instant::now(),
            stop: AtomicBool::new(false),
            sink: Arc::new(RefusingSink),
        }
    }

    /// Install the cabinet's commit callback this listener hands files to.
    pub fn with_sink(mut self, sink: Arc<dyn CommitSink>) -> AppState {
        self.sink = sink;
        self
    }

    pub fn sink(&self) -> &dyn CommitSink {
        self.sink.as_ref()
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn counters(&self) -> &Counters {
        &self.counters
    }

    pub fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    pub fn shutdown(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    /// The room for `document`, opened on first use. `Ok(None)` means the map is full.
    pub fn room(&self, document: &str) -> Result<Option<Arc<Room>>, RoomError> {
        let mut rooms = self.rooms.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(room) = rooms.get(document) {
            return Ok(Some(Arc::clone(room)));
        }
        if rooms.len() >= self.config.max_rooms {
            return Ok(None);
        }
        let room = Arc::new(Room::open(document, &self.config)?);
        rooms.insert(document.to_owned(), Arc::clone(&room));
        Ok(Some(room))
    }

    pub fn status(&self) -> Status {
        let rooms = self.rooms.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut status = Status { rooms: rooms.len(), uptime_ms: self.started.elapsed().as_millis() as u64, ..Status::default() };
        for room in rooms.values() {
            status.peers += room.peers();
            status.records += room.records();
            status.bytes += room.bytes();
        }
        status
    }

    pub fn health_json(&self) -> String {
        health::health_json(&self.status())
    }

    pub fn metrics_text(&self) -> String {
        health::metrics_text(&self.status(), &self.counters)
    }
}

/// A document id that is safe as a directory name and still unique: anything outside the allowed
/// set is replaced by a digest, so two foreign ids never share a journal.
pub fn sanitize(document: &str) -> String {
    if !document.is_empty() && document.len() <= 96 && document.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
    {
        return document.to_owned();
    }
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(document.as_bytes());
    let mut out = String::from("doc-");
    for byte in &digest[..8] {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}
