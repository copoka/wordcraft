//! The adapter's seam over the cabinet's link: the application's [`Edit`] on the room's wire.
//!
//! §5.110 put a listener on truth and §5.111 gave the cabinet a native link to it. Both speak the
//! shared envelope and carry an opaque [`Body`](craft_live::Body). This crate is the last piece: a
//! [`seam::Session`] an application can hand to [`DocSession`](wordcraft_collab_adapter::DocSession),
//! so the document half, the inverses and the per-user undo work unchanged while the sequence and
//! the journal live in a room on the network.
//!
//! Three decisions belong to this half:
//!
//! - **The body is the app's.** [`encoding`](wordcraft_collab_adapter::encoding) turns an `Edit`
//!   into a versioned envelope with the base it was built on; a body of another version is refused
//!   `BadRequest` rather than guessed. The listener never parses it.
//! - **The stale check is per scope.** The room's lock table holds one scope at a time, so a
//!   submission acquires the scopes its edit names (then releases them). A drain before the
//!   submission learns the last version of every scope; an edit built before one of them is
//!   `Stale`, the same rule the in-process relay enforces. A structural edit has no scope and is
//!   id-addressed, so it takes the room's [`EDIT_SCOPE`] mutex only.
//! - **The wire's one stream becomes two journals here.** The listener numbers a command and a
//!   `crdt.*` body in one sequence; the seam has an edit journal and a text journal with their own
//!   counters. This transport numbers each entry on its own line, in the order the room sequenced
//!   it, so the room carries the shared `Texts` line beside the document line and neither journal
//!   has a gap. A resume by an adapter version therefore reads the whole edit line back and skips
//!   the applied prefix: the room cannot be asked for a point in a numbering it does not keep.
//!
//! The cabinet's side of a commit crosses the same socket: the window builds the room's `.docx`
//! (the listener keeps no document model), sends it with the etag the last accepted commit
//! returned, and the listener hands the bytes to its cabinet callback. The room holds the
//! document's lease and names the cabinet session that may commit; the lease frees when that
//! session's last window disconnects.
//!
//! What stays out: recovery handback (the listener does not apply edits) and TLS. A room ticket
//! never reaches a log or an error; [`Ticket`](wordcraft_collab_client::Ticket) already keeps it out
//! of `Debug`.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use craft_live::{Body, Scope};
use wordcraft_collab_adapter::Edit;
use wordcraft_collab_adapter::TEXT_UPDATE_KIND;
use wordcraft_collab_adapter::encoding::{body_scope, decode_edit, encode_edit, wire_scopes};
use wordcraft_collab_adapter::seam::{
    Accepted, CommitRefusal, CommitRefusalCode, Committed, CrdtDelivery, Delivery, Join, Lease, Peer, Presence, Recovered, Refusal, RefusalCode,
    Role, Session,
};
use wordcraft_collab_client::{Client, ClientError, Endpoint, EntryView, QUIET, WireBody};

/// The presence kind this transport publishes; the listener keeps the latest per peer and kind.
pub const PRESENCE_KIND: &str = "wordcraft:presence";

/// How long a scope is held around one submission. The release is immediate; the TTL only bounds a
/// connection that dies mid-submission, and matches the listener's own default.
pub const SCOPE_TTL_MS: u64 = 30_000;

/// One joined cabinet connection, presented as the adapter's seam.
///
/// The handle dials on [`Session::join`] and owns the connection afterwards. A reconnect is a new
/// handle over a refreshed [`Endpoint`] ticket: [`DocSession::reconnect`](wordcraft_collab_adapter::DocSession::reconnect)
/// builds it, and the seam's `since` skips the edits the replica already applied.
pub struct CabinetSession {
    endpoint: Endpoint,
    display: String,
    role: Role,
    client: Option<Client>,
    /// The wire scope → the last edit version that wrote it, learned from the room's journal.
    scopes: BTreeMap<String, u64>,
    /// The edit journal, as this handle numbers it: `edit_wire[v - 1]` is the room sequence the
    /// command that became edit version `v` landed at. The version is a count, not the room's
    /// number, because a `crdt.*` body takes a room sequence of its own.
    edit_wire: Vec<u64>,
    /// The text journal, oldest first; its versions are counts on the same rule.
    crdt_journal: Vec<CrdtDelivery>,
    /// The room sequences of the entries in [`CabinetSession::crdt_journal`], index-aligned.
    crdt_wire: Vec<u64>,
    /// The last room sequence this handle split into the two journals.
    scanned: u64,
    own_presence: Presence,
}

