# TASK §1–8 acceptance audit — 2026-12-13

Every work section of `TASK.md` (§1–8) is traced to code and tests on the truth branch
`collab/integration`, head `53f906e09`. Line numbers are the ones at that head. The numbers
below come from a fresh run at that head on the build host `agents` (`umask 022`,
`CARGO_INCREMENTAL=0`, `-j 4`, `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR` set):

- `cargo fmt --all --check` — clean.
- `cargo test -p wordcraft-collab-adapter` — 108 unit passed, 32 conformance passed, 0 failed
  (the two env-gated harnesses skip without their variables).
- `CRAFT_ACCEPTANCE=1 … --test acceptance` — 1 passed: `peers=4 owner=1 editor=2 viewer=1`,
  `viewer_refusals=2`, `caret_peers=4`, `history_ops=40 undo_steps=25`,
  `reconnect_replayed=2`, `comments=2 revisions=1`, `room_ops=75`, `commit_version=3`,
  `commit_bytes=11191`; LibreOffice read the commit in `soffice_txt_ms=1933` and
  `soffice_pdf_ms=1409` (`pdf_pages=1`).
- `CRAFT_BIG_DOC=1 … --test big_doc` — 1 passed: `paragraphs=3200`, `pages=219`,
  `snapshot_bytes=852559` (7 chunks), `sync_calls=26`, `history_ops=120 undo_steps=80`,
  `reconnect_ms=0.014`, `max_edit_bytes=678` under `frame_limit=1048576`,
  `peak_rss_mib=134.7`.
- `cargo test -p wordcraft-ui-egui collab::` — 16 window cases passed.
- Log: `../.craft/artifacts/20261213/wordcraft-acceptance-53f906e09.log`.

This file is docs-only and changes no code.

