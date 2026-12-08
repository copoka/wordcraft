# ADR WC-0011: the production commit is the server callback; the panel's `wordcraft:commit` is retired

- Date: 2026-12-08
- Status: **accepted** (envoy, ADR-0021 §7) and implemented with this ADR —
  `crates/ui-egui/src/collab.rs` (`request_commit`), `crates/ui-egui/src/lib.rs`
  (no `host_commit`), `apps/wordcraft-web/src/web.rs` and
  `apps/wordcraft-web/src/host.rs` (no `<app>:commit` post). Host: no wire
  change, no server change, no document-model change.
- Scope: WordCraft implementation, client side. `docs/collab/production.md`
  §"Callback contract (mail-frontend M87)" and `docs/collab/host-bridge.md` §3
  describe the contract after this change.
- Finding: `STATUS.md` §5.72 — with a live session the app never posts
  `wordcraft:commit`, and the host-owned path was unreachable from the web panel.
- Acceptance criterion affected: `TASK.md` §6 (commit stores the `.docx` in the
  cabinet) and §2 (changes converge without loss).

## Context

Two commit routes grew on the branch:

1. **The room's commit.** The participant panel's Commit asks the room
   (`Collab::commit`); the server builds the `.docx` and publishes it to the
   cabinet itself when `COLLAB_CABINET_URL` is set (M87, `production.md`). The
   answer reaches every peer as `committed {version, sha256, cabinet}` and the
   panel shows the cabinet's version and etag. This is the path the two-client
   host run exercised (`committed v14 · d5995ff4cc9b`).
2. **The host-owned commit.** `WordApp::host_commit` let the app post
   `wordcraft:commit {sessionId}` (no `bytes`) so the cabinet could store the
   file itself, and `wordcraft:committed` carried its version and etag back.

The panel draws Commit only inside the collaboration window, and that window
exists only while `app.collab` is `Some`. `request_commit` returned after
`collab.commit()` before reaching the host callback, so route 2 was unreachable
from the panel: a `HostSession` exists only when the host sent `wordcraft:session`,
and every path that stores one also dials a room (only a failed dial clears both).
A session id without a room cannot occur, so there is nothing for the host
callback to commit against.

Keeping the dead route costs more than lines: it documents a second production
contract that no run can produce, and it invites a future call site to post
`wordcraft:commit` while a room is live, splitting one document's commit between
two owners (the room's built file and the cabinet's own assembly).

## Decision

1. **The production commit in a live session is the server callback (M87).**
   The app's Commit always goes through the room; the room's server publishes
   the file to the cabinet when configured. The panel and the host bridge post
   no `<app>:commit`.
2. **`wordcraft:commit` is retired from the app.** `WordApp::host_commit` and
   `HostBridge::post_commit` are removed. A host no longer receives a commit
   request from WordCraft.
3. **The receive side stays.** `wordcraft:committed` / `HostEvent::Committed`
   are still recorded (`HostState::committed`, the status line), so a host that
   reports a commit it performed itself is not a protocol error. It is no longer
   the answer to a request this app makes.
4. **Without a live session there is no Commit.** The panel's Commit exists only
   in the collaboration window; `request_commit` with no `Collab` does nothing
   and touches no host state (regression test in `crates/ui-egui/src/collab.rs`).

If a host without a room ever needs to store the file, that is a separate
design with its own message and its own owner — not a fallback inside the live
session's commit.

## Consequences

- One production commit route, the one the two-client run proves and
  `production.md` documents; the cabinet still owns the file and the room still
  keeps `expectedVersion` for the external-change check.
- `host-bridge.md` no longer promises `<app>:commit`; the six-message contract
  keeps five in use (`session`, `session-state`, `presence`, `committed`, plus
  `open`).
- A failed or absent room cannot fall back to the cabinet's own assembly from
  the panel: the panel has no Commit then, which is what the user sees.

## Alternatives considered

- **Keep the path behind `collab.is_none()`.** It reads as reachable and would
  compile on every target, while no message can produce that state; a reviewer
  cannot tell without tracing `HostSession`'s only writers.
- **Drop the receive side too.** It would remove `HostEvent::Committed` from
  `collab-web`, but a host that reports its own commit loses a harmless,
  already-tested acknowledgement; the cost of keeping it is one field and one
  status line.

## Verification

- `crates/ui-egui/src/collab.rs::a_commit_without_a_live_session_asks_the_host_for_nothing`.
- `apps/wordcraft-web/src/host_session.rs::a_committed_message_is_recorded_without_connecting`
  (the receive side still records and opens nothing).
- The two-client host run (`STATUS.md` §5.72): the owner's Commit reaches
  `committed` with the cabinet's version and etag through the room only.