impl CabinetSession {
    /// A handle for `endpoint`, joining under `display` when the seam asks it to.
    pub fn new(endpoint: Endpoint, display: impl Into<String>) -> CabinetSession {
        CabinetSession {
            endpoint,
            display: display.into(),
            role: Role::Viewer,
            client: None,
            scopes: BTreeMap::new(),
            edit_wire: Vec::new(),
            crdt_journal: Vec::new(),
            crdt_wire: Vec::new(),
            scanned: 0,
            own_presence: Presence::default(),
        }
    }

    /// The role this handle joined as; the ticket may grant more than a viewer.
    pub fn role(&self) -> Role {
        self.role
    }

    /// The edit journal's head: how many commands this handle has split out of the room.
    fn edit_version(&self) -> u64 {
        self.edit_wire.len() as u64
    }

    /// The text journal's head.
    fn crdt_version(&self) -> u64 {
        self.crdt_journal.len() as u64
    }

    /// Split every room entry this handle has not read yet into the journal it belongs to.
    fn scan_new(&mut self) -> Result<(), Refusal> {
        let tail = self.client.as_ref().map(|client| client.tail(self.scanned)).unwrap_or_default();
        for entry in &tail {
            self.absorb(entry)?;
        }
        if let Some(last) = tail.last() {
            self.scanned = self.scanned.max(last.sequence);
        }
        Ok(())
    }

    /// Split one room entry onto its line: a command becomes an edit delivery, a `crdt.*` body is
    /// numbered on the text line, and an opaque frame belongs to neither journal.
    fn absorb(&mut self, entry: &EntryView) -> Result<Option<Delivery>, Refusal> {
        match &entry.body {
            WireBody::Command { .. } => {
                let (_, edit) = decode_command(entry)?;
                let version = self.edit_version() + 1;
                self.edit_wire.push(entry.sequence);
                for name in wire_scopes(&edit) {
                    let held = self.scopes.entry(name).or_insert(0);
                    *held = (*held).max(version);
                }
                Ok(Some(Delivery { version, author: String::new(), edit }))
            }
            WireBody::Crdt { payload, .. } => {
                let update = STANDARD
                    .decode(payload.as_bytes())
                    .map_err(|_| Refusal::new(RefusalCode::BadRequest, format!("entry {} has a payload that is not base64", entry.sequence)))?;
                self.crdt_journal.push(CrdtDelivery { version: self.crdt_version() + 1, author: String::new(), update });
                self.crdt_wire.push(entry.sequence);
                Ok(None)
            }
            WireBody::Frame { .. } => {
                Err(Refusal::new(RefusalCode::Unsupported, format!("entry {} is an opaque frame, not part of either journal", entry.sequence)))
            }
        }
    }

    fn peers_of(client: &Client, own: Role, own_presence: &Presence) -> Vec<Peer> {
        let self_id = client.peer().id.clone();
        let mut peers = vec![Peer { id: self_id.clone(), role: own, presence: own_presence.clone() }];
        for view in client.presence() {
            if view.peer == self_id {
                continue;
            }
            peers.push(Peer { id: view.peer.clone(), role: wire_role(&view.role), presence: decode_presence(&view.payload).unwrap_or_default() });
        }
        peers
    }
}

impl Session for CabinetSession {
    fn join(&mut self, role: Role, since: Option<u64>) -> Result<Join, Refusal> {
        // One dial reads the room's whole stream; both journals are derived from it here. The room
        // numbers its stream, not the seam's two, so a resume by an adapter version skips the
        // applied prefix of the edit line instead of asking the room for a point it cannot name.
        let client = self.endpoint.join(&self.display).map_err(map_error)?;
        let granted = wire_role(client.peer().role.as_str());
        if role != Role::Viewer && granted == Role::Viewer {
            return Err(Refusal::new(RefusalCode::BadRequest, format!("the ticket joined as a viewer; this handle asked for {role:?}")));
        }
        self.role = role;
        self.scopes.clear();
        self.edit_wire.clear();
        self.crdt_journal.clear();
        self.crdt_wire.clear();
        self.scanned = 0;
        let mut replay = Vec::new();
        for entry in client.entries() {
            if let Some(delivery) = self.absorb(entry)? {
                replay.push(delivery);
            }
        }
        self.scanned = client.sequence();
        let from = since.unwrap_or(0);
        if from > self.edit_version() {
            return Err(Refusal::new(
                RefusalCode::Resync,
                format!("the room's edit journal is at {} and this handle asked for {from}", self.edit_version()),
            ));
        }
        replay.retain(|delivery| delivery.version > from);
        let join = Join {
            version: self.edit_version(),
            // The wire's replica is a process generation; the adapter's identity space grants one
            // byte. The listener bounds a room at 64 peers, so consecutive generations never share
            // the low byte inside one room.
            replica: client.replica() as u8,
            replay,
            crdt_version: self.crdt_version(),
            crdt_replay: self.crdt_journal.clone(),
            peers: CabinetSession::peers_of(&client, role, &self.own_presence),
        };
        self.client = Some(client);
        Ok(join)
    }

