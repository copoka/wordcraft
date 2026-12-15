//! The commit and the document lease over the wire: the window that holds the lease sends the
//! room's `.docx`, the listener hands it to the cabinet's callback, and a second cabinet session
//! waits for the lease to free. Every case dials the real listener over a real socket, with the
//! cabinet's file store behind the callback.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use craft_live::Role as LiveRole;
use wordcraft_collab_adapter::seam::{CommitRefusalCode, Role};
use wordcraft_collab_adapter::{DocSession, Edit};
use wordcraft_collab_cabinet::CabinetSession;
use wordcraft_collab_client::Endpoint;
use wordcraft_collab_server::{HttpCabinetSink, MemoryCabinet, frame};
use wordcraft_doc::props::CharProps;
use wordcraft_doc::{Block, Document, Paragraph, StoryRef};

use super::{DOC, start_with_sink, stop, temp_dir, ticket};

fn document(text: &str) -> Document {
    let mut doc = Document::new();
    doc.body.clear();
    doc.body.push(Arc::new(Block::Para(Paragraph::with_text(text, CharProps::default()))));
    doc
}

/// One window of the cabinet: the ticket names its cabinet session, the role names what it may do.
fn attach(addr: std::net::SocketAddr, sub: &str, role: Role, doc: &Document) -> DocSession {
    let transport = CabinetSession::new(Endpoint::new(addr, DOC, ticket(LiveRole::Edit, sub)), sub);
    DocSession::attach(sub, role, doc.clone(), Box::new(transport)).expect("the window joins")
}

/// The listener flushes a peer's outbox on its poll, so a lease change reaches the window a poll
/// later; read until it has.
fn sync_until_lease_frees(session: &mut DocSession) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        session.sync().expect("the tail is taken");
        if session.lease().is_none() {
            return;
        }
        assert!(Instant::now() < deadline, "the lease still reads {:?}", session.lease());
        thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_commit_crosses_the_wire_and_the_second_window_waits_for_the_lease() {
    let cabinet = MemoryCabinet::new();
    let (state, addr, handle) = start_with_sink(temp_dir(), Arc::new(cabinet.clone()));
    let base = document("hello");
    let mut alice = attach(addr, "alice", Role::Owner, &base);
    assert!(alice.lease().expect("the first owner holds the lease").held, "the window that opened first may commit");

    let block = alice.ids.id_at(0).expect("the paragraph has an id");
    alice.submit(Edit::InsertText { block, at: 5, text: " world".into() }).expect("alice types");

    // The window builds the file; the room hands it to the cabinet's callback.
    let first = alice.commit().expect("the cabinet takes the room's file");
    assert_eq!(first.version, 2, "the cabinet's own file version, not the room's");
    assert_eq!(cabinet.version(), 2);
    let stored = wordcraft_docx::read(&cabinet.bytes()).expect("the cabinet stores a .docx");
    assert_eq!(stored.plain_text(StoryRef::Body), "hello world", "the stored file carries the room's text");

    // A second window of another cabinet session reads the room but does not commit while the
    // lease lives; nothing reaches the cabinet.
    let mut bob = attach(addr, "bob", Role::Owner, &base);
    let lease = bob.lease().expect("the room names the lease to the second window");
    assert_eq!(lease.session, "cabinet-alice");
    assert!(!lease.held, "the second window does not hold the lease");
    let refused = bob.commit().expect_err("the second window waits for the lease");
    assert_eq!(refused.code, CommitRefusalCode::Lease);
    assert_eq!(cabinet.version(), 2, "the refused commit overwrote nothing");

    // The holder's window closes: the room frees the lease and the waiting window commits.
    drop(alice);
    sync_until_lease_frees(&mut bob);
    let second = bob.commit().expect("the next window commits after the handoff");
    assert_eq!(second.version, 3);
    let stored = wordcraft_docx::read(&cabinet.bytes()).expect("the cabinet took bob's file");
    assert_eq!(stored.plain_text(StoryRef::Body), bob.doc.plain_text(StoryRef::Body), "the cabinet took the room's text");
    // The room told every window who holds the lease; the window reads it on its next sync.
    bob.sync().expect("bob reads the lease he took");
    assert!(bob.lease().expect("bob holds the lease now").held);

    // The holder's window closes: the lease frees, and a window that reconnects takes it.
    drop(bob);
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let lease = state.room(DOC).expect("room lookup").and_then(|room| room.lease_session());
        if lease.is_none() {
            break;
        }
        assert!(Instant::now() < deadline, "the room still leases to {lease:?}");
        thread::sleep(Duration::from_millis(20));
    }
    let alice = attach(addr, "alice", Role::Owner, &base);
    assert!(alice.lease().expect("the reconnected window holds the lease").held, "the freed lease goes to the writer that joins");
    let mut bob = attach(addr, "bob", Role::Owner, &base);
    let refused = bob.commit().expect_err("the reconnected window took the lease");
    assert_eq!(refused.code, CommitRefusalCode::Lease);
    stop(&state, addr, handle);
}

