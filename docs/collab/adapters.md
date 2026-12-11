# Adapter plan: this branch against the RFC-0020 contracts

`#5834` is closed (ADR-0021 §3): the contract it predicted landed in `storytold/craft-libs` and
RFC-0020 puts the code in shared libraries with a per-app adapter of its own PR. The branch
`feature/realtime-collaboration` stays in `copoka/wordcraft` as the source of the wordcraft
adapter. This page is the inventory it starts from: what each module becomes when the contracts
land, what the adapter must not lose, and the first increment.

## What the branch holds

| module | lines | what it is under RFC-0020 |
|---|---|---|
| `crates/collab` | 2885 | the session half: wire kinds and limits, journal and dedup, room state, per-user undo. Becomes the adapter's server half behind the session trait. |
| `crates/collab-doc` | 7413 | the document half that is ours alone: commands diffed into normalized primitives and structural operations applied to `wordcraft_doc::Document`, with node-id addressing and the inverse operations per-user undo stores. Stays app-side; `Texts` replaces its text path. |
| `crates/collab-engine` | 3011 | session commands and remote replay over the engine. App-side policy, stays here. |
| `crates/collab-client` | 1346 | client state machine: pending queue, resend, recovery, `Synced` application. Becomes the client half behind the session trait. |
| `crates/collab-ws` | 537 | the socket transport. Kept, behind the client's transport seam. |
| `crates/collab-web` | 1580 | the browser session and socket. Follows `craft-web-host`'s session messages (`craft-libs#716`) instead of its own. |
| `crates/collab-app` | 2671 | the desktop session: join/leave, panel state, the file lease, commit. App glue; the panel and carets move to the shared presence control. |
| `apps/collab-server` | 5816 | the relay binary: WebSocket, JWT sessions, journal, snapshots and compaction, the cabinet commit callback, a 1 MiB frame and a 64 MiB document limit. Stays a backend; nothing in the app may name it. |
| `apps/wordcraft-web/src/{host,host_session}.rs` | 263 | the hosting page's bridge, on `craft-web-host` pinned to `7666e2b1` (ADR-0016 §3). |
| `crates/ui-egui/src/collab.rs`, `crates/engine/src/cmd/collab.rs` | 586 | session commands, viewer read-only in command entry, presence rendering. App-side policy. |
| `docs/collab` (without this page and the log) | 1976 | the protocol, its measurements and the run books; the conformance cases below are taken from it. |

## The contract surfaces it must meet

1. **Session.** Ordered submission with opaque scope locks for commands that do not commute, and
   lock-free `crdt.*` passthrough. The branch's relay already holds the constraint list (join
   sequence from the persistent counter, relay-granted replicas, opaque frames, document-id
   rooms); the adapter exposes it through the trait rather than keeping its own wire types.
2. **Presence.** Ephemeral latest-wins per peer and kind, allowed without edit permission, never in
   the document. Today it rides the room protocol; it moves to the trait, and the title-bar cluster
   reads it from there (`craft_web_host::status`, `craft-libs#2108`).
3. **Text.** `Texts` behind the engine, `craft-crdt` (`craft-libs#345`) reached only as the
   differential oracle. `collab-doc`'s text path is replaced; the structural half is not.
4. **The document model.** The app's model is `wordcraft_doc::Document` over `crates/docx`'s parts.
   The adapter edits through the document's own primitives and never re-encodes a part it does not
   model: drawings, VML, custom XML, theme and settings parts must survive a session round-trip
   byte for byte. Layout must not depend on who typed last: pagination is computed from the
   document, not from the session, and a remote edit is applied before the next layout pass rather
   than inside one.
5. **Commit and the cabinet.** The cabinet owns the file. `commit` → `committed {version, etag}`,
   a stale etag is refused, and a `409` offers the room's own bytes as a copy; the server keeps the
   journal with `kept` entries for catch-up and a lease per document. The file after a session must
   open in Word and LibreOffice unchanged outside the edited runs.
6. **Roles.** Viewer is refused in command entry (UI) and by the backend; the adapter must not be
   the only gate.

## State of the contracts (2026-11-23)