    fn submit(&mut self, edit: Edit, base: u64) -> Result<Accepted, Refusal> {
        if !self.role.may_edit() {
            return Err(Refusal::new(RefusalCode::ReadOnly, "a viewer reads and does not write"));
        }
        {
            let client = self.client.as_mut().ok_or_else(|| Refusal::new(RefusalCode::Resync, "the handle has not joined a room"))?;
            client.drain(QUIET).map_err(map_error)?;
        }
        self.scan_new()?;
        for name in wire_scopes(&edit) {
            if self.scopes.get(&name).is_some_and(|written| *written > base) {
                return Err(Refusal::new(RefusalCode::Stale, format!("{name} changed after version {base}")));
            }
        }
        let names = wire_scopes(&edit);
        let body = body_scope(&edit);
        let payload = encode_edit(&edit, base).map_err(|error| Refusal::new(RefusalCode::BadRequest, error.to_string()))?;
        let client = self.client.as_mut().ok_or_else(|| Refusal::new(RefusalCode::Resync, "the handle has not joined a room"))?;
        let mut held: Vec<String> = Vec::new();
        let mut acquire = names;
        if !acquire.iter().any(|name| name == &body) {
            acquire.push(body.clone());
        }
        for name in &acquire {
            if let Err(error) = client.acquire(name, SCOPE_TTL_MS) {
                release(client, &held);
                return Err(map_error(error));
            }
            held.push(name.clone());
        }
        let body = Body::Command { scope: Scope::new(body), payload };
        let answer = client.submit(body).map_err(map_error);
        release(client, &held);
        let sequence = answer?;
        // The room's answer is already in the link's journal; split it (and anything the room sent
        // with it) so the edit's own version is a count, not the room's sequence.
        self.scan_new()?;
        let version = self
            .edit_wire
            .iter()
            .position(|wire| *wire == sequence)
            .map(|index| index as u64 + 1)
            .ok_or_else(|| Refusal::new(RefusalCode::Resync, "the room sequenced the edit but this handle did not read it back"))?;
        Ok(Accepted { version })
    }

    fn receive(&mut self, since: u64) -> Result<Vec<Delivery>, Refusal> {
        {
            let client = self.client.as_mut().ok_or_else(|| Refusal::new(RefusalCode::Resync, "the handle has not joined a room"))?;
            client.drain(QUIET).map_err(map_error)?;
        }
        self.scan_new()?;
        let wire_from = if since == 0 {
            0
        } else {
            match usize::try_from(since - 1).ok().and_then(|index| self.edit_wire.get(index)) {
                Some(wire) => *wire,
                None => {
                    return Err(Refusal::new(
                        RefusalCode::Resync,
                        format!("this handle holds edit version {}; the replica asked for {since}", self.edit_version()),
                    ));
                }
            }
        };
        let tail = self.client.as_ref().map(|client| client.tail(wire_from)).unwrap_or_default();
        let mut deliveries = Vec::new();
        for entry in &tail {
            if !matches!(entry.body, WireBody::Command { .. }) {
                continue;
            }
            let Some(version) = self.edit_wire.iter().position(|wire| *wire == entry.sequence).map(|index| index as u64 + 1) else {
                continue;
            };
            let (_, edit) = decode_command(entry)?;
            deliveries.push(Delivery { version, author: String::new(), edit });
        }
        Ok(deliveries)
    }

