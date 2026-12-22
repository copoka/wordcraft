# TASK §1–8 acceptance audit — 2026-12-22

Every work section of `TASK.md` (§1–8) is traced to code and tests on the truth branch
`collab/integration`, head `e2a66073de` (increment 28: docs head §5.160 over main-merge
`31455fe264`, `origin/main` `485b2c255c`; the source tree is the one gated at `31455fe264`,
earlier audit 2026-12-21 at `3c1db7e26`). Line numbers are the ones at that head. The numbers
below come from a fresh run at that head on the build host `agents` (`umask 022`,
`CARGO_INCREMENTAL=0`, `-j 4`, `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR` set):

- `cargo fmt --all --check` — clean.
- `cargo test -p wordcraft-collab-adapter` — 121 unit passed, 32 conformance passed, 0 failed;
  the env-gated acceptance and big-document harnesses pass without their variables.
- `CRAFT_ACCEPTANCE=1 … --test acceptance` — 1 passed: `peers=4 owner=1 editor=2 viewer=1`,
  `viewer_refusals=2`, `caret_peers=4`, `history_ops=40 undo_steps=25`,
  `reconnect_replayed=2`, `comments=2 revisions=1`, `room_ops=75`, `commit_version=3`,
  `commit_bytes=11220`; LibreOffice read the commit in `soffice_txt_ms=1325` and
  `soffice_pdf_ms=1226` (`pdf_pages=1`).
- `CRAFT_BIG_DOC=1 … --test big_doc` — 1 passed: `paragraphs=3200`, `pages=219`,
  `snapshot_bytes=852559` (7 chunks), `sync_calls=26`, `history_ops=120 undo_steps=80`,
  `reconnect_ms=0.010`, `max_edit_bytes=678` under `frame_limit=1048576`,
  `peak_rss_mib=134.9`.
- `cargo test -p wordcraft-collab-server -p wordcraft-collab-client -p wordcraft-collab-wire
  -p wordcraft-collab-cabinet` — 32 server (1 unit TLS, 7 `tests/it`, 24 `tests/cabinet`),
  3 client journal, 2 wire PEM, 0 cabinet unit; all passed.
- `cargo test -p wordcraft-ui-egui collab::` — 17 window cases passed.
- Full gate `cargo xtask ci` 9/9 on host `agents` (fmt, clippy, test, i18n-report, language,
  doctest, assets, layers, wasm), log `.craft/artifacts/20261222/wordcraft-gate-inc28-acceptance.log`.

This file is docs-only and changes no code.

