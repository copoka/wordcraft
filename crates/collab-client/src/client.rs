//! The cabinet's end of one room: the join snapshot, the ordered entries and the resume point.
//!
//! A [`Client`] is one joined connection. It holds the entries the room sequenced (in order, with
//! the tail the join answered), the locks and presence the join snapshotted, and its own sequence —
//! what a reconnect asks for. Submitting takes the room's answer: an `Entry` with the body this
//! peer sent (the room acknowledges by sequencing, RFC-0020 guarantee 2), or a refusal.
//!
//! Nothing here waits on a layout pass: every call reads what the socket already holds inside a
//! window, and a drain that finds a gap reports it rather than blocking.

use std::fmt;
use std::time::Duration;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use craft_live::Body;
use wordcraft_collab_wire::frame::{self, ClientMsg, EntryView, LockView, PeerView, PresenceView, ServerMsg, WireBody};

use crate::endpoint::Endpoint;
use crate::journal::{Gap, Journal};
use crate::link::Link;

/// How long the room may take to answer a submission.
const ANSWER_WAIT: Duration = Duration::from_secs(10);
/// How long a submit waits for refusals already in flight to reach this socket first.
const SETTLE: Duration = Duration::from_millis(50);
/// How long a drain waits for the room to fall quiet.
pub const QUIET: Duration = Duration::from_millis(100);
/// The most messages one drain reads: a busy room must not hold the caller in a loop.
const DRAIN_LIMIT: usize = 256;

/// Why the link could not do what was asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClientError {
    /// The socket could not be opened or written.
    Link(String),
    /// The upgrade, the join or a frame was not what the listener's own envelope says.
    Handshake(String),
    /// The room closed the socket.
    Closed,
    /// The room did not answer inside the window the call allows.
    Timeout(&'static str),
    /// The ticket's `exp` has passed: refresh it before dialing.
    Expired,
    /// The peer's role may watch and not write.
    ReadOnly,
    /// Another cabinet session holds the scope, or holds this document's lease.
    Locked,
    /// The room refused the request for another reason; `code` is the listener's own.
    Refused { code: String, detail: String },
    /// The replica cannot be brought up to date from the point it asked for: join from the
    /// document instead.
    Resync { detail: String },
    /// An entry arrived ahead of the sequence this replica holds: resume from the room's journal.
    Gap(Gap),
}

impl ClientError {
    pub(crate) fn io(error: std::io::Error) -> ClientError {
        ClientError::Link(error.to_string())
    }

    /// A refusal as the room names it. The three codes the cabinet acts on keep their own variant;
    /// the rest carry the listener's code so a caller can render or log it.
    pub(crate) fn refused(code: &str, detail: &str) -> ClientError {
        match code {
            "read_only" => ClientError::ReadOnly,
            "locked" => ClientError::Locked,
            "expired" => ClientError::Expired,
            _ => ClientError::Refused { code: code.to_owned(), detail: detail.to_owned() },
        }
    }
}

impl fmt::Display for ClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ClientError::Link(detail) => write!(f, "the link failed: {detail}"),
            ClientError::Handshake(detail) => write!(f, "the room's answer is not the envelope's: {detail}"),
            ClientError::Closed => f.write_str("the room closed the socket"),
            ClientError::Timeout(what) => write!(f, "the room did not answer {what}"),
            ClientError::Expired => f.write_str("the ticket has expired: refresh it before dialing"),
            ClientError::ReadOnly => f.write_str("a viewer reads and does not write"),
            ClientError::Locked => f.write_str("another cabinet session holds the scope"),
            ClientError::Refused { code, detail } => write!(f, "the room refused ({code}): {detail}"),
            ClientError::Resync { detail } => write!(f, "the room cannot serve this point, join from the document: {detail}"),
            ClientError::Gap(gap) => write!(f, "{gap}"),
        }
    }
}

impl std::error::Error for ClientError {}

/// What the cabinet answered an accepted commit: its own file version and the etag the next
/// commit sends as `expected`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Committed {
    pub version: u64,
    pub etag: String,
}