    fn submit_crdt(&mut self, update: Vec<u8>) -> Result<Accepted, Refusal> {
        if !self.role.may_edit() {
            return Err(Refusal::new(RefusalCode::ReadOnly, "a viewer reads and does not write"));
        }
        {
            let client = self.client.as_mut().ok_or_else(|| Refusal::new(RefusalCode::Resync, "the handle has not joined a room"))?;
            client.drain(QUIET).map_err(map_error)?;
        }
        self.scan_new()?;
        let body = Body::Crdt { kind: TEXT_UPDATE_KIND.to_owned(), payload: update };
        let sequence = {
            let client = self.client.as_mut().ok_or_else(|| Refusal::new(RefusalCode::Resync, "the handle has not joined a room"))?;
            client.submit(body).map_err(map_error)?
        };
        self.scan_new()?;
        let version = self
            .crdt_wire
            .iter()
            .position(|wire| *wire == sequence)
            .map(|index| index as u64 + 1)
            .ok_or_else(|| Refusal::new(RefusalCode::Resync, "the room sequenced the text update but this handle did not read it back"))?;
        Ok(Accepted { version })
    }

    fn crdt_updates(&mut self, since: u64) -> Result<Vec<CrdtDelivery>, Refusal> {
        {
            let client = self.client.as_mut().ok_or_else(|| Refusal::new(RefusalCode::Resync, "the handle has not joined a room"))?;
            client.drain(QUIET).map_err(map_error)?;
        }
        self.scan_new()?;
        if since > self.crdt_version() {
            return Err(Refusal::new(
                RefusalCode::Resync,
                format!("the text journal is at {} and the replica asked for {since}", self.crdt_version()),
            ));
        }
        Ok(self.crdt_journal.iter().filter(|delivery| delivery.version > since).cloned().collect())
    }

    fn publish_presence(&mut self, presence: Presence) -> Result<(), Refusal> {
        let bytes = serde_json::to_vec(&presence).map_err(|error| Refusal::new(RefusalCode::BadRequest, error.to_string()))?;
        let client = self.client.as_mut().ok_or_else(|| Refusal::new(RefusalCode::Resync, "the handle has not joined a room"))?;
        client.publish(PRESENCE_KIND, bytes).map_err(map_error)?;
        self.own_presence = presence;
        Ok(())
    }

    fn peers(&self) -> Vec<Peer> {
        self.client.as_ref().map(|client| CabinetSession::peers_of(client, self.role, &self.own_presence)).unwrap_or_default()
    }

    fn recovered(&mut self) -> Vec<Recovered> {
        Vec::new()
    }

    fn commit(&mut self, _expected: Option<&str>) -> Result<Committed, CommitRefusal> {
        let code = if self.role.may_commit() { CommitRefusalCode::Unavailable } else { CommitRefusalCode::ReadOnly };
        let detail = if self.role.may_commit() {
            "the listener keeps no document model: the commit carries the window's file"
        } else if self.role.may_edit() {
            "an editor writes but does not commit"
        } else {
            "a viewer does not commit"
        };
        Err(CommitRefusal::new(code, detail))
    }

    fn commit_file(&mut self, expected: Option<&str>, file: &[u8]) -> Result<Committed, CommitRefusal> {
        if !self.role.may_commit() {
            let detail = if self.role.may_edit() { "an editor writes but does not commit" } else { "a viewer does not commit" };
            return Err(CommitRefusal::new(CommitRefusalCode::ReadOnly, detail));
        }
        let client = self.client.as_mut().ok_or_else(|| CommitRefusal::new(CommitRefusalCode::Refused, "the handle has not joined a room"))?;
        client
            .commit(expected, file)
            .map(|committed| Committed { version: committed.version, etag: committed.etag })
            .map_err(|error| commit_refusal(error, file))
    }

    fn commit_reference(&mut self, expected: Option<&str>, reference: &str, size: usize) -> Result<Committed, CommitRefusal> {
        if !self.role.may_commit() {
            let detail = if self.role.may_edit() { "an editor writes but does not commit" } else { "a viewer does not commit" };
            return Err(CommitRefusal::new(CommitRefusalCode::ReadOnly, detail));
        }
        let client = self.client.as_mut().ok_or_else(|| CommitRefusal::new(CommitRefusalCode::Refused, "the handle has not joined a room"))?;
        client.commit_reference(expected, reference, size).map(|committed| Committed { version: committed.version, etag: committed.etag }).map_err(
            |error| {
                // No file bytes crossed this path: leave the conflict's copy to the window that
                // built the file, so it can still hand it back as the owner's copy.
                let mut refusal = commit_refusal(error, &[]);
                if refusal.code == CommitRefusalCode::Conflict {
                    refusal.copy = None;
                }
                refusal
            },
        )
    }

