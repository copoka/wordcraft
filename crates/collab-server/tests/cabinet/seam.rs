//! The adapter's seam over the cabinet link, against the real listener: two peers converging on one
//! document, a stale edit refused before it reaches the room, and a reconnect that replays only the
//! missed tail.

use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use craft_live::Role as LiveRole;
use wordcraft_collab_adapter::seam::{Cursor, RefusalCode, Role};
use wordcraft_collab_adapter::{DocSession, Edit};
use wordcraft_collab_cabinet::CabinetSession;
use wordcraft_collab_client::Endpoint;
use wordcraft_doc::props::CharProps;
use wordcraft_doc::{Block, Document, Paragraph, StoryRef};

use super::{DOC, start, stop, temp_dir, ticket};

fn document(text: &str) -> Document {
    let mut doc = Document::new();
    doc.body.clear();
    doc.body.push(Arc::new(Block::Para(Paragraph::with_text(text, CharProps::default()))));
    doc
}

fn attach(addr: std::net::SocketAddr, sub: &str, ticket_role: LiveRole, role: Role, doc: &Document) -> DocSession {
    let transport = CabinetSession::new(Endpoint::new(addr, DOC, ticket(ticket_role, sub)), sub);
    DocSession::attach(sub, role, doc.clone(), Box::new(transport)).expect("the cabinet session joins")
}

/// The listener flushes a peer's outbox on its poll, so one sync may run before the broadcast lands.
fn sync_until(session: &mut DocSession, expected: &str) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        session.sync().expect("the tail is taken");
        if session.text() == expected {
            return;
        }
        assert!(Instant::now() < deadline, "the replica still reads {:?}", session.text());
        thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn two_cabinet_peers_converge_through_the_listener() {
    let (state, addr, handle) = start(temp_dir());
    let base = document("hello");
    let mut alice = attach(addr, "alice", LiveRole::Edit, Role::Editor, &base);
    let block = alice.ids.id_at(0).expect("the paragraph has an id");
    assert_eq!(alice.submit(Edit::InsertText { block, at: 5, text: " world".into() }).expect("alice types"), 1);
    assert_eq!(alice.text(), "hello world");
    assert_eq!(state.room(DOC).expect("room lookup").map(|room| room.sequence()), Some(1), "the room journaled alice's edit");

    // A peer that arrives after the edit reads the room's journal as its join snapshot.
    let mut bob = attach(addr, "bob", LiveRole::Edit, Role::Editor, &base);
    assert_eq!(bob.version(), 1);
    assert_eq!(bob.text(), "hello world");
    assert_eq!(bob.ids.id_at(0), Some(block), "an existing node keeps the id every replica numbers it by");
    assert_eq!(bob.submit(Edit::InsertText { block, at: 11, text: "!".into() }).expect("bob types"), 2);

    sync_until(&mut alice, "hello world!");
    assert_eq!(alice.text(), bob.text());
    assert_eq!(alice.version(), 2);

    // Presence crosses the same socket and is latest-wins per peer.
    alice.set_caret(block, 3).expect("alice publishes her caret");
    let deadline = Instant::now() + Duration::from_secs(5);
    let peer = loop {
        bob.sync().expect("bob reads presence too");
        if let Some(peer) = bob.peers().into_iter().find(|peer| peer.id != bob.peer() && peer.presence.caret.is_some()) {
            break peer;
        }
        assert!(Instant::now() < deadline, "bob never saw alice's caret");
        thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(peer.role, Role::Editor);
    assert_eq!(peer.presence.caret, Some(Cursor { block, offset: 3 }));
    assert!(alice.lease().is_none(), "the listener holds no cabinet lease");
    assert_eq!(bob.doc.plain_text(StoryRef::Body), "hello world!");
    stop(&state, addr, handle);
}

#[test]
fn a_stale_edit_is_refused_before_it_reaches_the_room() {
    let (state, addr, handle) = start(temp_dir());
    let base = document("hello");
    let mut alice = attach(addr, "alice", LiveRole::Edit, Role::Editor, &base);
    let mut bob = attach(addr, "bob", LiveRole::Edit, Role::Editor, &base);
    let block = alice.ids.id_at(0).expect("the paragraph has an id");

    alice.submit(Edit::InsertText { block, at: 5, text: " world".into() }).expect("alice types");
    // Bob has not synced: his edit is built on version 0, before the paragraph changed.
    let stale = bob.submit(Edit::InsertText { block, at: 0, text: "X".into() }).expect_err("the paragraph moved under him");
    assert_eq!(stale.code, RefusalCode::Stale);
    assert_eq!(bob.text(), "hello", "nothing was sequenced");

    sync_until(&mut bob, "hello world");
    assert_eq!(bob.submit(Edit::InsertText { block, at: 0, text: "X".into() }).expect("the rebuilt edit lands"), 2);
    sync_until(&mut alice, "Xhello world");
    assert_eq!(alice.text(), bob.text());
    stop(&state, addr, handle);
}

#[test]
fn a_reconnect_replays_only_the_missed_tail() {
    let (state, addr, handle) = start(temp_dir());
    let base = document("hello");
    let mut alice = attach(addr, "alice", LiveRole::Edit, Role::Editor, &base);
    let block = alice.ids.id_at(0).expect("the paragraph has an id");
    alice.submit(Edit::InsertText { block, at: 5, text: " world".into() }).expect("alice types");
    let mut bob = attach(addr, "bob", LiveRole::Edit, Role::Editor, &base);
    assert_eq!(bob.version(), 1, "bob joined after the edit");

    // A refreshed ticket and a new handle rejoin at the version the replica applied.
    let transport = CabinetSession::new(Endpoint::new(addr, DOC, ticket(LiveRole::Edit, "alice")), "alice");
    alice.reconnect(Box::new(transport)).expect("the replica resumes at its sequence");
    bob.submit(Edit::InsertText { block, at: 11, text: "!".into() }).expect("bob types after the reconnect");
    sync_until(&mut alice, "hello world!");
    assert_eq!(alice.version(), 2);
    stop(&state, addr, handle);
}

#[test]
fn a_viewer_reads_through_the_seam_and_does_not_write() {
    let (state, addr, handle) = start(temp_dir());
    let base = document("hello");
    let mut viewer = attach(addr, "vic", LiveRole::View, Role::Viewer, &base);
    assert_eq!(viewer.text(), "hello");
    let block = viewer.ids.id_at(0).expect("the paragraph has an id");
    let refused = viewer.submit(Edit::InsertText { block, at: 0, text: "X".into() }).expect_err("a viewer does not write");
    assert_eq!(refused.code, RefusalCode::ReadOnly);
    stop(&state, addr, handle);
}