/// One joined connection to a room.
#[derive(Debug)]
pub struct Client {
    link: Option<Link>,
    document: String,
    display: String,
    session: String,
    cabinet: String,
    peer: PeerView,
    relay: String,
    replica: u64,
    resumed: bool,
    journal: Journal,
    locks: Vec<LockView>,
    /// The cabinet session the room says holds the document's lease, if any.
    lease: Option<String>,
    presence: Vec<PresenceView>,
    refusals: Vec<(String, String)>,
}

impl Client {
    /// A client from the room's answer to a join. `joined` must be [`ServerMsg::Joined`].
    pub(crate) fn opened(endpoint: &Endpoint, display: &str, link: Link, joined: ServerMsg) -> Result<Client, ClientError> {
        let ServerMsg::Joined { session, cabinet, peer, relay, sequence, replica, resumed, tail, locks, lease, presence } = joined else {
            return Err(ClientError::Handshake("the room's first answer is not a join".to_owned()));
        };
        let journal = Journal::settled(tail, sequence).map_err(ClientError::Gap)?;
        Ok(Client {
            link: Some(link),
            document: endpoint.document().to_owned(),
            display: display.to_owned(),
            session,
            cabinet,
            peer,
            relay,
            replica,
            resumed,
            journal,
            locks,
            lease,
            presence,
            refusals: Vec::new(),
        })
    }

    /// The document this room holds.
    pub fn document(&self) -> &str {
        &self.document
    }

    /// The display name this connection joined under.
    pub fn display(&self) -> &str {
        &self.display
    }

    /// The session the room granted this connection; it names the peer's presence and locks.
    pub fn session(&self) -> &str {
        &self.session
    }

    /// The cabinet session the ticket names; the lease is granted to it, not to one socket.
    pub fn cabinet(&self) -> &str {
        &self.cabinet
    }

    /// The cabinet session that holds the document's lease, if any.
    pub fn lease_session(&self) -> Option<&str> {
        self.lease.as_deref()
    }

    /// This connection's own peer record, as the room wrote it into the join.
    pub fn peer(&self) -> &PeerView {
        &self.peer
    }

    /// The journal the room is bound to: two rooms on one document are different journals.
    pub fn relay(&self) -> &str {
        &self.relay
    }

    /// The identity space the room granted for the nodes this peer creates.
    pub fn replica(&self) -> u64 {
        self.replica
    }

    /// Whether the join replayed a tail instead of the document (a resume, not a fresh join).
    pub fn resumed(&self) -> bool {
        self.resumed
    }

    /// The last sequence this replica applied: the point a reconnect asks from.
    pub fn sequence(&self) -> u64 {
        self.journal.version()
    }

    /// Every entry this replica holds, oldest first; a fresh join holds the whole journal.
    pub fn entries(&self) -> &[EntryView] {
        self.journal.entries()
    }

    /// The entries after `since`, oldest first.
    pub fn tail(&self, since: u64) -> Vec<EntryView> {
        self.journal.after(since)
    }

    /// The scope locks the room held at the join.
    pub fn locks(&self) -> &[LockView] {
        &self.locks
    }

    /// Who was in the document at the join and who spoke up since, latest first per peer.
    pub fn presence(&self) -> &[PresenceView] {
        &self.presence
    }

    /// Refusals that arrived while the link was reading for another call (a lock the room would not
    /// grant, say). Each [`Client::submit`] reads those first, so its own refusal is its own.
    pub fn refusals(&self) -> &[(String, String)] {
        &self.refusals
    }

    /// Whether the socket is still open.
    pub fn is_live(&self) -> bool {
        self.link.is_some()
    }

    /// Drop the socket, the way a lost connection drops it: the room keeps the sequence and the
    /// replica keeps its point. [`Endpoint::resume_from`] rejoins from here.
    pub fn detach(&mut self) {
        if let Some(link) = self.link.take() {
            link.close();
        }
    }

    /// Ask the room for a scope, so a submission inside it is not refused `locked`. The room
    /// answers nothing on success; a refusal arrives as a [`ClientError::Locked`] on a later call
    /// or in [`Client::refusals`].
    pub fn acquire(&mut self, scope: &str, ttl_ms: u64) -> Result<(), ClientError> {
        self.send(&ClientMsg::Acquire { scope: scope.to_owned(), ttl_ms })
    }