- `craft-libs#160` (cloud contracts) **merged** 2026-11-17, `fd7232d7`: `craft_ui::cloud::Event::Saved`
  answers a save job with its entry or the `Fault` that refused it, `Fault::Conflict` is a stale
  etag, `craft_cloud::Entry::writable` is read-only.
- `craft-libs#345` (`craft-crdt`) open; rebased onto `main` `249a41bd` on 2026-11-23, gate green
  (42 tests), patch series in the PR.
- `craft-libs#2108` (host statuses) open, head `2882d72`: the save/commit/presence/read-only
  surface for the title bar, with one authority per document by its origin (the cloud contract for
  a cloud entry, the page for a handed-in document).
- `craft-libs#716` (session messages in the host contract) open. RFC-0020 item 2 — the live-session
  contract beside `craft-cloud` — has no PR yet.
- House rule 10 forbids pinning an unmerged revision; until `#345` and `#2108` merge the app pins
  the fork under ADR-0016 §3, and no contract change is made locally.

## First increment

One PR, app side only, no protocol code, within the 1 500-line limit: an `adapter` module that
speaks the contract session trait, keeps the relay behind the trait, and takes `Texts` from the
shared layer while `collab-doc` keeps the structural operations. It runs the branch's existing
cases against an in-process mock — two clients converging, reconnect, structural-versus-text
conflict, viewer refusal, a 100-page document's round-trip — before the desktop and web wiring
move onto it. Anything that needs a contract change is an issue on `craft-libs`, not a local fork.

Landed as `crates/collab-adapter` on `feat/collab-adapter` from `origin/main` (STATUS §5.62): the
five cases above over the seam, no wire type, no pin. The missing shared contract is
`craft-libs#3235`; the branch waits for the fork push (STATUS §5.62).

## The eighth increment: the lease and the panel in the app (2026-12-08)

The adapter branch stops at the seam; an app calls it. This increment is that call site on
`feature/realtime-collaboration`, where the desktop (`crates/collab-app`) and web (`crates/collab-web`)
sessions live — the adapter crate is cut from `origin/main` and has no app crate, so the
app-side counterpart of `Session::lease()` is implemented in the session types the apps run:

- the room's welcome names the cabinet session (the JWT's `sid`), and both sessions answer
  `Lease { session, held }` — the seam's shape, `held` false after a `Lease` refusal until a
  welcome accepts the session again;
- a `Lease` refusal is its own event, not a resync: the edit stays queued and the panel names the
  holder instead of asking for a snapshot that cannot hand out a lease;
- the participants panel is `PanelView` (status, role, can-write, Commit and its reason,
  names/roles/colours, restore, error, last commit, lease) plus `panel_window`/`panel_ui`; remote
  carets are `caret_marks` (presence to positions), `caret_shapes` (bar, name, selection — pure
  geometry) and `draw_carets` (paint). The panel and the carets have kittest/geometry tests.

Still not here: `DocSession::commit/lease` itself, which lives on the adapter branch and is the
one-line delegation when `craft-libs#3235` lands and the app adapter is merged; `crdt.*` after
`Texts`; the trunk build and the two-client host run. The host bridge (`apps/wordcraft-web/src/
host_session.rs`) is unchanged: `craft-web-host` has no lease field, and adding one is a contract
change in `craft-libs#716`/`#2108`, not a local edit — the panel reads the lease from the session
the bridge opens.

Confirmed 2026-12-11 (`docs/collab/STATUS.md` §5.78): these app-side call sites and the kittest are
the delivered counterpart of `DocSession::commit/lease`; the adapter object's own binding stays the
one-line delegation when the shared contract lands, and its commit/lease already pass four
conformance cases. No second panel is written while the two lines exist.


## The ninth increment: the live two-client host run (2026-12-08)

The web path was exercised end to end on the current `feature/realtime-collaboration` head: `trunk
build` → `dist/web`, `wordcraft-collab-server` with HS256 dev tokens, two `?host=parent&webgl`
iframes under one host page with one `sid` (owner + editor), and a third pane with another `sid`.

- Join and presence reach `synced` in both panes; mutual typing converges; each pane draws the
  other's caret, name and selection; the foreign `sid` is refused by the lease, the panel says
  which session holds the document, and the room keeps both writers.
