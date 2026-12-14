//! The cabinet's link against the real listener: the ticket in the join frame, the join snapshot,
//! a resume by sequence after a break and a viewer's refusal.
//!
//! Every case dials `wordcraft_collab_server` over a real TCP socket and a real RFC 6455 upgrade,
//! and mints its tickets with the listener's own HS256 signer, so the two halves are tested as they
//! are deployed.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use craft_live::{Body, Role, Scope};
use wordcraft_collab_client::{ClientError, Endpoint, Ticket, WireBody, now_secs};
use wordcraft_collab_server::auth::{self, Claims};
use wordcraft_collab_server::server;
use wordcraft_collab_server::{AppState, CommitSink, Config, TlsFiles};

mod commit;
mod seam;
mod tls;

const SECRET: &[u8] = b"cabinet-test-secret";
const DOC: &str = "cabinet-doc";
const SCOPE: &str = "wordcraft:edit";

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

fn temp_dir() -> PathBuf {
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_nanos()).unwrap_or(0);
    std::env::temp_dir().join(format!("wordcraft-collab-client-{}-{stamp}-{}", std::process::id(), NEXT_DIR.fetch_add(1, Ordering::Relaxed)))
}

fn start(dir: PathBuf) -> (Arc<AppState>, SocketAddr, thread::JoinHandle<()>) {
    start_with(dir, None)
}

/// The certificate and key the TLS cases' listener presents: our own test pair, valid for a
/// century, with `127.0.0.1` and `localhost` in its SANs.
fn fixtures() -> TlsFiles {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/cabinet/tls");
    TlsFiles { cert: dir.join("room.pem"), key: dir.join("room-key.pem") }
}

fn start_tls(dir: PathBuf) -> (Arc<AppState>, SocketAddr, thread::JoinHandle<()>) {
    start_with(dir, Some(fixtures()))
}

fn start_with(dir: PathBuf, tls: Option<TlsFiles>) -> (Arc<AppState>, SocketAddr, thread::JoinHandle<()>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let addr = listener.local_addr().expect("addr");
    let config = Config { bind: "127.0.0.1:0".to_owned(), jwt_secret: SECRET.to_vec(), data_dir: dir, max_rooms: 8, max_peers: 8, tls };
    let state = Arc::new(AppState::new(config));
    let serving = Arc::clone(&state);
    let handle = thread::spawn(move || server::serve(serving, listener).expect("serve"));
    (state, addr, handle)
}

/// A listener whose commit callback is `sink`: the cabinet's file store behind the wire.
fn start_with_sink(dir: PathBuf, sink: Arc<dyn CommitSink>) -> (Arc<AppState>, SocketAddr, thread::JoinHandle<()>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let addr = listener.local_addr().expect("addr");
    let config = Config { bind: "127.0.0.1:0".to_owned(), jwt_secret: SECRET.to_vec(), data_dir: dir, max_rooms: 8, max_peers: 8, tls: None };
    let state = Arc::new(AppState::new(config).with_sink(sink));
    let serving = Arc::clone(&state);
    let handle = thread::spawn(move || server::serve(serving, listener).expect("serve"));
    (state, addr, handle)
}

fn stop(state: &Arc<AppState>, addr: SocketAddr, handle: thread::JoinHandle<()>) {
    state.shutdown();
    let _ = std::net::TcpStream::connect(addr);
    handle.join().expect("server thread");
}

/// A cabinet ticket for `doc`, as the cabinet's issuer signs it.
fn ticket(role: Role, sub: &str) -> Ticket {
    let exp = now_secs() + 600;
    let claims = Claims { sub: sub.to_owned(), doc: DOC.to_owned(), role, sid: format!("cabinet-{sub}"), exp };
    Ticket::new(auth::sign(&claims, SECRET).expect("sign"), exp)
}

fn command(scope: &str, payload: &[u8]) -> Body {
    Body::Command { scope: Scope::new(scope), payload: payload.to_vec() }
}

fn wire(body: &Body) -> WireBody {
    WireBody::from_body(body)
}

/// Ask `read` until it has an answer: the listener flushes a peer's outbox on its poll, so a
/// message the room sent may reach this socket a poll later.
fn until<T>(mut read: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(value) = read() {
            return value;
        }
        assert!(Instant::now() < deadline, "the room never answered");
        thread::sleep(Duration::from_millis(20));
    }
}

