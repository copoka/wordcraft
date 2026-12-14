//! The listener's behaviour at the boundaries TASK §7 names: tickets, the room map, limits, the
//! journal on disk and the frames two peers exchange.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use craft_live::{Body, Role};
use craft_live_relay::Journal;
use wordcraft_collab_server::auth::{self, AuthError, Claims};
use wordcraft_collab_server::frame::{ClientMsg, Resume, ServerMsg, WireBody};
use wordcraft_collab_server::server;
use wordcraft_collab_server::store::FileJournal;
use wordcraft_collab_server::{AppState, Config};

const SECRET: &[u8] = b"test-secret";

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

fn temp_dir() -> PathBuf {
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_nanos()).unwrap_or(0);
    std::env::temp_dir().join(format!("wordcraft-collab-server-{}-{stamp}-{}", std::process::id(), NEXT_DIR.fetch_add(1, Ordering::Relaxed)))
}

fn config(dir: PathBuf) -> Config {
    Config { bind: "127.0.0.1:0".to_owned(), jwt_secret: SECRET.to_vec(), data_dir: dir, max_rooms: 8, max_peers: 8, tls: None }
}

fn start(dir: PathBuf) -> (Arc<AppState>, SocketAddr, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let addr = listener.local_addr().expect("addr");
    let state = Arc::new(AppState::new(config(dir)));
    let serving = Arc::clone(&state);
    let handle = thread::spawn(move || server::serve(serving, listener).expect("serve"));
    (state, addr, handle)
}

fn stop(state: &Arc<AppState>, addr: SocketAddr, handle: thread::JoinHandle<()>) {
    state.shutdown();
    let _ = TcpStream::connect(addr);
    handle.join().expect("server thread");
}

fn token(doc: &str, role: Role, exp: u64) -> String {
    let claims = Claims { sub: "alice".to_owned(), doc: doc.to_owned(), role, sid: "cabinet-session".to_owned(), exp };
    auth::sign(&claims, SECRET).expect("sign")
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_secs()).unwrap_or(0)
}

fn http_get(addr: SocketAddr, path: &str) -> (u16, String) {
    let mut stream = TcpStream::connect(addr).expect("connect");
    stream.set_read_timeout(Some(Duration::from_secs(5))).expect("timeout");
    write!(stream, "GET {path} HTTP/1.1\r\nHost: test\r\nConnection: close\r\n\r\n").expect("write");
    let mut answer = String::new();
    stream.read_to_string(&mut answer).expect("read");
    let status = answer.split_whitespace().nth(1).and_then(|code| code.parse().ok()).expect("status");
    let body = answer.split_once("\r\n\r\n").map(|(_, body)| body.to_owned()).unwrap_or_default();
    (status, body)
}

struct Ws {
    stream: TcpStream,
}

impl Ws {
    fn join(addr: SocketAddr, ticket: &str, display: &str, resume: Resume) -> Result<(Ws, ServerMsg), Box<ServerMsg>> {
        let mut stream = TcpStream::connect(addr).expect("connect");
        stream.set_read_timeout(Some(Duration::from_secs(5))).expect("timeout");
        write!(
            stream,
            "GET /ws HTTP/1.1\r\nHost: test\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
        )
        .expect("upgrade");
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            stream.read_exact(&mut byte).expect("head");
            head.push(byte[0]);
        }
        assert_eq!(&head[..9], b"HTTP/1.1 ", "the listener answered {head:?}");
        let mut ws = Ws { stream };
        ws.send(&ClientMsg::Join { token: ticket.to_owned(), display: display.to_owned(), resume });
        match ws.recv() {
            joined @ ServerMsg::Joined { .. } => Ok((ws, joined)),
            refused => Err(Box::new(refused)),
        }
    }

    fn send(&mut self, message: &ClientMsg) {
        let payload = serde_json::to_vec(message).expect("encode");
        write_client_frame(&mut self.stream, 0x1, &payload);
    }

    fn recv(&mut self) -> ServerMsg {
        loop {
            let (opcode, payload) = read_client_frame(&mut self.stream);
            match opcode {
                0x1 => return serde_json::from_slice(&payload).expect("server message"),
                0x8 => panic!("the room closed the socket"),
                _ => continue,
            }
        }
    }

    fn recv_until(&mut self, wanted: fn(&ServerMsg) -> bool) -> ServerMsg {
        for _ in 0..12 {
            let message = self.recv();
            if wanted(&message) {
                return message;
            }
        }
        panic!("the wanted message never arrived");
    }
}