| # | TASK.md section | Evidence (test → file:line) | Verdict |
|---|---|---|---|
| 1 | Model of a shared session: one lease per document, roles, participants, cursors, join/leave, status | Lease and its takeover: `a_session_that_lost_the_lease_cannot_write_or_commit` (conformance.rs:898), `only_the_owner_commits_and_the_backend_refuses_a_viewer_too` (:875), `a_commit_crosses_the_wire_and_the_second_window_waits_for_the_lease` (cabinet/commit.rs:51); four peers, roles, carets, colour: `presence` (acceptance.rs:152); panel rows and roles: `the_panel_names_the_peers_and_the_owner_commits_from_the_keyboard` (ui-egui/src/collab.rs:978); join/leave and late join: `two_clients_converge_and_a_late_joiner_catches_up` (conformance.rs:83), `a_late_join_reads_the_room_snapshot` (cabinet/main.rs:120), `presence_is_latest_wins_and_a_departure_drops_the_peer` (cabinet/seam.rs:335); reconnect and sync status: `a_reconnect_replays_the_journal_it_missed` (:121), `a_break_replays_only_the_missed_tail` (cabinet/main.rs:149), `Status` (ui-egui/src/collab.rs:39–53) | met on truth: seam, socket listener and cabinet link |
| 2 | Document sync: operation unit, stable ids, order/version/idempotency, reconnect catch-up, structural edits, layout, deltas plus snapshots | `Edit` and `Effect.inverse` (edit.rs:111, :411–:419); stable ids: `every_replica_numbers_the_existing_blocks_alike` (ids.rs:548), `a_shifted_block_keeps_its_id_and_moves_its_path` (:633), `a_joiner_from_a_snapshot_keeps_the_ids_of_created_nodes` (conformance.rs:227); order and structural race: `a_structural_edit_against_a_text_edit_has_one_outcome_on_every_replica` (:151); acknowledgment names the submitted edit: `the_acknowledgment_names_the_submitted_edit_not_the_later_version` (session.rs:853); idempotent CRDT merge: `crdt_updates_pass_through_lock_free_and_merge_in_any_order_or_twice` (conformance.rs:932); structural edits: rows/columns/merge (:403, :435, :537, :564), paragraph in a cell (:591), lists (:376), comments and revisions (:653, :696, :717, :742, :794); reconnect and journal switch (:121, :991), over the listener `a_reconnect_replays_only_the_missed_tail` (cabinet/seam.rs:145), `two_cabinet_peers_converge_through_the_listener` (:79); text line: `TextBridge::reconcile`/`project` (text_bridge.rs:274, :302), `two_cabinets_typing_concurrently_converge_on_the_text_line` (cabinet/seam.rs:307), `the_room_carries_the_text_line_beside_the_document_line` (:164); 100-page round-trip (:249), 219 pages in the room (big_doc.rs:196); snapshot join (:227, big_doc) | met on truth over the socket listener |
| 3 | Presence and UX: carets, selections, participants, sync indicator, viewer lock, track changes and comments live | `presence` (acceptance.rs:152), `a_peers_presence_reaches_the_caret_marks` (ui-egui/src/collab.rs:1087), `remote_carets_are_placed_named_and_moved_with_the_page` (:1028), `two_windows_converge_with_carets_over_tls` (cabinet/tls.rs:55), `presence_is_latest_wins_and_a_departure_drops_the_peer` (cabinet/seam.rs:335); panel: :978, editor's disabled commit :993, viewer's read-only panel :1012; viewer UI lock: `a_viewer_is_refused_by_the_ui_and_an_editor_is_not` (:1068); comments and tracked changes in the room: `comments_and_revisions` (acceptance.rs:201), `a_comment_crosses_the_relay_and_its_text_is_editable` (conformance.rs:653), `tracked_changes_cross_the_relay_with_their_revisions` (:717), `accept_and_reject_of_a_revision_cross_the_relay_with_their_inverse` (:742), `a_comment_reply_and_thread_removal_cross_the_relay` (:794) | met |
| 4 | Per-user undo/redo: only this peer's edits, history across reconnect, single-user stack intact | Inverse per edit: `Effect.inverse` (edit.rs:411–:419) and its unit cases (:2372 onward); `per_user_undo` (acceptance.rs:223) — 40 pieces, 25 undone, bob's own line intact; window: `a_rooms_undo_takes_back_only_this_peers_command` (ui-egui/src/collab.rs:1155), `a_reconnected_window_can_still_redo_its_own_edit` (:1188), a typed run is one step (:1213, :1247, :1274, :1300, :1323, :1345); single-user stack: `the_feature_is_off_by_default_and_a_single_user_session_is_untouched` (:1055) | met |
| 5 | Roles and rights: viewer reads only, editor writes, owner commits, enforced at the backend, access revoked | Viewer refused at the seam and directly at the backend: `viewer_is_refused` (acceptance.rs:188), `a_viewer_is_refused_at_the_seam_and_at_the_backend` (conformance.rs:187), `a_viewer_reads_through_the_seam_and_does_not_write` (cabinet/seam.rs:370); owner-only commit (:875); lease loss stops writes, CRDT publishes and commits (:898); server-side role enforcement on the journal line: `two_peers_see_one_ordered_entry_and_a_viewer_is_refused` (tests/it/main.rs:192), `a_viewer_reads_and_its_submission_is_refused` (cabinet/main.rs:194), `a_scope_lock_refuses_the_second_writer_until_it_is_released` (tests/it/main.rs:224); revoked/expired access: `an_expired_ticket_and_a_malformed_one_are_refused` (tests/it/main.rs:251), `an_expired_ticket_is_refused_here_and_an_unknown_point_asks_for_the_document` (cabinet/main.rs:177); ticket role/app checks: `crates/collab-wire/src/auth.rs:76–124` | met on truth at the seam and in the listener |
| 6 | Compatibility and save: single-user default, `.docx` unbroken and unmodelled parts kept, commit makes a new version, external change conflicts | Feature off by default: `the_feature_is_off_by_default_and_a_single_user_session_is_untouched` (ui-egui/src/collab.rs:1055); unmodelled package part survives the round-trip: `a_hundred_page_document_round_trips_through_docx_with_its_unmodelled_part` (conformance.rs:249); commit builds the file and the cabinet keeps it: `a_commit_publishes_the_rooms_file_and_answers_with_the_cabinets_version_and_etag` (:820), `a_day_in_the_cabinet_passes_the_task_acceptance_list` (acceptance.rs:321) — version 3, new etag, comments/footnote/numbering parts, LibreOffice reads text and PDF; stale etag refused with the room's bytes as a copy: `a_stale_etag_is_refused_and_offers_the_rooms_bytes_as_a_copy` (:848); over the wire: `a_commit_crosses_the_wire_and_the_second_window_waits_for_the_lease` (cabinet/commit.rs:51), `a_moved_cabinet_file_is_a_conflict_and_the_window_keeps_its_own_copy` (:109), `a_file_larger_than_one_frame_commits_in_chunks` (:137), `a_large_file_commits_by_reference_without_carrying_bytes` (:151), `a_window_commits_by_reference_and_a_conflict_keeps_its_copy` (:188), `the_http_callback_receives_the_room_file_and_the_expected_etag` (:343), `the_http_callback_maps_the_cabinets_refusals` (:379); sink contract `crates/collab-server/src/cabinet.rs:69–:75, :181` | met on truth; the cabinet's version store is host-side by design |
| 7 | Sync server: own crate/binary, WebSocket/TLS/health/metrics/limits, JWT, snapshots and journal, restart, TTL, no content or tokens in logs | On truth: `crates/collab-server` (room map and limits `src/lib.rs:64–:90`, `FileJournal` `src/store.rs:22`, HTTP `/healthz`/`/metrics`/`/ws` `src/server.rs:32, :96–:98`, `CommitSink`/`HttpCabinetSink`/`RefusingSink` `src/cabinet.rs:69`, :181, :81, TLS `src/tls.rs:48`, env and exit 2 `src/main.rs:21–:44`), shared envelope and tickets `crates/collab-wire` (`frame.rs:141–:260`, `auth.rs:76` HS256), cabinet link `crates/collab-client` (`link.rs:67` dial/TLS, `endpoint.rs:105`/:114 join and resume, `client.rs:103`, :300/:329 commit and reference, `journal.rs`), seam over the link `crates/collab-cabinet` (`CabinetSession` `src/lib.rs:64`), shared contracts `craft_live`/`Texts`/relay at pin `83724dbd` (ADR-0016 §3, #8139 + stacked #8201). Tests: health/metrics without ticket (tests/it/main.rs:172), ordered entry and viewer refused (:192), scope lock (:224), expired/malformed ticket (:251), restart replays journal (:265), torn tail and corrupt record (:285), resume ahead (:213); TLS `two_windows_converge_with_carets_over_tls` (cabinet/tls.rs:55), `a_refreshed_ticket_dials_the_tls_room_again` (:91), `a_plain_dial_does_not_reach_a_tls_room` (:117); commit rules `a_commit_by_reference_without_a_capable_cabinet_is_refused_unavailable` (cabinet/commit.rs:223), `a_reference_commit_maps_an_unavailable_callback_explicitly` (:236) | met on truth: server, wire, client and cabinet link |
| 8 | Tests: unit, 2–3 clients, structural conflicts, reconnect, roles, 100+ pages, commit opens, track changes/comments | Counts above: 121 unit, 32 conformance, 17 window cases, 32 server, 3 client, 2 wire; one four-peer acceptance day, one three-peer 219-page room. Coverage: convergence and structure (conformance.rs:83, :151, :403, :435, :537, :564, :591), reconnect (:121, :991; cabinet/seam.rs:145), roles (:187, :188; tests/it/main.rs:192), hundred pages (:249; big_doc.rs:196), commit in LibreOffice (acceptance.rs:280, test :321), track changes and comments (:653, :696, :717, :742, :794) | met, with the harness numbers in the header |

## Boundaries and open items

- **PR in `storytold/wordcraft` — in progress.** `#10743` (`7c404eb89`, the adapter and the
  contract) and `#7747` (`781d6e47b`, the adapter alone) are open, `MERGEABLE`, `.github` not in
  the diff; `#10081` (`942887369`) is the AGENTS sync. None is merged: ADR-0027 keeps the merge
  off the critical path, and the truth branch is the fork's `collab/integration`.
- **§7 is on truth.** `crates/collab-server`, `crates/collab-wire`, `crates/collab-client` and
  `crates/collab-cabinet` carry the listener, tickets, journal, TLS, commit callback and the
  cabinet link; the shared contracts (`craft_live::Session`, `Texts`, the relay) stay in
  `craft-libs#8139`/`#8201` at pin `83724dbd`. Re-pin is its own change on the merge commit.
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
TASK section gains new evidence. Re-pin `craft-live` on the `#8139`/`#8201` merge commit. The
cabinet deployment runbook is in `adapter-increment.md`, "Cabinet deployment runbook
(2026-12-17)": point the listener at `COLLAB_CABINET_URL` and serve the staging endpoint above.
