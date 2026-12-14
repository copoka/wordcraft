//! The WordCraft room's envelope, shared by the listener and the cabinet's link to it.
//!
//! One definition of a frame, so the two halves cannot drift. [`frame`] names the JSON a client
//! sends and a room answers, with the opaque [`Body`](craft_live::Body) base64 inside, and the RFC
//! 6455 helpers the listener uses (the upgrade answer, the `101` key, an unmasked server frame and
//! a masked client frame read back). [`auth`] verifies the HS256 ticket a cabinet session carries
//! and can sign one for a host or a test; real issuance stays with the cabinet. [`pem`] reads the
//! certificates and the key a TLS listener and its client are set up from.
//!
//! Nothing here opens a socket: a frame is written to or read from anything that implements
//! [`std::io::Write`]/[`std::io::Read`], so a listener, a client and a test all use the same
//! bytes. The room never parses a payload, and neither does this crate: a command, a `crdt.*` body
//! and a frame cross it as opaque bytes.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

pub mod auth;
pub mod frame;
pub mod pem;