fn write_client_frame(stream: &mut TcpStream, opcode: u8, payload: &[u8]) {
    let mut frame = vec![0x80 | opcode];
    let length = payload.len();
    if length < 126 {
        frame.push(0x80 | length as u8);
    } else if length <= usize::from(u16::MAX) {
        frame.push(0x80 | 126);
        frame.extend_from_slice(&(length as u16).to_be_bytes());
    } else {
        frame.push(0x80 | 127);
        frame.extend_from_slice(&(length as u64).to_be_bytes());
    }
    let mask = [0x11u8, 0x22, 0x33, 0x44];
    frame.extend_from_slice(&mask);
    frame.extend(payload.iter().enumerate().map(|(index, byte)| byte ^ mask[index % 4]));
    stream.write_all(&frame).expect("frame");
}

fn read_client_frame(stream: &mut TcpStream) -> (u8, Vec<u8>) {
    let mut head = [0u8; 2];
    stream.read_exact(&mut head).expect("frame head");
    let opcode = head[0] & 0x0f;
    let length = match head[1] & 0x7f {
        126 => {
            let mut extended = [0u8; 2];
            stream.read_exact(&mut extended).expect("length");
            usize::from(u16::from_be_bytes(extended))
        }
        127 => {
            let mut extended = [0u8; 8];
            stream.read_exact(&mut extended).expect("length");
            usize::try_from(u64::from_be_bytes(extended)).expect("length fits")
        }
        short => usize::from(short),
    };
    let mut payload = vec![0u8; length];
    stream.read_exact(&mut payload).expect("payload");
    (opcode, payload)
}

fn is_entry(message: &ServerMsg) -> bool {
    matches!(message, ServerMsg::Entry { .. })
}

fn command(scope: &str, payload: &[u8]) -> Body {
    Body::Command { scope: craft_live::Scope::new(scope), payload: payload.to_vec() }
}

#[test]
fn health_and_metrics_answer_before_any_ticket() {
    let (state, addr, handle) = start(temp_dir());
    let (status, body) = http_get(addr, "/healthz");
    assert_eq!(status, 200);
    assert!(body.contains("\"status\":\"ok\""));
    assert!(body.contains("\"rooms\":0"));

    let (status, body) = http_get(addr, "/metrics");
    assert_eq!(status, 200);
    assert!(body.contains("wordcraft_collab_rooms 0"));
    let total = body
        .lines()
        .find_map(|line| line.strip_prefix("wordcraft_collab_connections_total "))
        .and_then(|value| value.parse::<u64>().ok())
        .expect("connections counter");
    assert!(total >= 1);
    stop(&state, addr, handle);
}

#[test]
fn two_peers_see_one_ordered_entry_and_a_viewer_is_refused() {
    let (state, addr, handle) = start(temp_dir());
    let (mut editor, _joined) = Ws::join(addr, &token("doc-a", Role::Edit, now_secs() + 600), "alice", Resume::New).expect("editor");
    let (mut viewer, _joined) = Ws::join(addr, &token("doc-a", Role::View, now_secs() + 600), "bob", Resume::New).expect("viewer");

    editor.send(&ClientMsg::Acquire { scope: "wordcraft:edit".to_owned(), ttl_ms: 60_000 });
    editor.send(&ClientMsg::Submit { body: WireBody::from_body(&command("wordcraft:edit", b"first")) });
    let entry = viewer.recv_until(is_entry);
    let ServerMsg::Entry { sequence, .. } = entry else { unreachable!() };
    assert_eq!(sequence, 1);

    viewer.send(&ClientMsg::Submit { body: WireBody::from_body(&command("wordcraft:edit", b"nope")) });
    let refused = viewer.recv_until(|message| matches!(message, ServerMsg::Refused { .. }));
    let ServerMsg::Refused { code, .. } = refused else { unreachable!() };
    assert_eq!(code, "read_only");
    let room = state.room("doc-a").expect("room").expect("open");
    assert_eq!(room.sequence(), 1);
    stop(&state, addr, handle);
}

#[test]
fn a_resume_point_ahead_of_the_room_is_sequence_ahead() {
    let (state, addr, handle) = start(temp_dir());
    let ahead = match Ws::join(addr, &token("doc-a", Role::Edit, now_secs() + 600), "alice", Resume::After { sequence: 5 }) {
        Ok(_) => panic!("a point ahead of the room was served"),
        Err(refused) => *refused,
    };
    assert!(matches!(ahead, ServerMsg::Refused { ref code, .. } if code == "sequence_ahead"), "the room answered {ahead:?}");
    stop(&state, addr, handle);
}