/// Wait until the room holds `expected` peers: a detach reaches the listener on its own thread.
fn wait_for_peers(state: &Arc<AppState>, expected: usize) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let count = state.room(DOC).expect("room lookup").map(|room| room.peers()).unwrap_or(0);
        if count == expected {
            return;
        }
        assert!(Instant::now() < deadline, "the room still holds {count} peers, expected {expected}");
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_late_join_reads_the_room_snapshot() {
    let (state, addr, handle) = start(temp_dir());
    let mut alice = Endpoint::new(addr, DOC, ticket(Role::Edit, "alice")).join("alice").expect("alice joins");
    assert_eq!(alice.sequence(), 0);
    assert!(alice.entries().is_empty());
    assert_eq!(alice.peer().role, "edit");
    assert_eq!(alice.document(), DOC);

    alice.acquire(SCOPE, 60_000).expect("acquire");
    let first = command(SCOPE, b"first");
    assert_eq!(alice.submit(first.clone()).expect("submit"), 1);

    // A peer that arrives after the edit joins from the document and reads it in the join tail.
    let bob = Endpoint::new(addr, DOC, ticket(Role::View, "bob")).join("bob").expect("bob joins");
    assert_eq!(bob.sequence(), 1);
    assert_eq!(bob.entries().len(), 1);
    assert_eq!(bob.entries()[0].sequence, 1);
    assert_eq!(bob.entries()[0].body, wire(&first));
    assert_eq!(bob.peer().role, "view");

    // The room told the first peer that a second one joined.
    until(|| {
        alice.drain(wordcraft_collab_client::QUIET).expect("drain");
        alice.presence().iter().any(|peer| peer.display == "bob").then_some(())
    });
    stop(&state, addr, handle);
}

#[test]
fn a_break_replays_only_the_missed_tail() {
    let (state, addr, handle) = start(temp_dir());
    let mut alice = Endpoint::new(addr, DOC, ticket(Role::Edit, "alice")).join("alice").expect("alice joins");
    alice.acquire(SCOPE, 60_000).expect("acquire");
    assert_eq!(alice.submit(command(SCOPE, b"one")).expect("submit"), 1);
    alice.detach();
    assert!(!alice.is_live());
    wait_for_peers(&state, 0);

    let mut bob = Endpoint::new(addr, DOC, ticket(Role::Edit, "bob")).join("bob").expect("bob joins");
    bob.acquire(SCOPE, 60_000).expect("acquire");
    let missed = [command(SCOPE, b"two"), command(SCOPE, b"three")];
    assert_eq!(bob.submit(missed[0].clone()).expect("two"), 2);
    assert_eq!(bob.submit(missed[1].clone()).expect("three"), 3);

    // The cabinet refreshes the ticket; the replica rejoins at the point it holds and reads only
    // what it missed.
    let mut endpoint = Endpoint::new(addr, DOC, ticket(Role::Edit, "alice"));
    endpoint.refresh(ticket(Role::Edit, "alice"));
    let resumed = endpoint.resume_from("alice", 1).expect("resume");
    assert_eq!(resumed.sequence(), 3);
    assert_eq!(resumed.entries().len(), 2);
    let tail: Vec<WireBody> = resumed.tail(1).iter().map(|entry| entry.body.clone()).collect();
    assert_eq!(tail, missed.iter().map(wire).collect::<Vec<_>>());
    stop(&state, addr, handle);
}

#[test]
fn an_expired_ticket_is_refused_here_and_an_unknown_point_asks_for_the_document() {
    let (state, addr, handle) = start(temp_dir());
    let mut endpoint = Endpoint::new(addr, DOC, Ticket::new("not-a-token", now_secs().saturating_sub(60)));
    assert!(!endpoint.ticket().accepts(now_secs()));
    assert_eq!(endpoint.join("alice").err(), Some(ClientError::Expired));

    endpoint.refresh(ticket(Role::Edit, "alice"));
    assert!(endpoint.ticket().accepts(now_secs()));
    let error = endpoint.resume_from("alice", 5).expect_err("a point ahead of the room");
    assert!(matches!(error, ClientError::Resync { .. }), "the room answered {error}");

    let joined = endpoint.join("alice").expect("the document is the fallback");
    assert_eq!(joined.sequence(), 0);
    stop(&state, addr, handle);
}

#[test]
fn a_viewer_reads_and_its_submission_is_refused() {
    let (state, addr, handle) = start(temp_dir());
    let mut alice = Endpoint::new(addr, DOC, ticket(Role::Edit, "alice")).join("alice").expect("alice joins");
    alice.acquire(SCOPE, 60_000).expect("acquire");
    assert_eq!(alice.submit(command(SCOPE, b"one")).expect("submit"), 1);

    let mut viewer = Endpoint::new(addr, DOC, ticket(Role::View, "bob")).join("bob").expect("a viewer joins");
    assert_eq!(viewer.tail(0).len(), 1);
    assert_eq!(viewer.submit(command(SCOPE, b"nope")), Err(ClientError::ReadOnly));
    let room = state.room(DOC).expect("room lookup").expect("open");
    assert_eq!(room.sequence(), 1, "the refusal sequenced nothing");

    // The socket stays open: a viewer still reads what comes next.
    assert_eq!(alice.submit(command(SCOPE, b"two")).expect("submit"), 2);
    let after = until(|| {
        let tail = viewer.receive(1).expect("receive");
        (!tail.is_empty()).then_some(tail)
    });
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].sequence, 2);
    stop(&state, addr, handle);
}
