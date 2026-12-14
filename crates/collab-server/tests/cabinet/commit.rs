//! The commit and the document lease over the wire: the window that holds the lease sends the
//! room's `.docx`, the listener hands it to the cabinet's callback, and a second cabinet session
//! waits for the lease to free. Every case dials the real listener over a real socket, with the
//! cabinet's file store behind the callback.

use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use craft_live::Role as LiveRole;
use wordcraft_collab_adapter::seam::{CommitRefusalCode, Role};
use wordcraft_collab_adapter::{DocSession, Edit};
use wordcraft_collab_cabinet::CabinetSession;
use wordcraft_collab_client::Endpoint;
use wordcraft_collab_server::MemoryCabinet;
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