    fn lease(&self) -> Option<Lease> {
        let client = self.client.as_ref()?;
        let session = client.lease_session()?.to_owned();
        let held = session == client.cabinet();
        Some(Lease { session, held })
    }

    fn journal_id(&self) -> Option<String> {
        // Before a join there is no client, but the endpoint already names the room: one listener
        // and one document is one journal (its file survives a restart).
        Some(format!("{}@{}", self.endpoint.document(), self.endpoint.addr()))
    }
}

fn release(client: &mut Client, scopes: &[String]) {
    for name in scopes {
        // A scope's TTL bounds a failed release; a release error must not mask the submission's.
        let _ = client.release(name);
    }
}

/// A socket commit as the adapter's cabinet vocabulary: a conflict keeps the window's file as the
/// copy, because the cabinet's answer never carries bytes back over the room.
fn commit_refusal(error: ClientError, file: &[u8]) -> CommitRefusal {
    match &error {
        ClientError::ReadOnly => CommitRefusal::new(CommitRefusalCode::ReadOnly, error.to_string()),
        ClientError::Locked => CommitRefusal::new(CommitRefusalCode::Lease, "another cabinet session holds this document"),
        ClientError::Expired => CommitRefusal::new(CommitRefusalCode::Unauthorized, "the ticket expired; refresh it before dialing"),
        ClientError::Refused { code, .. } if code == "lease" => {
            CommitRefusal::new(CommitRefusalCode::Lease, "another cabinet session holds this document")
        }
        ClientError::Refused { code, .. } if code == "read_only" => CommitRefusal::new(CommitRefusalCode::ReadOnly, error.to_string()),
        ClientError::Refused { code, .. } if code == "conflict" => {
            CommitRefusal::conflict(format!("the cabinet holds a file this session did not see: {error}"), file.to_vec())
        }
        ClientError::Refused { code, .. } if code == "unauthorized" => CommitRefusal::new(CommitRefusalCode::Unauthorized, error.to_string()),
        ClientError::Refused { code, .. } if code == "too_large" => CommitRefusal::new(CommitRefusalCode::TooLarge, error.to_string()),
        ClientError::Refused { code, .. } if code == "unavailable" => CommitRefusal::new(CommitRefusalCode::Unavailable, error.to_string()),
        _ => CommitRefusal::new(CommitRefusalCode::Unavailable, error.to_string()),
    }
}

/// Decode one command entry into the edit it carries and the base it was built on.
fn decode_command(entry: &EntryView) -> Result<(u64, Edit), Refusal> {
    let WireBody::Command { payload, .. } = &entry.body else {
        return Err(Refusal::new(RefusalCode::Unsupported, format!("entry {} is not a command", entry.sequence)));
    };
    let bytes = STANDARD
        .decode(payload.as_bytes())
        .map_err(|_| Refusal::new(RefusalCode::BadRequest, format!("entry {} has a payload that is not base64", entry.sequence)))?;
    decode_edit(&bytes).map_err(|error| Refusal::new(RefusalCode::BadRequest, error.to_string()))
}

fn decode_presence(payload: &str) -> Option<Presence> {
    let bytes = STANDARD.decode(payload).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn wire_role(role: &str) -> Role {
    match role {
        "edit" | "comment" => Role::Editor,
        _ => Role::Viewer,
    }
}

fn map_error(error: ClientError) -> Refusal {
    match &error {
        ClientError::ReadOnly => Refusal::new(RefusalCode::ReadOnly, error.to_string()),
        ClientError::Locked => Refusal::new(RefusalCode::Stale, "another writer holds the scope; sync and rebuild"),
        ClientError::Expired => Refusal::new(RefusalCode::BadRequest, "the ticket expired; refresh it before dialing"),
        ClientError::Resync { .. }
        | ClientError::Gap(_)
        | ClientError::Closed
        | ClientError::Timeout(_)
        | ClientError::Link(_)
        | ClientError::Handshake(_) => Refusal::new(RefusalCode::Resync, error.to_string()),
        ClientError::Refused { code, .. } if code == "read_only" => Refusal::new(RefusalCode::ReadOnly, error.to_string()),
        ClientError::Refused { code, .. } if code == "locked" => Refusal::new(RefusalCode::Stale, "another writer holds the scope; sync and rebuild"),
        ClientError::Refused { code, .. } if code == "sequence_ahead" || code == "storage" => Refusal::new(RefusalCode::Resync, error.to_string()),
        ClientError::Refused { .. } => Refusal::new(RefusalCode::BadRequest, error.to_string()),
    }
}