    /// Give a scope back, so another cabinet session may write in it.
    pub fn release(&mut self, scope: &str) -> Result<(), ClientError> {
        self.send(&ClientMsg::Release { scope: scope.to_owned() })
    }

    /// Publish one opaque presence record under `kind`. The listener keeps the latest payload per
    /// peer and kind and hands it to a later join; it is never journalled.
    pub fn publish(&mut self, kind: &str, payload: Vec<u8>) -> Result<(), ClientError> {
        self.send(&ClientMsg::Presence { kind: kind.to_owned(), payload: STANDARD.encode(payload) })
    }

    /// Submit one opaque body and answer the sequence the room gave it.
    ///
    /// The room acknowledges by sequencing: the author's own `Entry` is the answer. A body is
    /// matched by its bytes, so a peer that submits exactly the bytes another peer submitted at the
    /// same moment cannot tell the two entries apart — the adapter's edits are never byte-identical
    /// and the ambiguity is the wire's, not the app's.
    pub fn submit(&mut self, body: Body) -> Result<u64, ClientError> {
        // Refusals already in flight belong to earlier calls, not to this one.
        self.drain(SETTLE)?;
        let wire = WireBody::from_body(&body);
        self.send(&ClientMsg::Submit { body: wire.clone() })?;
        loop {
            let Some(message) = self.next(ANSWER_WAIT)? else {
                return Err(ClientError::Timeout("the submission"));
            };
            match message {
                ServerMsg::Entry { sequence, body } => {
                    let own = body == wire;
                    self.apply(EntryView { sequence, body })?;
                    if own {
                        return Ok(sequence);
                    }
                }
                ServerMsg::Refused { code, detail } => return Err(ClientError::refused(&code, &detail)),
                other => self.absorb(other)?,
            }
        }
    }

    /// Read what the room has already sent, then answer the entries after `since`.
    pub fn receive(&mut self, since: u64) -> Result<Vec<EntryView>, ClientError> {
        if since > self.sequence() {
            return Err(ClientError::Resync { detail: format!("the replica asked for {since} and holds {}", self.sequence()) });
        }
        self.drain(QUIET)?;
        Ok(self.journal.after(since))
    }

    /// Commit `file` to the cabinet through the room and answer the cabinet's version and etag.
    ///
    /// The listener holds no document model: the window that holds the lease builds the `.docx`
    /// and sends it. `expected` is the etag the last accepted commit returned. A room whose lease
    /// belongs to another cabinet session answers `lease`; a cabinet that moved answers `conflict`
    /// and stores nothing. A file up to [`frame::MAX_COMMIT_FILE`] travels in one `Commit` frame;
    /// a larger file up to [`frame::MAX_COMMIT_TOTAL`] travels in begin/chunk/end frames, each
    /// chunk at most [`frame::MAX_COMMIT_CHUNK`] bytes. A file over the total is refused here as
    /// `too_large`; stage it with the cabinet and call [`Client::commit_reference`] instead.
    pub fn commit(&mut self, expected: Option<&str>, file: &[u8]) -> Result<Committed, ClientError> {
        if file.len() > frame::MAX_COMMIT_TOTAL {
            return Err(ClientError::Refused {
                code: "too_large".to_owned(),
                detail: format!(
                    "the file is {} bytes and an inline commit carries at most {}; carry it by reference instead",
                    file.len(),
                    frame::MAX_COMMIT_TOTAL
                ),
            });
        }
        self.drain(SETTLE)?;
        if file.len() <= frame::MAX_COMMIT_FILE {
            let message = ClientMsg::Commit { expected: expected.map(str::to_owned), file: STANDARD.encode(file) };
            self.send(&message)?;
        } else {
            self.send(&ClientMsg::CommitBegin { expected: expected.map(str::to_owned), total: file.len() })?;
            for chunk in file.chunks(frame::MAX_COMMIT_CHUNK) {
                self.send(&ClientMsg::CommitChunk { data: STANDARD.encode(chunk) })?;
            }
            self.send(&ClientMsg::CommitEnd)?;
        }
        self.await_commit()
    }