- The owner's Commit goes through the live room: the server builds the file and answers `committed`
  (`committed v14 · d5995ff4cc9b` in the run). With a live session the app does not post
  `wordcraft:commit`; the host-owned commit path is unreachable from the web panel, so the cabinet's
  production commit remains the server callback (`production.md`). `wordcraft:committed` is the
  recorded result when a host does drive that path.
- Two defects the run found are fixed. A room snapshot used `Session::set_document`, minting a new
  `document_id` that the shell read as a document switch — it closed the session and dropping the
  live socket panicked; `Session::set_document_from_room` keeps the id, and `Drop for Transport`
  detaches its callbacks before closing. Remote carets were placed in the canvas's content space and
  drew above the page; they now take the pages' screen rects.

## The tenth increment: the host-owned commit path is closed (2026-12-08)

The panel never could post `wordcraft:commit`, and the two routes it kept apart are now one
(ADR `WC-0011`).

- **Decision.** The production commit of a live session is the server callback (M87,
  `production.md`); the panel's Commit asks the room and stops there. The host-owned
  `wordcraft:commit` is retired: no code path can reach it, because a `HostSession` exists only
  when the host sent `session`, and every writer of `session` also dials a room.
- **Code.** `request_commit` no longer has a host fallback and `WordApp::host_commit` /
  `HostBridge::post_commit` are gone; the web shell wires no commit callback. The receive side
  stays: `wordcraft:committed` is still recorded (`HostState::committed`, status line), so a host
  that reports a commit it performed itself is not a protocol error.
- **Test.** `a_commit_without_a_live_session_asks_the_host_for_nothing` in
  `crates/ui-egui/src/collab.rs`: with no `Collab` a commit leaves the status untouched, where the
  removed fallback would have announced "Committing…" and posted to the host.
- **Docs.** `host-bridge.md` §3 and `production.md` §Callback contract say the app posts no
  `<app>:commit` and name the server callback as the one production path.

## The eleventh increment: `crdt.*` crosses the seam, lock-free (2026-12-08)

RFC-0020's first contract surface is now whole on the adapter side: the ordered submission was
there with its scope locks, and this increment adds the lock-free half without waiting for `Texts`
and without inventing a payload.

- **The seam.** `Session::submit_crdt(update: Vec<u8>)` and `Session::crdt_updates(since)` carry the
  shared layer's bytes opaquely — no message kind, envelope or encoding of ours. It is the same
  shape the shared contract fills: when `Texts` lands, its type supplies the bytes and the merge,
  and the trait is replaced by delegation in one `impl`. Role and lease gates are the same as
  `submit`: a viewer is refused `ReadOnly`, a writer without the lease `Lease`.
- **Its own journal.** A CRDT update moves `crdt_head`, never the edit `head`, takes no scope lock
  and is never refused `Stale`; the two submission kinds cannot gate each other. `Join` carries
  `crdt_version` and the whole `crdt_replay`; replaying everything is safe because the merge is
  idempotent.
- **Client half.** `DocSession::submit_crdt` delegates and applies nothing (the adapter owns no CRDT
  state); `DocSession::sync_crdt` returns the join replay plus the journal tail and advances
  `crdt_version`. `MockRelay` exposes `crdt_head`/`crdt_journal_len`.
- **Conformance.** A grow-only set stands in for `Texts`: two members are submitted after a
  paragraph's scope lock (accepted, not `Stale`), one is submitted twice, the journal is applied in
  order, backwards and twice on separate replicas, and a late joiner's replay and a viewer's refusal
  are checked. The merged state is the same and the edit journal does not move.

**Where it lives.** Code, tests and the branch-local note are commit `570892983` on
`copoka/wordcraft feat/collab-adapter-crdt`, stacked on the adapter branch so `#7747`'s head
`0f7b42395` is unchanged (0 unresolved of 21). Fast-forwarding `feat/collab-adapter` to this commit
is the one step that puts the increment into the PR. Gates on the local fallback: 52 unit + 22
conformance passed, clippy `-D warnings` rc 0, `fmt --all --check` rc 0, `xtask layers` 19 crates
with no violations; `xtask ci`/`wasm` not run. What is deliberately absent is the merge itself:
applying the journal to the document is `Texts`, not a second CRDT grown to fill the wait.
