//! The adapter's seam over the cabinet link, against the real listener: two peers converging on one
//! document, a stale edit refused before it reaches the room, a reconnect that takes only the missed
//! edit, and the text line carried beside the document line.

use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use craft_live::{DocumentId, ElementId, ReplicaId, Role as LiveRole, TextId, TextOp, Texts};
use wordcraft_collab_adapter::edit::apply;
use wordcraft_collab_adapter::seam::{Cursor, RefusalCode, Role, Session};
use wordcraft_collab_adapter::{BlockId, DocSession, Edit, TextBridge, TextStore, TextUpdate, decode_text_update, encode_text_update};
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

/// Take the room's text tail until the lock-free store reads `expected`: the listener delivers a
/// peer's structured edit and its text updates in separate frames, so a structured sync may
/// return before the text replay lands on this socket.
fn sync_store_until(session: &mut DocSession, store: &TextStore, text: &TextId, expected: &str) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        for delivery in session.sync_crdt().expect("the text tail is taken") {
            store.ingest(&delivery.update).expect("the entry decodes");
        }
        if store.read(text).as_deref() == Some(expected) {
            return;
        }
        assert!(Instant::now() < deadline, "the text store still reads {:?}", store.read(text));
        thread::sleep(Duration::from_millis(20));
    }
}

/// Take the room's text tail until the authoring bridge reads `expected` for `block`.
fn sync_bridge_until(session: &mut DocSession, bridge: &mut TextBridge, block: BlockId, expected: &str) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        for delivery in session.sync_crdt().expect("the text tail is taken") {
            let update = decode_text_update(&delivery.update).expect("the entry is a text operation");
            bridge.merge(&update);
        }
        if bridge.text(block).as_deref() == Some(expected) {
            return;
        }
        assert!(Instant::now() < deadline, "the text bridge still reads {:?}", bridge.text(block));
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
    // The room holds one document lease: the writer that joined first may commit, the later one
    // waits; a commit is the only act the lease gates.
    assert!(alice.lease().expect("the room holds the document's lease").held, "the first writer holds the lease");
    assert_eq!(bob.lease().expect("the room names the lease to the second writer").session, "cabinet-alice");
    assert_eq!(bob.doc.plain_text(StoryRef::Body), "hello world!");
    stop(&state, addr, handle);
}