    /// Commit the room's `.docx` by reference: the window staged the file with the cabinet and
    /// sends its opaque `reference` and byte length instead of the bytes. The room carries no
    /// file payload; the listener hands the reference to the cabinet callback, which resolves it
    /// or refuses `unavailable`. `expected` is the etag the last accepted commit returned.
    pub fn commit_reference(&mut self, expected: Option<&str>, reference: &str, size: usize) -> Result<Committed, ClientError> {
        if reference.is_empty() || reference.len() > frame::MAX_COMMIT_REFERENCE || reference.bytes().any(|byte| !(0x21..=0x7e).contains(&byte)) {
            return Err(ClientError::Refused {
                code: "malformed".to_owned(),
                detail: format!("the commit reference must be 1..={} visible ASCII bytes", frame::MAX_COMMIT_REFERENCE),
            });
        }
        self.drain(SETTLE)?;
        let message = ClientMsg::CommitRef { expected: expected.map(str::to_owned), reference: reference.to_owned(), size };
        self.send(&message)?;
        self.await_commit()
    }

    /// Wait for the room's answer to a commit: the cabinet's version or a refusal.
    fn await_commit(&mut self) -> Result<Committed, ClientError> {
        loop {
            let Some(message) = self.next(ANSWER_WAIT)? else {
                return Err(ClientError::Timeout("the commit"));
            };
            match message {
                ServerMsg::Committed { version, etag } => return Ok(Committed { version, etag }),
                ServerMsg::Refused { code, detail } => return Err(ClientError::refused(&code, &detail)),
                other => self.absorb(other)?,
            }
        }
    }

    /// Read the messages the room has already sent, up to `wait` of quiet.
    ///
    /// Answers how many were read. An entry ahead of this replica's sequence is a
    /// [`ClientError::Gap`]: the caller resumes from the room's journal, and the entry that
    /// arrived is not applied out of order.
    pub fn drain(&mut self, wait: Duration) -> Result<usize, ClientError> {
        let mut read = 0;
        while read < DRAIN_LIMIT {
            let Some(message) = self.next(wait)? else { break };
            read += 1;
            self.absorb(message)?;
        }
        Ok(read)
    }

    fn send(&mut self, message: &ClientMsg) -> Result<(), ClientError> {
        self.link.as_mut().ok_or(ClientError::Closed)?.send(message)
    }

    fn next(&mut self, wait: Duration) -> Result<Option<ServerMsg>, ClientError> {
        match self.link.as_mut() {
            Some(link) => link.next(wait),
            None => Err(ClientError::Closed),
        }
    }

    fn apply(&mut self, entry: EntryView) -> Result<(), ClientError> {
        self.journal.push(entry).map_err(ClientError::Gap)
    }

    /// Take one message from the room: an entry into the journal, presence into the panel,
    /// a refusal into the record a caller reads.
    fn absorb(&mut self, message: ServerMsg) -> Result<(), ClientError> {
        match message {
            ServerMsg::Entry { sequence, body } => self.apply(EntryView { sequence, body }),
            ServerMsg::Presence { peer, display, role, kind, payload } => {
                let view = PresenceView { peer, display, role, kind, payload };
                match self.presence.iter_mut().find(|held| held.peer == view.peer) {
                    Some(held) => *held = view,
                    None => self.presence.push(view),
                }
                Ok(())
            }
            ServerMsg::PeerJoined { peer } => {
                self.presence.push(PresenceView {
                    peer: peer.id,
                    display: peer.display,
                    role: peer.role,
                    kind: String::new(),
                    payload: String::new(),
                });
                Ok(())
            }
            // The room names the session and the peer by the same id, so a peer that left is a
            // presence entry this replica can drop.
            ServerMsg::PeerLeft { session } => {
                self.presence.retain(|held| held.peer != session);
                Ok(())
            }
            ServerMsg::Refused { code, detail } => {
                self.refusals.push((code, detail));
                Ok(())
            }
            ServerMsg::Lease { session } => {
                self.lease = session;
                Ok(())
            }
            // The join was read where the connection opened; an acknowledgement adds nothing here.
            ServerMsg::Joined { .. } | ServerMsg::Accepted { .. } | ServerMsg::Committed { .. } | ServerMsg::Pong => Ok(()),
        }
    }
}