#[test]
fn a_moved_cabinet_file_is_a_conflict_and_the_window_keeps_its_own_copy() {
    let cabinet = MemoryCabinet::new();
    let (state, addr, handle) = start_with_sink(temp_dir(), Arc::new(cabinet.clone()));
    let base = document("hello");
    let mut alice = attach(addr, "alice", Role::Owner, &base);
    let block = alice.ids.id_at(0).expect("the paragraph has an id");
    alice.submit(Edit::InsertText { block, at: 5, text: " world".into() }).expect("alice types");
    let published = alice.commit().expect("the first commit lands");
    assert_eq!(published.version, 2);

    // The cabinet's file moved outside the session: its etag is no longer the one the window holds.
    let outside = cabinet.edited_outside();
    let stored = cabinet.bytes();
    alice.submit(Edit::InsertText { block, at: 11, text: " again".into() }).expect("alice types on");

    let refused = alice.commit().expect_err("the cabinet did not take the stale etag");
    assert_eq!(refused.code, CommitRefusalCode::Conflict);
    assert!(refused.detail.contains(&outside.etag), "the refusal names the version the cabinet holds: {}", refused.detail);
    let copy = refused.copy.expect("the window's file comes back as the copy");
    let copy = wordcraft_docx::read(&copy).expect("the copy is a .docx");
    assert_eq!(copy.plain_text(StoryRef::Body), "hello world again", "the copy is the room as it stands");
    assert_eq!(cabinet.etag(), outside.etag, "the cabinet was not overwritten");
    assert_eq!(cabinet.bytes(), stored, "the cabinet still holds its own version");
    assert_eq!(alice.cabinet_etag(), Some("2"), "a refused commit leaves the etag the window has");
    stop(&state, addr, handle);
}

#[test]
fn a_file_larger_than_one_frame_commits_in_chunks() {
    let cabinet = MemoryCabinet::new();
    let (state, addr, handle) = start_with_sink(temp_dir(), Arc::new(cabinet.clone()));
    let mut alice = Endpoint::new(addr, DOC, ticket(LiveRole::Edit, "alice")).join("alice").expect("alice joins");
    let size = frame::MAX_COMMIT_FILE + 400_000;
    assert!(size <= frame::MAX_COMMIT_TOTAL);
    let bytes: Vec<u8> = (0..size).map(|index| (index % 251) as u8).collect();
    let committed = alice.commit(None, &bytes).expect("the cabinet takes a file larger than one frame");
    assert_eq!(committed.version, 2);
    assert_eq!(cabinet.bytes(), bytes, "the chunks reach the cabinet in order, whole");
    stop(&state, addr, handle);
}