#[test]
fn a_stale_edit_is_refused_before_it_reaches_the_room() {
    let (state, addr, handle) = start(temp_dir());
    let base = document("hello");
    let mut alice = attach(addr, "alice", LiveRole::Edit, Role::Editor, &base);
    let block = alice.ids.id_at(0).expect("the paragraph has an id");
    alice.submit(Edit::InsertText { block, at: 5, text: " world".into() }).expect("alice types");

    // Bob joins after the edit, so his transport has it in the join's edit replay; an edit built on
    // version 0 is behind that and is refused before it is sent.
    let mut bob = CabinetSession::new(Endpoint::new(addr, DOC, ticket(LiveRole::Edit, "bob")), "bob");
    let join = bob.join(Role::Editor, None).expect("bob joins after the edit");
    assert_eq!(join.replay.len(), 1, "the join hands bob the edit line");
    let stale = bob.submit(Edit::InsertText { block, at: 0, text: "X".into() }, 0).expect_err("the paragraph moved under him");
    assert_eq!(stale.code, RefusalCode::Stale);
    assert_eq!(state.room(DOC).expect("room lookup").map(|room| room.sequence()), Some(1), "nothing was sequenced");

    // Rebuilt on the version bob joined at, the same edit lands and both replicas read it.
    let rebuilt = bob.submit(Edit::InsertText { block, at: 0, text: "X".into() }, join.version).expect("the rebuilt edit lands");
    assert_eq!(rebuilt.version, 2);
    sync_until(&mut alice, "Xhello world");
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
fn the_room_carries_the_text_line_beside_the_document_line() {
    let (state, addr, handle) = start(temp_dir());
    let base = document("hello");
    let mut alice = attach(addr, "alice", LiveRole::Edit, Role::Editor, &base);
    let block = alice.ids.id_at(0).expect("the paragraph has an id");
    let document = DocumentId::new(DOC);
    let text = TextId::new("body:0");
    let alice_texts = TextStore::new(document.clone());
    alice_texts.create(&document, &text).expect("alice creates the text");

    // A command and a `crdt.*` body share the room's one sequence...
    assert_eq!(alice.submit(Edit::InsertText { block, at: 5, text: " world".into() }).expect("alice types"), 1);
    let opening =
        TextUpdate { text: text.clone(), op: TextOp::Insert { id: ElementId { replica: ReplicaId(1), counter: 0 }, after: None, text: 'a' } };
    assert_eq!(alice.submit_crdt(encode_text_update(&opening)).expect("alice types into the text line"), 1);
    assert_eq!(state.room(DOC).expect("room lookup").map(|room| room.sequence()), Some(2), "the room sequenced both bodies");

    // ...and the seam numbers the two journals separately: neither line has a gap where the other
    // body took its room sequence.
    assert_eq!(alice.version(), 1);
    for delivery in alice.sync_crdt().expect("alice takes her own text entry") {
        alice_texts.ingest(&delivery.update).expect("the entry decodes");
    }
    assert_eq!(alice.crdt_version(), 1);
    assert_eq!(alice_texts.read(&text).as_deref(), Some("a"));

    // A late join receives both lines: the document as the edit replay, the text as the text replay.
    let mut bob = attach(addr, "bob", LiveRole::Edit, Role::Editor, &base);
    assert_eq!(bob.version(), 1, "the edit line counts commands only");
    assert_eq!(bob.crdt_version(), 1);
    assert_eq!(bob.text(), "hello world");
    let bob_texts = TextStore::new(document.clone());
    for delivery in bob.sync_crdt().expect("bob takes the text replay") {
        bob_texts.ingest(&delivery.update).expect("the entry decodes");
    }
    assert_eq!(bob_texts.read(&text).as_deref(), Some("a"));

    // A text update and an edit land in either order; each line keeps its own count.
    let reply = TextUpdate {
        text: text.clone(),
        op: TextOp::Insert {
            id: ElementId { replica: ReplicaId(2), counter: 0 },
            after: Some(ElementId { replica: ReplicaId(1), counter: 0 }),
            text: 'b',
        },
    };
    assert_eq!(bob.submit_crdt(encode_text_update(&reply)).expect("bob appends"), 2);
    for delivery in bob.sync_crdt().expect("bob reads his own entry back") {
        bob_texts.ingest(&delivery.update).expect("the entry decodes");
    }
    assert_eq!(bob_texts.read(&text).as_deref(), Some("ab"));
    assert_eq!(bob.submit(Edit::InsertText { block, at: 11, text: "!".into() }).expect("bob types"), 2);
    assert_eq!(bob.version(), 2);
    assert_eq!(bob.crdt_version(), 2);

    sync_until(&mut alice, "hello world!");
    assert_eq!(alice.version(), 2, "the edit line numbers commands only");
    sync_store_until(&mut alice, &alice_texts, &text, "ab");
    assert_eq!(alice_texts.read(&text).as_deref(), Some("ab"));
    assert_eq!(alice.crdt_version(), 2);
    stop(&state, addr, handle);
}

#[test]
fn a_windows_text_operations_cross_the_cabinet_text_line() {
    let (state, addr, handle) = start(temp_dir());
    let base = document("hello");
    let mut alice = attach(addr, "alice", LiveRole::Edit, Role::Editor, &base);
    let mut bob = attach(addr, "bob", LiveRole::Edit, Role::Editor, &base);
    let block = alice.ids.id_at(0).expect("the paragraph");
    let document = DocumentId::new(DOC);
    let mut alice_texts = TextBridge::seed(document.clone(), alice.ids.replica(), &base);
    let mut bob_texts = TextBridge::seed(document, bob.ids.replica(), &base);
    assert_eq!(alice_texts.text(block).as_deref(), Some("hello"), "the base text is seeded on the text line");
    assert_eq!(bob_texts.text(block), alice_texts.text(block), "two replicas seed the same base");

    // The window types: the document edit lands on the structured line, and the authoring bridge
    // publishes the characters on the room's lock-free text line.
    let edit = Edit::InsertText { block, at: 5, text: " world".into() };
    alice.submit(edit.clone()).expect("alice's edit lands");
    for update in alice_texts.observe(&edit, Some("hello"), true) {
        alice.submit_crdt(encode_text_update(&update)).expect("the character reaches the text line");
    }
    assert_eq!(alice.text(), "hello world");
    assert_eq!(alice_texts.text(block).as_deref(), Some("hello world"));

    // Bob takes both lines: the document and the text replica read the same characters.
    sync_until(&mut bob, "hello world");
    sync_bridge_until(&mut bob, &mut bob_texts, block, "hello world");
    assert_eq!(bob_texts.text(block).as_deref(), Some("hello world"));
    assert_eq!(alice_texts.text(block), bob_texts.text(block), "the two text replicas converged");

    // Bob types back through the same bridge; the author of the first run takes his characters.
    let reply = Edit::InsertText { block, at: 11, text: "!".into() };
    bob.submit(reply.clone()).expect("bob types");
    for update in bob_texts.observe(&reply, Some("hello world"), true) {
        bob.submit_crdt(encode_text_update(&update)).expect("the character reaches the text line");
    }
    sync_until(&mut alice, "hello world!");
    sync_bridge_until(&mut alice, &mut alice_texts, block, "hello world!");
    assert_eq!(alice.text(), bob.text(), "the document converged");
    assert_eq!(alice_texts.text(block).as_deref(), Some("hello world!"));
    assert_eq!(alice_texts.text(block), bob_texts.text(block), "the text replicas converged");
    stop(&state, addr, handle);
}

/// Type `edit` on the local document and author its characters on the text line only: the
/// structured line carries no edit for it.
fn author_text(session: &mut DocSession, bridge: &mut TextBridge, edit: &Edit) {
    let before = session.doc.clone();
    let ids_before = session.ids.clone();
    let mut after = before.clone();
    let mut ids_after = ids_before.clone();
    apply(&mut after, &mut ids_after, edit).expect("the change applies locally");
    session.doc = after;
    session.ids = ids_after;
    let updates = bridge.reconcile(&before, &ids_before, &session.doc, &session.ids);
    assert!(!updates.is_empty(), "a typed change authors characters on the text line");
    for update in updates {
        session.submit_crdt(encode_text_update(&update)).expect("the characters reach the text line");
    }
}

/// Take the room's tail: every new command and every new text operation, the text opening and
/// being projected into the document.
fn take_room_until(session: &mut DocSession, bridge: &mut TextBridge, block: BlockId, expected: &str) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        session.sync().expect("the edit tail is taken");
        for delivery in session.sync_crdt().expect("the text tail is taken") {
            let update = decode_text_update(&delivery.update).expect("the entry is a text operation");
            bridge.merge(&update);
        }
        bridge.project(&mut session.doc, &mut session.ids).expect("the text line reaches the document");
        if bridge.text(block).as_deref() == Some(expected) {
            return;
        }
        assert!(Instant::now() < deadline, "the text bridge still reads {:?}", bridge.text(block));
        thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn two_cabinets_typing_concurrently_converge_on_the_text_line() {
    let (state, addr, handle) = start(temp_dir());
    let base = document("hello");
    let mut alice = attach(addr, "alice", LiveRole::Edit, Role::Editor, &base);
    let mut bob = attach(addr, "bob", LiveRole::Edit, Role::Editor, &base);
    let block = alice.ids.id_at(0).expect("the paragraph");
    let document = DocumentId::new(DOC);
    let mut alice_texts = TextBridge::seed(document.clone(), alice.ids.replica(), &base);
    let mut bob_texts = TextBridge::seed(document, bob.ids.replica(), &base);

    // Both type into the same paragraph without seeing each other's keystroke. Neither authors a
    // structured edit: the characters travel only on the text line.
    author_text(&mut alice, &mut alice_texts, &Edit::InsertText { block, at: 0, text: "A".into() });
    author_text(&mut bob, &mut bob_texts, &Edit::InsertText { block, at: 5, text: "B".into() });
    assert_eq!(alice.version(), 0, "a typed character is not a structured edit");
    assert_eq!(bob.version(), 0, "and it takes no scope");
    assert_eq!(state.room(DOC).expect("room lookup").map(|room| room.sequence()), Some(2), "the room journaled two text entries");

    take_room_until(&mut alice, &mut alice_texts, block, "AhelloB");
    take_room_until(&mut bob, &mut bob_texts, block, "AhelloB");
    assert_eq!(alice.text(), "AhelloB", "both concurrent characters survived the merge");
    assert_eq!(alice.text(), bob.text(), "the two documents converged");
    assert_eq!(alice_texts.text(block).as_deref(), Some("AhelloB"), "the text replicas read the merged paragraph");
    assert_eq!(alice_texts.text(block), bob_texts.text(block));
    stop(&state, addr, handle);
}

#[test]
fn presence_is_latest_wins_and_a_departure_drops_the_peer() {
    let (state, addr, handle) = start(temp_dir());
    let base = document("hello");
    let mut alice = attach(addr, "alice", LiveRole::Edit, Role::Editor, &base);
    let mut bob = attach(addr, "bob", LiveRole::Edit, Role::Editor, &base);
    let block = alice.ids.id_at(0).expect("the paragraph has an id");

    alice.set_caret(block, 1).expect("alice moves her caret");
    alice.set_caret(block, 4).expect("alice moves it again");
    let deadline = Instant::now() + Duration::from_secs(5);
    let peer = loop {
        bob.sync().expect("bob reads presence with the tail");
        if let Some(peer) = bob.peers().into_iter().find(|peer| peer.presence.caret == Some(Cursor { block, offset: 4 })) {
            break peer;
        }
        assert!(Instant::now() < deadline, "bob never saw alice's latest caret");
        thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(peer.role, Role::Editor);

    // A peer that leaves is gone from the panel the other window draws.
    drop(alice);
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        bob.sync().expect("bob reads the departure");
        if bob.peers().len() == 1 {
            break;
        }
        assert!(Instant::now() < deadline, "the panel still lists a peer that left");
        thread::sleep(Duration::from_millis(20));
    }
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
