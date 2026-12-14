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
//! - **The room's sequence is the edit sequence.** A command body is one edit and a `crdt.*` body
//!   would share the same counter. Until the two journals are split on the wire, this transport
//!   refuses a room that holds a `crdt.*` entry (`Unsupported`) instead of numbering edits with a
//!   gap; the shared `Texts` line stays on the in-process relay.
//!
//! What stays out: the cabinet commit callback and the document lease (the listener has neither),
//! recovery handback (the listener does not apply edits) and TLS. A room ticket never reaches a
//! log or an error; [`Ticket`](wordcraft_collab_client::Ticket) already keeps it out of `Debug`.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use craft_live::{Body, Scope};
use wordcraft_collab_adapter::Edit;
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
/// builds it, and the seam's `since` replays only what the replica missed.
pub struct CabinetSession {
    endpoint: Endpoint,
    display: String,
    role: Role,
    client: Option<Client>,
    /// The wire scope → the last sequence that wrote it, learned from the room's journal.
    scopes: BTreeMap<String, u64>,
    /// The last wire sequence this handle decoded into [`CabinetSession::scopes`].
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
            scanned: 0,
            own_presence: Presence::default(),
        }
    }

    /// The role this handle joined as; the ticket may grant more than a viewer.
    pub fn role(&self) -> Role {
        self.role
    }

    /// Decode every entry this handle has not scanned yet into the scope table.
    fn scan_new(&mut self) -> Result<(), Refusal> {
        let tail = self.client.as_ref().map(|client| client.tail(self.scanned)).unwrap_or_default();
        for entry in &tail {
            self.record(entry)?;
        }
        if let Some(last) = tail.last() {
            self.scanned = self.scanned.max(last.sequence);
        }
        Ok(())
    }

    /// Note the scopes one sequenced edit wrote, so a later submission built before it is stale.
    fn note(&mut self, version: u64, edit: &Edit) {
        for name in wire_scopes(edit) {
            let held = self.scopes.entry(name).or_insert(0);
            *held = (*held).max(version);
        }
    }

    fn record(&mut self, entry: &EntryView) -> Result<(), Refusal> {
        let delivery = decode_entry(entry)?;
        self.note(entry.sequence, &delivery.edit);
        Ok(())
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
        let client = match since {
            Some(sequence) => self.endpoint.resume_from(&self.display, sequence),
            None => self.endpoint.join(&self.display),
        }
        .map_err(map_error)?;
        let granted = wire_role(client.peer().role.as_str());
        if role != Role::Viewer && granted == Role::Viewer {
            return Err(Refusal::new(RefusalCode::BadRequest, format!("the ticket joined as a viewer; this handle asked for {role:?}")));
        }
        self.role = role;
        self.scopes.clear();
        self.scanned = client.sequence();
        for entry in client.entries() {
            let delivery = decode_entry(entry)?;
            for name in wire_scopes(&delivery.edit) {
                let held = self.scopes.entry(name).or_insert(0);
                *held = (*held).max(entry.sequence);
            }
        }
        let join = Join {
            version: client.sequence(),
            // The wire's replica is a process generation; the adapter's identity space grants one
            // byte. The listener bounds a room at 64 peers, so consecutive generations never share
            // the low byte inside one room.
            replica: client.replica() as u8,
            replay: client.entries().iter().map(decode_entry).collect::<Result<Vec<_>, _>>()?,
            crdt_version: 0,
            crdt_replay: Vec::new(),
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
        let version = answer?;
        for name in wire_scopes(&edit) {
            let written = self.scopes.entry(name).or_insert(0);
            *written = (*written).max(version);
        }
        Ok(Accepted { version })
    }

    fn receive(&mut self, since: u64) -> Result<Vec<Delivery>, Refusal> {
        let entries = {
            let client = self.client.as_mut().ok_or_else(|| Refusal::new(RefusalCode::Resync, "the handle has not joined a room"))?;
            client.receive(since).map_err(map_error)?
        };
        let mut deliveries = Vec::with_capacity(entries.len());
        for entry in &entries {
            let delivery = decode_entry(entry)?;
            self.note(entry.sequence, &delivery.edit);
            deliveries.push(delivery);
            self.scanned = self.scanned.max(entry.sequence);
        }
        Ok(deliveries)
    }

    fn submit_crdt(&mut self, _update: Vec<u8>) -> Result<Accepted, Refusal> {
        Err(Refusal::new(
            RefusalCode::Unsupported,
            "the listener numbers crdt.* bodies in the edit journal; this transport carries the edit line only",
        ))
    }

    fn crdt_updates(&mut self, _since: u64) -> Result<Vec<CrdtDelivery>, Refusal> {
        Ok(Vec::new())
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
            "the cabinet commit callback is not part of the listener"
        } else if self.role.may_edit() {
            "an editor writes but does not commit"
        } else {
            "a viewer does not commit"
        };
        Err(CommitRefusal::new(code, detail))
    }

    fn lease(&self) -> Option<Lease> {
        None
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

fn decode_entry(entry: &EntryView) -> Result<Delivery, Refusal> {
    let payload = match &entry.body {
        WireBody::Command { payload, .. } => payload,
        WireBody::Crdt { .. } => {
            return Err(Refusal::new(
                RefusalCode::Unsupported,
                format!("entry {} is a crdt.* body; this transport numbers the edit line only", entry.sequence),
            ));
        }
        WireBody::Frame { .. } => {
            return Err(Refusal::new(RefusalCode::Unsupported, format!("entry {} is an opaque frame, not an edit", entry.sequence)));
        }
    };
    let bytes = STANDARD.decode(payload.as_bytes()).map_err(|_| Refusal::new(RefusalCode::BadRequest, "the body payload is not base64"))?;
    let (_, edit) = decode_edit(&bytes).map_err(|error| Refusal::new(RefusalCode::BadRequest, error.to_string()))?;
    // The wire envelope carries no author; the adapter applies the edit without one. A panel that
    // names the author reads it from the edit's own comment or tracked-change record.
    Ok(Delivery { version: entry.sequence, author: String::new(), edit })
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