#[test]
fn a_large_file_commits_by_reference_without_carrying_bytes() {
    let (base, seen, http) = http_cabinet(vec![(200, r#"{"version":2,"etag":"2"}"#.to_owned())]);
    let sink = HttpCabinetSink::new(&base).expect("the callback URL parses");
    let (state, addr, handle) = start_with_sink(temp_dir(), Arc::new(sink));
    let mut alice = Endpoint::new(addr, DOC, ticket(LiveRole::Edit, "alice")).join("alice").expect("alice joins");

    // A file over the inline total travels as a reference and a length only; no bytes cross the
    // room or the callback body.
    let size = frame::MAX_COMMIT_TOTAL + 4 * 1024 * 1024;
    let reference = "https://cabinet.example/api/v1/files/cabinet-doc/staging/ref-7";
    let committed = alice.commit_reference(None, reference, size).expect("the cabinet takes a commit by reference");
    assert_eq!(committed.version, 2);
    assert_eq!(committed.etag, "2");

    // The inline path over the total refuses explicitly and names the reference path.
    let oversized = vec![0u8; frame::MAX_COMMIT_TOTAL + 1];
    let refused = alice.commit(None, &oversized).expect_err("an inline commit over the total is refused");
    assert!(
        matches!(&refused, wordcraft_collab_client::ClientError::Refused { code, detail } if code == "too_large" && detail.contains("by reference")),
        "the refusal names the reference path: {refused}"
    );

    http.join().expect("the callback thread");
    let declared = size.to_string();
    let requests = seen.lock().expect("lock");
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].method, "PUT");
    assert_eq!(requests[0].target, "/api/v1/files/cabinet-doc/content");
    assert_eq!(requests[0].header("x-wordcraft-reference"), Some(reference));
    assert_eq!(requests[0].header("x-wordcraft-reference-size"), Some(declared.as_str()));
    assert_eq!(requests[0].header("content-length"), Some("0"));
    assert_eq!(requests[0].header("if-match"), None);
    assert!(requests[0].body.is_empty(), "no file bytes cross the room or the callback body");
    stop(&state, addr, handle);
}

#[test]
fn a_window_commits_by_reference_and_a_conflict_keeps_its_copy() {
    let (base, seen, http) = http_cabinet(vec![(200, r#"{"version":2,"etag":"2"}"#.to_owned()), (409, "the cabinet holds version 5".to_owned())]);
    let sink = HttpCabinetSink::new(&base).expect("the callback URL parses");
    let (state, addr, handle) = start_with_sink(temp_dir(), Arc::new(sink));
    let base_doc = document("hello");
    let mut alice = attach(addr, "alice", Role::Owner, &base_doc);
    let block = alice.ids.id_at(0).expect("the paragraph has an id");
    alice.submit(Edit::InsertText { block, at: 5, text: " world".into() }).expect("alice types");

    let reference = "https://cabinet.example/staging/ref-7";
    let committed = alice.commit_by_reference(reference).expect("the cabinet takes the reference");
    assert_eq!(committed.version, 2);
    assert_eq!(alice.cabinet_etag(), Some("2"));

    alice.submit(Edit::InsertText { block, at: 11, text: " again".into() }).expect("alice types on");
    let next = "https://cabinet.example/staging/ref-8";
    let refused = alice.commit_by_reference(next).expect_err("the cabinet did not take the stale etag");
    assert_eq!(refused.code, CommitRefusalCode::Conflict);
    let copy = refused.copy.expect("the window's own file comes back as the copy");
    let copy = wordcraft_docx::read(&copy).expect("the copy is a .docx");
    assert_eq!(copy.plain_text(StoryRef::Body), "hello world again", "the copy is the room as it stands");
    assert_eq!(alice.cabinet_etag(), Some("2"), "a refused commit leaves the etag the window has");

    http.join().expect("the callback thread");
    let requests = seen.lock().expect("lock");
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].header("x-wordcraft-reference"), Some(reference));
    assert_eq!(requests[0].header("if-match"), None);
    assert_eq!(requests[1].header("x-wordcraft-reference"), Some(next));
    assert_eq!(requests[1].header("if-match"), Some("2"));
    assert!(requests.iter().all(|request| request.body.is_empty()), "no reference commit inlines the file");
    stop(&state, addr, handle);
}

#[test]
fn a_commit_by_reference_without_a_capable_cabinet_is_refused_unavailable() {
    let cabinet = MemoryCabinet::new();
    let (state, addr, handle) = start_with_sink(temp_dir(), Arc::new(cabinet.clone()));
    let base = document("hello");
    let mut alice = attach(addr, "alice", Role::Owner, &base);
    let refused = alice.commit_by_reference("https://cabinet.example/staging/ref-1").expect_err("the store cannot resolve a reference");
    assert_eq!(refused.code, CommitRefusalCode::Unavailable);
    assert!(refused.detail.contains("reference"), "the refusal names the reference path: {}", refused.detail);
    assert_eq!(cabinet.version(), 1, "a refused reference commit stores nothing");
    stop(&state, addr, handle);
}

#[test]
fn a_reference_commit_maps_an_unavailable_callback_explicitly() {
    let (base, _seen, http) = http_cabinet(vec![(410, "the staged reference expired".to_owned()), (503, "down".to_owned())]);
    let sink = HttpCabinetSink::new(&base).expect("the callback URL parses");
    let (state, addr, handle) = start_with_sink(temp_dir(), Arc::new(sink));
    let mut alice = Endpoint::new(addr, DOC, ticket(LiveRole::Edit, "alice")).join("alice").expect("alice joins");
    let reference = "https://cabinet.example/staging/ref-1";

    let expired = alice.commit_reference(None, reference, 17 * 1024 * 1024).expect_err("410 is unavailable");
    match &expired {
        wordcraft_collab_client::ClientError::Refused { code, detail } => {
            assert_eq!(code, "unavailable");
            assert!(detail.contains("staged reference expired"), "the cabinet's reason reaches the window: {detail}");
        }
        other => unreachable!("expected a refusal, got {other:?}"),
    }
    let down = alice.commit_reference(None, reference, 17 * 1024 * 1024).expect_err("503 is unavailable");
    assert!(
        matches!(&down, wordcraft_collab_client::ClientError::Refused { code, .. } if code == "unavailable"),
        "a down callback refuses explicitly: {down}"
    );
    http.join().expect("the callback thread");
    stop(&state, addr, handle);
}

/// One request the test cabinet's HTTP callback received.
struct HttpRequest {
    method: String,
    target: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl HttpRequest {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str())
    }
}

fn read_request(socket: &mut TcpStream) -> HttpRequest {
    socket.set_read_timeout(Some(Duration::from_secs(5))).expect("timeout");
    let mut raw = Vec::new();
    let mut buffer = [0u8; 4096];
    let head_end = loop {
        let read = socket.read(&mut buffer).expect("read request");
        assert!(read > 0, "the request ended before its headers");
        raw.extend_from_slice(&buffer[..read]);
        if let Some(index) = raw.windows(4).position(|window| window == b"\r\n\r\n") {
            break index + 4;
        }
    };
    let head = String::from_utf8(raw[..head_end].to_vec()).expect("utf8 head");
    let mut lines = head.split("\r\n");
    let start = lines.next().expect("request line");
    let mut parts = start.split_whitespace();
    let method = parts.next().expect("method").to_owned();
    let target = parts.next().expect("target").to_owned();
    let mut headers = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let (name, value) = line.split_once(':').expect("header");
        headers.push((name.trim().to_ascii_lowercase(), value.trim().to_owned()));
    }
    let length: usize = headers.iter().find(|(name, _)| name == "content-length").and_then(|(_, value)| value.parse().ok()).unwrap_or(0);
    let mut body = raw[head_end..].to_vec();
    while body.len() < length {
        let read = socket.read(&mut buffer).expect("read body");
        assert!(read > 0, "the request ended before its body");
        body.extend_from_slice(&buffer[..read]);
    }
    body.truncate(length);
    HttpRequest { method, target, headers, body }
}

