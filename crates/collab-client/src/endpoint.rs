//! Where the cabinet dials: the address, the document and the ticket it holds right now.
//!
//! The cabinet issues the ticket; this link only carries it, and carries it once — into the join
//! frame. An [`Endpoint`] is what a window keeps across a reconnect: the address and document stay,
//! [`Endpoint::refresh`] swaps the token the cabinet handed over, and a token the clock has passed
//! is refused here rather than sent.

use std::fmt;
use std::net::SocketAddr;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use wordcraft_collab_wire::frame::{ClientMsg, Resume, ServerMsg};

use crate::client::{Client, ClientError};
use crate::link::{DIAL_TIMEOUT, Link};
use crate::tls::Tls;

/// How long the room's answer to the join may take.
const JOIN_WAIT: Duration = Duration::from_secs(10);

/// A cabinet ticket: the HS256 token and the instant it stops being accepted.
///
/// The token is read once, into the join frame, and is deliberately absent from [`Debug`]: a
/// secret never reaches a log line or a panel.
#[derive(Clone)]
pub struct Ticket {
    token: String,
    exp: u64,
}

impl Ticket {
    /// A ticket the cabinet issued: the signed token and its `exp` in seconds since the epoch.
    pub fn new(token: impl Into<String>, exp: u64) -> Ticket {
        Ticket { token: token.into(), exp }
    }

    /// The instant the token stops being accepted.
    pub fn exp(&self) -> u64 {
        self.exp
    }

    /// Whether the room would still accept it at `now`.
    pub fn accepts(&self, now: u64) -> bool {
        self.exp > now
    }

    pub(crate) fn token(&self) -> &str {
        &self.token
    }
}

impl fmt::Debug for Ticket {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Ticket").field("exp", &self.exp).finish_non_exhaustive()
    }
}

/// The room of one document, at one listener, under the ticket the cabinet holds for it.
///
/// A plain endpoint dials a plain socket; [`Endpoint::with_tls`] adds the trust anchors a TLS
/// listener's certificate is verified against, and every dial from then on uses them.
#[derive(Clone, Debug)]
pub struct Endpoint {
    addr: SocketAddr,
    document: String,
    ticket: Ticket,
    tls: Option<Tls>,
}

impl Endpoint {
    pub fn new(addr: SocketAddr, document: impl Into<String>, ticket: Ticket) -> Endpoint {
        Endpoint { addr, document: document.into(), ticket, tls: None }
    }

    /// Verify the listener against `tls`; a dial under it never falls back to plaintext.
    pub fn with_tls(mut self, tls: Tls) -> Endpoint {
        self.tls = Some(tls);
        self
    }

    /// The trust anchors this endpoint dials under, if any.
    pub fn tls(&self) -> Option<&Tls> {
        self.tls.as_ref()
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn document(&self) -> &str {
        &self.document
    }

    pub fn ticket(&self) -> &Ticket {
        &self.ticket
    }

    /// Swap in the cabinet's next ticket. The next dial uses it; a ticket already open keeps the
    /// session it joined, because the room checks a ticket once, in the join frame.
    pub fn refresh(&mut self, ticket: Ticket) {
        self.ticket = ticket;
    }

    /// Join the room from the document: the room answers its whole journal as the join tail.
    pub fn join(&self, display: &str) -> Result<Client, ClientError> {
        self.dial(display, Resume::New)
    }

    /// Rejoin after a break at `sequence`: the room answers only the entries this replica missed.
    ///
    /// A point the room cannot serve — a journal that starts later, or a sequence ahead of its
    /// counter — is [`ClientError::Resync`]: join from the document instead of applying an
    /// incomplete tail.
    pub fn resume_from(&self, display: &str, sequence: u64) -> Result<Client, ClientError> {
        self.dial(display, Resume::After { sequence }).map_err(|error| match error {
            ClientError::Refused { code, detail } if code == "sequence_ahead" || code == "storage" => ClientError::Resync { detail },
            other => other,
        })
    }

    fn dial(&self, display: &str, resume: Resume) -> Result<Client, ClientError> {
        if !self.ticket.accepts(now_secs()) {
            return Err(ClientError::Expired);
        }
        let mut link = Link::dial(self.addr, DIAL_TIMEOUT, self.tls.as_ref())?;
        link.send(&ClientMsg::Join { token: self.ticket.token().to_owned(), display: display.to_owned(), resume })?;
        match link.next(JOIN_WAIT)? {
            Some(joined @ ServerMsg::Joined { .. }) => Client::opened(self, display, link, joined),
            Some(ServerMsg::Refused { code, detail }) => Err(ClientError::refused(&code, &detail)),
            Some(_) => Err(ClientError::Handshake("the room answered the join with something else".to_owned())),
            None => Err(ClientError::Handshake("the room did not answer the join".to_owned())),
        }
    }
}

/// Seconds since the epoch, the clock a ticket's `exp` is written against.
pub fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_secs()).unwrap_or(0)
}