| # | TASK.md section | Evidence (test → file:line) | Verdict |
|---|---|---|---|
| 1 | Model of a shared session: one lease per document, roles, participants, cursors, join/leave, status | Lease and its takeover: `a_session_that_lost_the_lease_cannot_write_or_commit` (conformance.rs:898), `only_the_owner_commits_and_the_backend_refuses_a_viewer_too` (:875); four peers, roles, carets, colour, latest-wins: `presence` (acceptance.rs:152); panel rows and roles: `the_panel_names_the_peers_and_the_owner_commits_from_the_keyboard` (ui-egui/src/collab.rs:852); join/leave: `two_clients_converge_and_a_late_joiner_catches_up` (conformance.rs:83); reconnect and sync status: `a_reconnect_replays_the_journal_it_missed` (:121), `Status` (ui-egui/src/collab.rs:41–53) | met at the seam; invite tokens and the room map are the server's (§7) |
| 2 | Document sync: operation unit, stable ids, order/version/idempotency, reconnect catch-up, structural edits, layout, deltas plus snapshots | `Edit` and `Effect::inverse` (edit.rs:1–40, :412); stable ids: `every_replica_numbers_the_existing_blocks_alike` (ids.rs:548), `a_shifted_block_keeps_its_id_and_moves_its_path` (:633), `a_joiner_from_a_snapshot_keeps_the_ids_of_created_nodes` (conformance.rs:227); order and structural race: `a_structural_edit_against_a_text_edit_has_one_outcome_on_every_replica` (:151); acknowledgment names the submitted edit: `the_acknowledgment_names_the_submitted_edit_not_the_later_version` (session.rs:829); idempotent CRDT merge: `crdt_updates_pass_through_lock_free_and_merge_in_any_order_or_twice` (conformance.rs:932); structural edits: rows/columns/merge (:402, :435, :537, :564), paragraph in a cell (:591), lists (:376), comments and revisions (:653, :696, :717, :742, :794); reconnect and journal switch (:121, :991); 100-page round-trip (:249), 219 pages in the room (big_doc.rs:196); snapshot join (:227, big_doc) | met over the in-process relay; the socket and wire are the shared contract's (§7) |
| 3 | Presence and UX: carets, selections, participants, sync indicator, viewer lock, track changes and comments live | `presence` (acceptance.rs:152), `a_peers_presence_reaches_the_caret_marks` (ui-egui/src/collab.rs:961), `remote_carets_are_placed_named_and_moved_with_the_page` (:902); panel: :852, editor's disabled commit :867, viewer's read-only panel :886; viewer UI lock: `a_viewer_is_refused_by_the_ui_and_an_editor_is_not` (:942); comments and tracked changes in the room: `comments_and_revisions` (acceptance.rs:201), `a_comment_crosses_the_relay_and_its_text_is_editable` (conformance.rs:653), `tracked_changes_cross_the_relay_with_their_revisions` (:717), `accept_and_reject_of_a_revision_cross_the_relay_with_their_inverse` (:742), `a_comment_reply_and_thread_removal_cross_the_relay` (:794) | met |
| 4 | Per-user undo/redo: only this peer's edits, history across reconnect, single-user stack intact | Inverse per edit: `Effect::inverse` (edit.rs:412) and its unit cases (:2372–:3545); `per_user_undo` (acceptance.rs:223) — 40 pieces, 25 undone, bob's own line intact (:247–248); window: `a_rooms_undo_takes_back_only_this_peers_command` (ui-egui/src/collab.rs:1029), `a_reconnected_window_can_still_redo_its_own_edit` (:1062), a typed run is one step (:1087, :1121, :1148, :1174, :1197); single-user stack: `the_feature_is_off_by_default_and_a_single_user_session_is_untouched` (:929) | met |
| 5 | Roles and rights: viewer reads only, editor writes, owner commits, enforced at the backend, access revoked | Viewer refused at the seam and directly at the backend: `viewer_is_refused` (acceptance.rs:188), `a_viewer_is_refused_at_the_seam_and_at_the_backend` (conformance.rs:187); owner-only commit (:875); lease loss stops writes, CRDT publishes and commits (:898); cabinet sessions in one room (:903–908). Server-side role enforcement on the journal line: `a_viewer_cannot_write` (apps/collab-server/src/tests.rs:1286), token role/app checks (:156, :171) | met at the seam; backend check lives on the journal line (§7) |
| 6 | Compatibility and save: single-user default, `.docx` unbroken and unmodelled parts kept, commit makes a new version, external change conflicts | Feature off by default: `the_feature_is_off_by_default_and_a_single_user_session_is_untouched` (ui-egui/src/collab.rs:929); unmodelled package part survives the round-trip: `a_hundred_page_document_round_trips_through_docx_with_its_unmodelled_part` (conformance.rs:249); commit builds the file and the cabinet keeps it: `a_commit_publishes_the_rooms_file_and_answers_with_the_cabinets_version_and_etag` (:820), `a_day_in_the_cabinet_passes_the_task_acceptance_list` (acceptance.rs:321) — version 3, new etag, comments/footnote/numbering parts, LibreOffice reads text and PDF; stale etag refused with the room's bytes as a copy: `a_stale_etag_is_refused_and_offers_the_rooms_bytes_as_a_copy` (conformance.rs:848) | met at the seam; the cabinet callback and version store are host-side by design |
| 7 | Sync server: own crate/binary, WebSocket/TLS/health/metrics/limits, JWT, snapshots and journal, restart, TTL, no content or tokens in logs | On truth the seam is implemented by the in-process `MockRelay` (relay.rs:1–30) over `craft_live::Session` (contract.rs:1–30) and `TextStore` (texts.rs:1–25); pin `craft-live 83724dbd` (ADR-0016 §3, #8139 + stacked #8201). The socket server, JWT, room map, journal, snapshots, restart and limits live on the journal line `feature/realtime-collaboration`: `apps/collab-server` and `crates/collab-*`; tests: valid/foreign token (apps/collab-server/src/tests.rs:156, :171), room cap (:1268), viewer refused (:1286), corrupt snapshot (:1339), restore from disk (:1393), reconnect from the journal (:1179), snapshot request (:1233), slow reader (:545), full outbox (:643) | implemented on the journal line, not carried to truth; truth is transport-agnostic and ready |
| 8 | Tests: unit, 2–3 clients, structural conflicts, reconnect, roles, 100+ pages, commit opens, track changes/comments | Counts above: 108 unit, 32 conformance, 16 window cases, one four-peer acceptance day, one three-peer 219-page room. Coverage: convergence and structure (conformance.rs:83, :151, :402, :435, :537, :564, :591), reconnect (:121, :991), roles (:187, :188), hundred pages (:249; big_doc.rs:196), commit in LibreOffice (acceptance.rs:280), track changes and comments (:653, :696, :717, :742, :794) | met, with the harness numbers in the header |

## Boundaries and open items

- **PR in `storytold/wordcraft` — in progress.** `#10743` (`7c404eb89`, the adapter and the
  contract) and `#7747` (`781d6e47b`, the adapter alone) are open, `MERGEABLE`, `.github` not in
  the diff; `#10081` (`942887369`) is the AGENTS sync. None is merged: ADR-0027 keeps the merge
  off the critical path, and the truth branch is the fork's `collab/integration`.
- **§7 has two homes.** The socket transport, JWT, journal and snapshots are the journal branch's
  `apps/collab-server`; the shared wire and CRDT are `craft-libs#8139`/`#8201` (pin `83724dbd`).
  Carrying the server crate to truth is a separate change from this audit; the adapter's seam is
  the contract, so the app does not depend on which backend implements it.
- **Layout parity across machines** is asserted by the shared layout crate and the pinned fonts
  (`CRAFT_FONTS_DIR`) on one host: 219 pages in `big_doc`, 100+ pages in conformance. There is no
  cross-machine golden page image; that remains the project's named risk.
- **Host-side by design.** The cabinet's version store, the invite/token issuance and the "save a
  copy" button live outside this repository; `Session::commit` and the `409` copy are the seam
  they call. The staging endpoint behind `ClientMsg::CommitRef` and the `COLLAB_CABINET_URL`
  deployment requirement are recorded below.
- **A formatting command or a paste still starts its own undo step** (`docs/collab/adapter-increment.md`,
  increment 13). Grouping a formatting run is only due if Word parity asks.
- **Re-pin** `craft-live` waits for the `#8139`/`#8201` merge commit; it is its own change, not part
  of this audit.

## Cabinet staging endpoint and deployment (2026-12-15)

`ClientMsg::CommitRef` names a staged file by reference (1..=2048 visible ASCII bytes,
`MAX_COMMIT_REFERENCE`). The cabinet endpoint `HttpCabinetSink` calls is
`PUT {base}/{document}/content` with an empty body, `X-Wordcraft-Reference` and
`X-Wordcraft-Reference-Size` headers, and `If-Match` when the window holds an etag; the cabinet
resolves the staged file and answers `{version, etag}`. `409` returns `Conflict` with the window's
copy, `401`/`403` `Unauthorized`, `413` `TooLarge`; `410`/`415`, `5xx` and an unreachable endpoint
map to `Unavailable`. Deployment: `wordcraft-collab-server` installs the callback from
`COLLAB_CABINET_URL` (`crates/collab-server/src/main.rs`); without the variable `RefusingSink`
refuses every commit `unavailable`. The contract lives in `adapter-increment.md`, "Cabinet
deployment: the staging endpoint a reference names"; the operator steps (endpoint, env vars,
verification, response map, diagnosis) are in its "Cabinet deployment runbook (2026-12-17)".

## Next

Keep `#10743`/`#7747`/`#10081` mergeable; re-run this audit whenever the truth head moves or a
TASK section gains new evidence. Re-pin `craft-live` on the craft-libs merge, and carry the §7
server line to truth when the RFC-0020 path asks for it. The cabinet deployment runbook is in
`adapter-increment.md`, "Cabinet deployment runbook (2026-12-17)": point the listener at
`COLLAB_CABINET_URL` and serve the staging endpoint above.
