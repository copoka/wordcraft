//! TLS in front of the room: the window's session over a verified socket.
//!
//! The listener here presents the test pair under `tests/cabinet/tls/` (our own certificate, a
//! century long, `127.0.0.1` and `localhost` in its SANs) and the cabinet trusts the test CA. What
//! these cases pin is that the same `DocSession` a window attaches — the panel, the remote carets and
//! the edit path — works over TLS, that a refreshed ticket dials again, and that a plain dial does
//! not reach a TLS room at all.

use std::thread;
use std::time::{Duration, Instant};

use craft_live::Role as LiveRole;
use wordcraft_collab_adapter::DocSession;
use wordcraft_collab_adapter::seam::{Cursor, Role, Session as _};
use wordcraft_collab_cabinet::CabinetSession;
use wordcraft_collab_client::{ClientError, Endpoint, Ticket, Tls, now_secs};
use wordcraft_doc::props::CharProps;
use wordcraft_doc::{Block, Document, Paragraph};

use super::{DOC, start_tls, stop, temp_dir, ticket};

/// The test CA: the only trust anchor these cases dial under.
fn trust() -> Tls {
    Tls::trusting_pem(include_str!("tls/ca.pem")).expect("the test CA parses")
}

fn document(text: &str) -> Document {
    let mut doc = Document::new();
    doc.body.clear();
    doc.body.push(std::sync::Arc::new(Block::Para(Paragraph::with_text(text, CharProps::default()))));
    doc
}

/// The window's session over the listener: `DocSession` is what `Collab` wraps, and its transport is
/// the cabinet's link under the tested roots.
fn attach(addr: std::net::SocketAddr, sub: &str, ticket_role: LiveRole, role: Role, doc: &Document) -> DocSession {
    let endpoint = Endpoint::new(addr, DOC, ticket(ticket_role, sub)).with_tls(trust());
    DocSession::attach(sub, role, doc.clone(), Box::new(CabinetSession::new(endpoint, sub))).expect("the cabinet session joins over TLS")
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
fn two_windows_converge_with_carets_over_tls() {
    let (state, addr, handle) = start_tls(temp_dir());
    let base = document("hello");
    let mut alice = attach(addr, "alice", LiveRole::Edit, Role::Editor, &base);
    let block = alice.ids.id_at(0).expect("the paragraph has an id");
    assert_eq!(alice.submit(wordcraft_collab_adapter::Edit::InsertText { block, at: 5, text: " world".into() }).expect("alice types"), 1);
    assert_eq!(state.room(DOC).expect("room lookup").map(|room| room.sequence()), Some(1), "the edit crossed TLS into the journal");

    let mut bob = attach(addr, "bob", LiveRole::Edit, Role::Editor, &base);
    assert_eq!(bob.text(), "hello world", "the join snapshot crossed TLS");
    assert_eq!(bob.ids.id_at(0), Some(block), "both windows number the paragraph alike");

    // The panel the window draws: alice is listed for bob, and her caret arrives over the same
    // socket that carried the edit.
    let deadline = Instant::now() + Duration::from_secs(5);
    let peer = loop {
        bob.sync().expect("bob reads presence");
        if let Some(peer) = bob.peers().into_iter().find(|peer| peer.presence.caret == Some(Cursor { block, offset: 3 })) {
            break peer;
        }
        // alice speaks once her caret has moved; publish after the sync so a panel drawn from the
        // same pass already lists her.
        alice.set_caret(block, 3).expect("alice publishes her caret");
        assert!(Instant::now() < deadline, "bob never saw alice's caret over TLS");
        thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(peer.role, Role::Editor);
    assert_eq!(bob.peers().len(), 2, "the panel lists both windows");

    // And an edit still flows the other way after presence crossed.
    bob.submit(wordcraft_collab_adapter::Edit::InsertText { block, at: 11, text: "!".into() }).expect("bob types");
    sync_until(&mut alice, "hello world!");
    stop(&state, addr, handle);
}

#[test]
fn a_refreshed_ticket_dials_the_tls_room_again() {
    let (state, addr, handle) = start_tls(temp_dir());
    let base = document("hello");
    let mut alice = attach(addr, "alice", LiveRole::Edit, Role::Editor, &base);
    let block = alice.ids.id_at(0).expect("the paragraph has an id");
    alice.submit(wordcraft_collab_adapter::Edit::InsertText { block, at: 5, text: " world".into() }).expect("alice types");
    let mut bob = attach(addr, "bob", LiveRole::Edit, Role::Editor, &base);
    assert_eq!(bob.version(), 1, "bob joined after the edit");

    // The ticket the window holds has expired; the cabinet hands over the next one before the dial.
    let mut endpoint = Endpoint::new(addr, DOC, Ticket::new("expired-token", now_secs().saturating_sub(60))).with_tls(trust());
    let mut refused = CabinetSession::new(endpoint.clone(), "alice");
    assert_eq!(
        refused.join(Role::Editor, None).expect_err("an expired ticket does not dial").code,
        wordcraft_collab_adapter::seam::RefusalCode::BadRequest
    );
    endpoint.refresh(ticket(LiveRole::Edit, "alice"));
    alice.reconnect(Box::new(CabinetSession::new(endpoint, "alice"))).expect("the refreshed ticket dials the TLS room again");

    bob.submit(wordcraft_collab_adapter::Edit::InsertText { block, at: 11, text: "!".into() }).expect("bob types");
    sync_until(&mut alice, "hello world!");
    assert_eq!(alice.version(), 2);
    stop(&state, addr, handle);
}

#[test]
fn a_plain_dial_does_not_reach_a_tls_room() {
    let (state, addr, handle) = start_tls(temp_dir());
    // No `with_tls`: the listener's first record is not a TLS hello, so it closes without an
    // upgrade, and the cabinet hears a closed socket rather than a room.
    let error = Endpoint::new(addr, DOC, ticket(LiveRole::Edit, "alice")).join("alice").expect_err("a TLS room does not speak plain");
    assert!(matches!(error, ClientError::Closed | ClientError::Link(_) | ClientError::Handshake(_)), "the plain dial answered {error}");
    assert_eq!(state.counters().upgrades.load(std::sync::atomic::Ordering::Relaxed), 0, "no socket reached the upgrade");
    assert_eq!(state.status().rooms, 0, "the refused dial opened no room");

    // The same ticket over the tested roots does join, so the refusal above was TLS's, not the
    // ticket's or the room's.
    let client = Endpoint::new(addr, DOC, ticket(LiveRole::Edit, "alice")).with_tls(trust()).join("alice").expect("the verified dial joins");
    assert_eq!(client.sequence(), 0);
    stop(&state, addr, handle);
}
