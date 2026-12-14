//! WordCraft's cabinet-side link to a live room.
//!
//! §5.110 put the room's listener on truth (`crates/collab-server`): one `craft_live_relay::Relay`
//! per document, an RFC 6455 socket and an HS256 ticket verified before the first call. This crate
//! is its other half. The cabinet dials the listener with the ticket in the join frame, joins from
//! the room's snapshot — or from the sequence its replica already applied — keeps the entries in
//! sequence order and reconnects with a refreshed ticket, replaying only what it missed.
//!
//! Three things this half decides and the listener does not:
//!
//! - **The ticket is the cabinet's.** [`Ticket`] carries the token and its `exp`. An [`Endpoint`]
//!   refuses to dial one the clock has passed and [`Endpoint::refresh`] swaps in the next ticket
//!   before a reconnect. A token never reaches a log, a `Debug` line or an error string: a refusal
//!   names its code and nothing else.
//! - **The join is a snapshot.** A fresh join answers the room's whole journal as the join tail
//!   ([`Endpoint::join`]), so a peer that arrives late reads the same document as one that watched
//!   every entry.
//! - **The resume is a sequence.** After a broken socket a client rejoins at its own sequence
//!   ([`Endpoint::resume_from`]): the room answers only the entries the replica missed. A point the
//!   room cannot serve is [`ClientError::Resync`] — the peer starts from the document instead of an
//!   incomplete tail.
//!
//! The room never parses a body and neither does this link: an entry crosses it as the shared
//! [`Body`](craft_live::Body) (a command, a `crdt.*` update or a frame), the same for scope locks
//! and presence. The envelope is `wordcraft-collab-wire`, one definition shared with the listener,
//! so the two halves cannot drift; the headless case drives the real listener over a real socket.
//!
//! The link is native: it dials `std::net`. The web path has its own host bridge
//! (`docs/collab/host-bridge.md`) and does not use this crate. [`Tls`] puts the same frames under a
//! verified TLS layer (`Endpoint::with_tls`). A commit crosses the same socket: the window that
//! holds the lease sends the room's `.docx` with the expected etag, and the room answers the
//! cabinet's version or a refusal; the lease names the cabinet session that may commit.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

mod client;
mod endpoint;
mod journal;
mod link;
mod tls;

pub use client::{Client, ClientError, Committed, QUIET};
pub use endpoint::{Endpoint, Ticket, now_secs};
pub use journal::{Gap, Journal};
pub use link::Link;
pub use tls::Tls;
pub use wordcraft_collab_wire::frame::{EntryView, LockView, PeerView, PresenceView, Resume, ServerMsg, WireBody};