#[test]
fn a_scope_lock_refuses_the_second_writer_until_it_is_released() {
    let (state, addr, handle) = start(temp_dir());
    let (mut alice, _joined) = Ws::join(addr, &token("doc-a", Role::Edit, now_secs() + 600), "alice", Resume::New).expect("alice");
    let (mut bob, _joined) = Ws::join(addr, &token("doc-a", Role::Edit, now_secs() + 600), "bob", Resume::New).expect("bob");

    alice.send(&ClientMsg::Acquire { scope: "wordcraft:edit".to_owned(), ttl_ms: 60_000 });
    bob.send(&ClientMsg::Submit { body: WireBody::from_body(&command("wordcraft:edit", b"bob")) });
    let refused = bob.recv_until(|message| matches!(message, ServerMsg::Refused { .. }));
    let ServerMsg::Refused { code, .. } = refused else { unreachable!() };
    assert_eq!(code, "locked");

    alice.send(&ClientMsg::Release { scope: "wordcraft:edit".to_owned() });
    // The release and bob's request travel on two connections, so bob's acquire could reach the
    // room first. Alice's own submit, sent on the same connection right after the release, is
    // refused `locked` only once the release has landed: reading that refusal orders the two.
    alice.send(&ClientMsg::Submit { body: WireBody::from_body(&command("wordcraft:edit", b"alice")) });
    let after_release = alice.recv_until(|message| matches!(message, ServerMsg::Refused { .. }));
    assert!(matches!(after_release, ServerMsg::Refused { ref code, .. } if code == "locked"), "the room answered {after_release:?}");
    bob.send(&ClientMsg::Acquire { scope: "wordcraft:edit".to_owned(), ttl_ms: 60_000 });
    bob.send(&ClientMsg::Submit { body: WireBody::from_body(&command("wordcraft:edit", b"bob")) });
    let entry = bob.recv_until(is_entry);
    let ServerMsg::Entry { sequence, .. } = entry else { unreachable!() };
    assert_eq!(sequence, 1);
    stop(&state, addr, handle);
}

#[test]
fn an_expired_ticket_and_a_malformed_one_are_refused() {
    let (state, addr, handle) = start(temp_dir());
    let expired = token("doc-a", Role::Edit, now_secs().saturating_sub(1));
    let refused = match Ws::join(addr, &expired, "alice", Resume::New) {
        Ok(_) => panic!("an expired ticket was accepted"),
        Err(refused) => *refused,
    };
    assert!(matches!(refused, ServerMsg::Refused { ref code, .. } if code == "expired"));
    let err = auth::verify("not-a-token", SECRET, now_secs(), "doc-a");
    assert_eq!(err, Err(AuthError { code: "malformed", message: "a token has three dot-separated parts" }));
    stop(&state, addr, handle);
}

#[test]
fn a_restart_replays_the_journal_and_the_sequence_from_disk() {
    let dir = temp_dir();
    let (state, addr, handle) = start(dir.clone());
    let (mut editor, _joined) = Ws::join(addr, &token("doc-a", Role::Edit, now_secs() + 600), "alice", Resume::New).expect("editor");
    editor.send(&ClientMsg::Acquire { scope: "wordcraft:edit".to_owned(), ttl_ms: 60_000 });
    editor.send(&ClientMsg::Submit { body: WireBody::from_body(&command("wordcraft:edit", b"durable")) });
    let ServerMsg::Entry { sequence, .. } = editor.recv_until(is_entry) else { unreachable!() };
    assert_eq!(sequence, 1);
    stop(&state, addr, handle);

    let (state, addr, handle) = start(dir);
    let (_ws, joined) = Ws::join(addr, &token("doc-a", Role::Edit, now_secs() + 600), "bob", Resume::New).expect("rejoin");
    let ServerMsg::Joined { sequence, tail, .. } = joined else { unreachable!() };
    assert_eq!(sequence, 1);
    assert_eq!(tail.len(), 1);
    assert_eq!(tail[0].body, WireBody::from_body(&command("wordcraft:edit", b"durable")));
    stop(&state, addr, handle);
}

#[test]
fn a_torn_tail_is_dropped_and_a_corrupt_record_is_refused() {
    let dir = temp_dir();
    let path = dir.join("journal.clv");
    {
        let journal = FileJournal::open(&path).expect("open");
        journal.append(b"one").expect("append");
        journal.append(b"two").expect("append");
        assert_eq!(journal.records(), 2);
    }
    {
        let mut file = std::fs::OpenOptions::new().append(true).open(&path).expect("append file");
        file.write_all(&[9, 9, 9]).expect("junk");
    }
    let journal = FileJournal::open(&path).expect("reopen");
    assert_eq!(journal.records(), 2);
    assert_eq!(journal.read_all().expect("read").len(), 2);

    let mut raw = std::fs::read(&path).expect("read");
    raw[5] ^= 0xff;
    std::fs::write(&path, raw).expect("write");
    assert!(FileJournal::open(&path).is_err(), "a corrupt record must not be skipped");
}