/// A local cabinet callback that answers each commit with the next `(status, body)` pair.
fn http_cabinet(answers: Vec<(u16, String)>) -> (String, Arc<Mutex<Vec<HttpRequest>>>, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let addr = listener.local_addr().expect("addr");
    let base = format!("http://{addr}/api/v1/files");
    let seen = Arc::new(Mutex::new(Vec::new()));
    let recorded = Arc::clone(&seen);
    let handle = thread::spawn(move || {
        for (status, body) in answers {
            let (mut socket, _) = listener.accept().expect("accept");
            let request = read_request(&mut socket);
            recorded.lock().expect("lock").push(request);
            let reason = match status {
                200 => "OK",
                401 => "Unauthorized",
                409 => "Conflict",
                413 => "Payload Too Large",
                503 => "Service Unavailable",
                _ => "Answer",
            };
            let head = format!(
                "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            socket.write_all(head.as_bytes()).expect("write head");
            socket.write_all(body.as_bytes()).expect("write body");
        }
    });
    (base, seen, handle)
}

#[test]
fn the_http_callback_receives_the_room_file_and_the_expected_etag() {
    let (base, seen, http) = http_cabinet(vec![(200, r#"{"version":2,"etag":"2"}"#.to_owned()), (200, r#"{"version":3,"etag":"3"}"#.to_owned())]);
    let sink = HttpCabinetSink::new(&base).expect("the callback URL parses");
    let (state, addr, handle) = start_with_sink(temp_dir(), Arc::new(sink));
    let base_doc = document("hello");
    let mut alice = attach(addr, "alice", Role::Owner, &base_doc);
    let block = alice.ids.id_at(0).expect("the paragraph has an id");
    alice.submit(Edit::InsertText { block, at: 5, text: " world".into() }).expect("alice types");

    let first = alice.commit().expect("the cabinet callback takes the room's file");
    assert_eq!(first.version, 2);
    assert_eq!(first.etag, "2");
    alice.submit(Edit::InsertText { block, at: 11, text: " again".into() }).expect("alice types on");
    let second = alice.commit().expect("the second commit carries the new expected etag");
    assert_eq!(second.version, 3);

    http.join().expect("the callback thread");
    let requests = seen.lock().expect("lock");
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].method, "PUT");
    assert_eq!(requests[0].target, "/api/v1/files/cabinet-doc/content");
    assert_eq!(requests[0].header("if-match"), None, "the first commit has no etag yet");
    assert_eq!(requests[1].header("if-match"), Some("2"), "the next commit is checked against the etag the cabinet returned");
    assert_eq!(
        requests[0].header("content-type"),
        Some("application/vnd.openxmlformats-officedocument.wordprocessingml.document"),
        "the cabinet receives the .docx content type"
    );
    let stored = wordcraft_docx::read(&requests[0].body).expect("the callback body is a .docx");
    assert_eq!(stored.plain_text(StoryRef::Body), "hello world");
    let stored = wordcraft_docx::read(&requests[1].body).expect("the callback body is a .docx");
    assert_eq!(stored.plain_text(StoryRef::Body), "hello world again");
    stop(&state, addr, handle);
}

#[test]
fn the_http_callback_maps_the_cabinets_refusals() {
    let (base, _seen, http) =
        http_cabinet(vec![(409, "the cabinet holds version 4".to_owned()), (401, "expired".to_owned()), (503, "down".to_owned())]);
    let sink = HttpCabinetSink::new(&base).expect("the callback URL parses");
    let (state, addr, handle) = start_with_sink(temp_dir(), Arc::new(sink));
    let base_doc = document("hello");
    let mut alice = attach(addr, "alice", Role::Owner, &base_doc);

    let conflict = alice.commit().expect_err("409 is a conflict");
    assert_eq!(conflict.code, CommitRefusalCode::Conflict);
    assert!(conflict.detail.contains("version 4"), "the cabinet's reason reaches the window: {}", conflict.detail);
    assert!(conflict.copy.is_some(), "the window keeps its own file on a conflict");

    let unauthorized = alice.commit().expect_err("401 is unauthorized");
    assert_eq!(unauthorized.code, CommitRefusalCode::Unauthorized);

    let unavailable = alice.commit().expect_err("503 is unavailable, not a refusal");
    assert_eq!(unavailable.code, CommitRefusalCode::Unavailable);

    http.join().expect("the callback thread");
    stop(&state, addr, handle);
}
