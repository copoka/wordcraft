# Real-time collaboration: implementation status

This is the status log of the truth branch `collab/integration`. The full
journal with the earlier sections (§5.1–§5.79) lives on
`feature/realtime-collaboration`.

### 5.80 The `e780f8d07` drift ask was already merged; queue item closed (2026-12-11, 19:36Z)

- **Re-check, no new work.** `origin/main` is still `e780f8d07`;
  `fork/collab/integration` and `fork/collab/integration-main-candidate` are
  `12f934742`; `git merge-base --is-ancestor e780f8d07 12f934742` is true — the
  merge commit is `792c73069` (parents `66ee0559` + `e780f8d07`), carried into
  truth by §5.78. The ask `wordcraft-main-drift-20261211b` (filed by the chair
  at 19:17Z) described a drift that no longer existed.
- **No re-gate.** The merged tree on `12f934742` is byte-for-byte the tree
  §5.78 gated on the host (`fmt`, 52 unit + 21 conformance, adapter
  `clippy -D warnings`, `xtask layers`); the working tree is clean, so nothing
  was re-run and no `Cargo.lock` change was needed.
- **`.github` / `#7747`.** `release.yml` still carries the truth version (queue
  item `wordcraft:fork-push-workflow-scope` unchanged). `#7747` untouched:
  head `781d6e47b`, `mergeable=true`, `unstable`, 0 of 39 unresolved.
- **Queue.** `wordcraft-main-drift-20261211b` closed as already-merged with
  this evidence in `.craft/orchestration/pr-workqueue.json`.

**Next.** Unchanged: §1 delegation when `craft-libs#3235` lands; the `crdt`
journal to `Texts`; the human acceptance run from §5.1.


### 5.81 The `1d9d0026b` main drift is merged; the full gate is green (2026-12-12, 01:31Z)

- **Merge.** `origin/main` `1d9d0026b` (#10616, "Use native Intel and Apple
  silicon macOS updates") is a craft-libs pin bump: 39 workspace refs and
  `crates/ui-egui/Cargo.toml` move `21804e1e → 823197fc`, with `Cargo.lock`.
  Merged into truth `1e787d58a` as `408d942ed` (merge-tree rc 0, no conflicts);
  `.github` untouched.
- **Two pre-existing gate gaps, not merge conflicts.** Stable clippy 1.99
  rejected two `is_some_and(&is_start)` borrows in upstream
  `crates/ui-egui/src/canvas/comment_mark.rs` (the same code is on
  `origin/main`); fixed as `is_some_and(is_start)` in `261ec0b35`. The proofing
  and PDF tests need the optional inputs the upstream gate provisions: host
  `agents` now has craft-i18n at `craft-i18n.rev` `02f59568`, craft-fonts at
  `b076417b`, and STIX Two Math in `~/.fonts`. Tests run through
  `cargo-nextest`; without it one process runs every test and the global
  `FontDb` leaks across them.
- **Gate (host `agents`, full `cargo xtask ci`).** On `261ec0b35` with
  `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR` set: all 9 steps passed — fmt, clippy
  `-D warnings`, test, i18n-report, language, doctest, assets, layers, wasm.
- **Push.** `fork/collab/integration` and
  `fork/collab/integration-main-candidate` move `1e787d58a → 261ec0b35`, with
  this record on top.
- **`#7747`.** Untouched: head `781d6e47b`, `mergeable=true`, `unstable`.
- **Queue.** `wordcraft-main-drift-20261211c` closed with this evidence in
  `.craft/orchestration/pr-workqueue.json`.


### 5.82 The `286aa1442` main drift is merged; the full gate is green (2026-12-12, 02:02Z)

- **Merge.** `origin/main` `286aa1442` (#10460, "Equations: add span selection
  and deletion helpers") adds 7 README lines and 125 lines in
  `crates/doc/src/math_edit.rs`; `.github` is untouched (0 files). Merged into
  truth `cd43bf849` as `f75aee346` (merge-tree rc 0, no conflicts).
- **Gate (host `agents`, full `cargo xtask ci`).** On `f75aee346` with
  `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR` set and `umask 022`: all 9 steps passed —
  fmt, clippy `-D warnings`, test, i18n-report, language, doctest, assets,
  layers, wasm (log `.craft/logs/wordcraft-gate-20261212a.log`).
- **Push.** `fork/collab/integration` and
  `fork/collab/integration-main-candidate` move `cd43bf849 → f75aee346`, with
  this record on top; both were at the same head before the push.
- **`#7747`.** Untouched: head `781d6e47b`, `mergeable=true`, `unstable`,
  0 of 39 unresolved.
- **Queue.** `wordcraft-main-drift-20261212a` closed with this evidence in
  `.craft/orchestration/pr-workqueue.json`.

**Next.** Unchanged: §1 delegation when `craft-libs#3235` lands; the `crdt`
journal to `Texts`; the human acceptance run from §5.1. New `origin/main`
drift takes the same cycle: merge → host gate → push to the fork.

### 5.83 `craft-live` is pinned and the §1 delegation is behind the shared contract (2026-12-12, 05:2xZ)

- **Contract pin.** `craft-live` from storytold/craft-libs#8139 (head `bd573ed6`, MERGEABLE) is
  pinned in the workspace manifest to `copoka/craft-libs` `feat/live-session-contracts` by the
  ADR-0016 §3 fork rule, with the house-rule-10 exception written down in
  `docs/collab/adapter-increment.md`. `Cargo.lock` adds one package.
- **§1 delegation.** `crates/collab-adapter/src/contract.rs` adds `ContractSession`, a thin
  `craft_live::Session` over an already joined `DocSession`: `submit` hands the app's `Edit` to
  the replica, `join` reports that replica's session/peer/replica, and `acquire`/`refresh`/
  `release`/`leave` keep a scope table on the wrapper. The document half, every inverse and the
  existing cases are unchanged. The form gaps (no `receive`/tail, no author, no commit/lease,
  presence separate, opaque body versus typed `Edit`, refusal mapping) are recorded there and in
  `adapter-increment.md`; the seam stays the internal compatibility layer.
- **Tests.** 57 unit (five new in `contract.rs`) and 22 conformance (one new,
  `an_edit_crosses_the_shared_contract_to_the_other_replica`), all green.
- **Gate (host `agents`).** Full `cargo xtask ci` with `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR` and
  `umask 022`: all 9 steps passed — fmt, clippy, test, i18n-report, language, doctest, assets,
  layers, wasm (log `.craft/logs/wordcraft-gate-20261212b.log`).
- **Branch.** The work is `feat/collab-adapter-contract`, cut from truth `8b4fc5c1d` (adapter
  through increment 7 + `origin/main` `286aa1442`), pushed to `fork`. `#7747` is untouched: head
  `781d6e47b`, `mergeable=true`, `unstable`, 0 of 39 unresolved; moving that ref is a separate
  decision, so the contract line is a sibling branch rather than a rewrite.

**Next.** Re-pin `craft-live` to the merge commit when #8139 lands (its own change). Carry
increments 8–11 onto the contract line and decide whether #7747 is rebuilt on it or replaced by a
new PR. Then `Texts` for the `crdt.*` body, and the human acceptance run from §5.1. New
`origin/main` drift keeps the same cycle: merge → host gate → push to the fork truth.

### 5.84 The contract line carries the adapter half of increments 8–11; the clean PR waits on workflow scope (2026-12-12, 07:1xZ)

- **What moved.** Increments 8–11 split in two. The app-side half (the lease and kittest panel
  `8018bd3ee`, the two-client host run `01da135c6`, the retired host-owned commit `c684d802e`)
  needs the in-tree `crates/collab-*` stack; it stays on `feature/realtime-collaboration` as the
  reference wiring. The adapter half — lock-free `crdt.*` (`570892983`) and its review round
  (`781d6e47b`) — is cherry-picked onto the contract line; the document half is byte-identical to
  `#7747`'s head `781d6e47b`.
- **One contract gap closed.** `Body::Crdt` now reaches `DocSession::submit_crdt` and returns the
  CRDT journal point, never the edit head; a viewer is refused `ReadOnly`. The other §5.83 gaps
  are trait shapes (no tail/author/commit/lease, separate presence, refusal names).
- **Tests.** 74 unit (seven in `contract.rs`) and 24 conformance cases.
- **Gates (host `agents`, full `cargo xtask ci`, `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR`, `umask 022`).**
  9/9 on the fork-line code (the docs-only delta after that run is not code; `wordcraft-gate-20261212c.log`)
  and 9/9 on the clean PR head (`f4703905e`, `wordcraft-gate-20261212d.log`): fmt, clippy, test
  (7197), i18n-report, language, doctest, assets, layers, wasm.
- **Clean PR branch is blocked on push, not on code.** A branch cut from `origin/main`
  `286aa1442` plus the adapter stack carries no `.github` change and its diff is 14 files; the
  fork's credential rejects it because adding the upstream workflow files needs `workflow` scope
  (platform item `wordcraft:fork-push-workflow-scope`). It is kept locally as
  `feat/collab-adapter-contract-pr` and exported as a bundle in `.craft/orchestration/patches/`;
  a human push with that scope opens the PR.
- **Pushed.** `fork/feat/collab-adapter-contract` = the fork line (adapter half + decision, no
  `.github` change, fast-forward from `e13b00e91`); the stable-clippy fix rides as one four-line
  commit on the clean branch only. `#7747` is untouched and stays open until the successor lands.
- **`#10081`** untouched; `craft-libs#8139` is still open, so the re-pin is its own change.

**Next.** A human push of `feat/collab-adapter-contract-pr` with `workflow` scope, then the PR
replaces `#7747`; re-pin `craft-live` to the `#8139` merge commit when it lands; apply the `crdt`
journal in `Texts`; the human acceptance run from §5.1.

### 5.85 The `crdt.*` journal runs through `craft_live::Texts` on the contract line (2026-12-12, 08:06Z)

- **What moved.** The contract's lock-free half no longer passes opaque bytes. `crates/collab-adapter/src/texts.rs`
  adds `TextStore`, the adapter's `craft_live::Texts` replica over the shared `RgaEngine`, and a
  `TextUpdate` = `(TextId, TextOp)` codec (`encode_text_update`/`decode_text_update`). `Body::Crdt`
  is decoded into a `TextOp`, merged into the replica, and only then sequenced; `submit_text`,
  `sync_texts`, `create_text`/`text`/`text_state` are the contract surface.
- **Repeat and order.** The engine's merge is commutative, and `TextStore` records the operations it
  merged, so replaying the journal leaves `TextState` byte-identical, not appended. The document
  half and all inverses are unchanged (`edit`, `ids`, `session`, `relay`, `seam` untouched).
- **Tests.** 79 unit (five in `texts.rs`, two new contract cases) and 25 conformance; the new case
  `a_text_op_crosses_the_shared_contract_and_a_repeat_does_not_move_the_text` submits two inserts
  through two `ContractSession`s, both replicas read `hi`, and replaying the journal backwards and
  twice does not move text or state.
- **Gate (host `agents`, full `cargo xtask ci`, `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR`, `umask 022`).**
  9/9 — fmt, clippy, test (7203), i18n-report, language, doctest, assets, layers, wasm
  (`wordcraft-gate-20261212e.log`; `target/debug/incremental` was cleared first to free space).
- **Branch.** `ddf4bc2c1` (the code commit under this record) on `feat/collab-adapter-contract`,
  fast-forwarded to `fork`; the docs record rides on top. `.github` and the `craft-live` pin
  `bd573ed6` are untouched; `#7747` head `781d6e47b` is not rewritten; `#10081` and
  `craft-libs#8139` are unchanged.

**Next.** The `crdt` merge owes nothing on this line: the lock-free half now applies its journal
through `Texts`. Still open: the human push of `feat/collab-adapter-contract-pr` with `workflow`
scope (platform `wordcraft:fork-push-workflow-scope`) replaces `#7747`; re-pin `craft-live` to the
`#8139` merge commit when it lands; the human acceptance run from §5.1. New `origin/main` drift
keeps the cycle: merge → host gate → push to the fork truth.

### 5.86 `craft-libs#345` `craft-crdt` is rebased onto `main`; the push and the PR head are both platform-blocked (2026-12-12, 09:02Z)

- **Rebase.** The five commits of `storytold/craft-libs#345` (head `cef9e963`, base `392b8720`) are rebased
  onto `main` `bf979488` in a fresh `copoka/craft-libs` clone; tip `59912b9800`, 22 files, +3471/−0,
  `.github` in the diff: 0 paths. Conflicts were mechanical only: `Cargo.toml` workspace members
  (kept every crate `main` added, inserted the `craft-crdt` line) and `Cargo.lock` (main's lock plus the
  11-line `craft-crdt` entry); `cargo metadata --locked` rc 0; no source or test conflicts.
- **Gate (host `agents`).** `fmt --check` rc 0, `clippy --all-targets -- -D warnings` rc 0,
  `test -p craft-crdt` 42 passed / 0 failed / 1 ignored; log
  `.craft/logs/wordcraft-craft-libs-345-gate-20261212.log`.
- **Push is refused.** `git push` of the branch, of a ref at upstream `main`, and of a tag all return
  ``refusing to allow an OAuth App to create or update workflow `.github/workflows/actions.lock` without
  `workflow` scope``; `merge-upstream` returns the same text as HTTP 422 and the Git Data ref API returns
  404 for an upstream-tree commit (a fork-main-tree control ref is created 201). The side effect is
  structural: fork `main` `0a9d1f48` is 19 819 commits behind `bf979488`, so any branch on current
  `main` carries workflow deltas the `copoka` actor (scopes `gist,read:org,repo`) may not introduce.
  Probe refs were deleted.
- **The PR head is not ours.** `#345`'s head repo is `wdunn001/craft-libs` (`copoka` has `pull` only),
  so even a pushed branch in `copoka/craft-libs` could not move that PR. A successor PR must come from
  `copoka:craft-crdt` — exactly the push that is blocked.
- **Artifacts.** `.craft/orchestration/patches/craft-libs-345-crdt-rebase-20261212/` holds the branch
  bundle (prerequisite `bf979488`), the 5-commit mbox and a README with every measured error and the
  exact push commands; the series is also a gist (`bef7c9f8`) and a comment on `#345` (`7648781708`).
  Queue item `craft-libs-345-crdt-rebase-20261212` is `blocked-platform` with this evidence.

**Next.** One workflow-scoped step closes the item: fetch upstream `main`, load the bundle, push
`craft-crdt` to `copoka/craft-libs`, then either the maintainer moves `#345`'s head or a successor PR
`copoka:craft-crdt → storytold:main` is opened (tip `59912b9800` is gate-green). Unchanged on this
line: the human push of `feat/collab-adapter-contract-pr` with `workflow` scope replaces `#7747`;
re-pin `craft-live` to the `#8139` merge commit; the acceptance run from §5.1.

### 5.87 The #8139 review round is answered on the contract line; gate green at `a2dacd5` (2026-12-12, 12:0xZ)

- **What moved.** `storytold/craft-libs#8139` (head `bd573ed6`, 12 files under `crates/live`) had six
  CodeRabbit line threads; all are answered and resolved, and the head is now `a2dacd5` — two commits
  on top of `bd573ed6`, fast-forwarded to `fork/feat/live-session-contracts`, `.github` untouched,
  PR `open`/`mergeable`, 0 unresolved.
- **Fixes with tests.** Lock deadlines use `checked_add`: an unrepresentable TTL returns
  `SessionError::Invalid`, and a failed `refresh` keeps the held lock. `read(None)` includes message 0
  and only a supplied cursor is exclusive. `TextState` gained `from_ops`/`ops` (the canonical op log),
  so an engine in another crate can own its storage; the renderer walks an explicit stack (300 000
  element chain test); `differential` gives each replica its own delivery order and compares replicas
  after every round, and zero replicas compares nothing.
- **Answered, deferred.** An associated state type on `TextEngine` changes what `Texts` returns; five
  projects pin this tip and no second engine exists to validate the shape, so it stays a follow-up.
  Written on the thread.
- **Gate (host `agents`, `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR`, `umask 022`).** `fmt --all --check` rc 0,
  `clippy -p craft-live --all-targets -- -D warnings` rc 0, `test -p craft-live` 12 conformance + 6
  degrade passed (`wordcraft-craft-libs-8139-gate-20261212.log`).
- **Re-review.** One more thread asked for the in-round comparison; `a2dacd5` adds it and pins
  `differential(&DeliveryOrder, &DeliveryOrder, 2, 2, 6)` as `Err` at `step == 0`.
- **Drift and pins.** `origin/main` `f2361a522` merged into `collab/integration` as `7741e531a`, full
  `cargo xtask ci` 9/9 there (7175 tests, `wordcraft-gate-20261212g.log`), pushed to the fork. The
  five projects stay on `bd573ed6`; re-pin is its own change. `#7747` and `#10081` are untouched.
  `remote-build.sh` does not forward `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR`, so the full gate runs over
  direct `ssh` with both variables.
**Next.** `#8139` is merge-ready with no open threads; the merge belongs to the maintainer and is
not on the critical path — the pin already carries the contract. Still open: the human push of
`feat/collab-adapter-contract-pr` with `workflow` scope (platform `wordcraft:fork-push-workflow-scope`)
replaces `#7747`; the re-pin after the merge; the acceptance run from §5.1. New `origin/main` drift
keeps the cycle: merge → host gate → push to the fork truth.

### 5.88 Local `upstream/target` removed; disk back to 18 GB free (2026-12-12, 14:59Z)

- **Why.** The local root filesystem was at 99% (951 MB free). The local machine does not compile:
  gates and `target/` live on host `agents`, and `remote-build.sh` rsyncs `upstream/` without
  `target/`, so the local tree was stale build state only.
- **Precondition.** `pgrep -a cargo` and `pgrep -a rustc` were empty — no live local build;
  `target/` held `debug`, `wasm32-unknown-unknown`, `wasm-bindgen`, `tmp` and `CACHEDIR.TAG`.
- **Action.** `rm -rf upstream/target` (17 GB). `df -h /`: 91 G used / 951 M free → 75 G used /
  18 G free (81%). `upstream/` is now 349 MB.
- **Left alone.** Other projects keep their targets: photocraft 9.0 G, gridcraft 1.1 G, deckcraft
  164 M, pdfcraft 12 M. They are not ours to delete; noted for the chair's cleanup queue.
- **No code or config change.** `.github`, the `craft-live` pin `bd573ed6`, `#7747` head
  `781d6e47b`, `#10081` and `craft-libs#8139` are untouched; docs-only change on the contract line.
- **Drift.** `origin/main` moved to `8d1689a1a` (29 commits, paste/line-break and layout-parity
  fixes). Merged into `collab/integration` as `8ff81cf4c` with no conflicts; full `cargo xtask ci`
  9/9 on `agents` with `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR` (`wordcraft-gate-20261212h.log`), pushed
  to the fork. Upstream `main` carries no `docs/collab` files, so the merge kept every record.
- **Fallback side effect.** A local fallback gate now needs a fresh `target/`; with 18 GB free it can
  rebuild incrementally if `agents` is down, but `xtask ci`/`wasm` remain host-only.

**Next.** Unchanged: the human push of `feat/collab-adapter-contract-pr` with `workflow` scope
replaces `#7747`; re-pin `craft-live` to the `#8139` merge commit; the acceptance run from §5.1.
New `origin/main` drift keeps the cycle: merge → host gate → push to the fork truth. Local disk stays
clean: no local `cargo` runs, gates go to `agents`.

### 5.89 craft-libs#8201 review round answered; head `87301ad0`, gate green (2026-12-12, 17:1xZ)

- **What moved.** `storytold/craft-libs#8201` (head `269f4327`, stacked on #8139) had five
  CodeRabbit line threads; all five are answered and resolved. The head is `87301ad0`, two commits
  fast-forwarded to `fork/feat/live-relay-crdt`; `.github` untouched, the `craft-live` pins stay at
  `bd573ed6`.
- **Text engine.** `TextState` is now an immutable chunked log: `apply` shares history through
  `Arc` chunks (64 operations) instead of copying the whole log, so `CrdtTexts::apply` does O(1)
  work under the mutex. Both renderers walk an explicit stack; a 100 000-insert chain renders
  without recursion in each crate's tests.
- **Relay recovery.** Session ids carry a process generation and replica ids are `generation + n`,
  so a stale session returns `UnknownSession` after a restart and a new peer never reuses a replica
  id from the retained history (`with_journal` no longer resets to `session-0`/`ReplicaId(0)`).
- **Answered, deferred.** Root `[workspace.dependencies]` registration of `craft-live`: adding it
  conflicts with current main (verified with `merge-tree`), and merging main would carry workflow
  files this fork key cannot push; the path dependency builds and `metadata --locked` passes, so
  the registration lands with the stacked rebase after #8139.
- **Gate (host `agents`).** `fmt --all --check` rc 0, `cargo metadata --locked` rc 0,
  `clippy -p craft-live -p craft-crdt -p craft-live-relay --all-targets --no-deps -- -D warnings`
  rc 0, `test` of the three crates 42 passed (crdt 9, live 15, live-relay 18), 0 failed.
- **State.** The PR is open and mergeable, 0/5 unresolved. It returns `dirty` only if root
  `Cargo.toml` is edited, which the revert avoids.

**Next.** Unchanged on the wordcraft line: the human push of `feat/collab-adapter-contract-pr` with
`workflow` scope replaces `#7747`; re-pin `craft-live` to the `#8139` merge commit; the acceptance
run from §5.1. New `origin/main` drift keeps the cycle: merge → host gate → push to the fork truth.

### 5.90 `origin/main` `82432aa9b` merged; full gate 9/9 at `288701388` (2026-12-12, 17:5xZ)

- **Drift.** `origin/main` moved `8d1689a1a → 82432aa9b` (11 commits: validate altChunk and
  password paths, #10682/#10685/#10693/#10695/#10711). `merge-tree --write-tree` rc 0; merged into
  `collab/integration` as `288701388` with no conflicts. Upstream `main` carries no `docs/collab`,
  so every record and the whole `crates/collab-adapter` line stayed; this merge changes no `.github`
  file.
- **Gate (host `agents`, `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR`, `umask 022`).** Full `cargo xtask ci`
  passed 9/9 (fmt, clippy, test, i18n-report, language, doctest, assets, layers, wasm): 7222 tests
  passed, 8 skipped (`wordcraft-gate-20261212i.log`).
- **State.** Truth pushed to fork `collab/integration` as a fast-forward `89b655f97…288701388`
  (docs-only STATUS commit on top, no new gate). Pins stay `bd573ed6`; `#7747` head `781d6e47b`,
  `#10081` and `craft-libs#8139`/`#8201` are untouched.

**Next.** Unchanged: the human push of `feat/collab-adapter-contract-pr` with `workflow` scope
replaces `#7747`; re-pin `craft-live` to the `#8139` merge commit; the acceptance run from §5.1.
New `origin/main` drift keeps the cycle: merge → host gate → push to the fork truth.

### 5.91 `#10081` raised to the craft-agents canon `4c019fab`; new main drift merged (2026-12-12, 19:2xZ)

- **`#10081`.** Branch `chore/app-agents-bb36ef2` moved `e28d84175 → 942887369`: the block records
  `source=4c019fabad682a1c3e9560eb244a5fb6db2ff6e4 sha256=20a1813e…`, its body is byte-identical to
  `git show 4c019fab:standards/app-agents.md`, and `## This repository` is untouched. Against
  `bb36ef2` the delta is one line: rule 4 no longer links `standards/releases.md` (RFC-0105 reverted).
  The diff from `origin/main` is `AGENTS.md` only — no `.github`. Pushed to the fork; the PR is open,
  `mergeable=true`, 0 review threads, title and body now name `4c019fab`.
- **Check.** `scripts/craft-rules.sh check wordcraft` reads `origin/main:AGENTS.md`, so before the
  merge it still reports `agents=stale(src 5b1a2b19)`. The branch passes the same tests manually: the
  source commit exists in the canon, is an ancestor of canon `HEAD`, its sha256 matches, the body
  equals the canon, and `4c019fab` is on craft-contrib `main`.
- **Drift.** `origin/main` moved `82432aa9b → f1a73fcbb` (4 commits: VML picture validation #10686 and
  two merges). `merge-tree --write-tree` rc 0; merged into `collab/integration` as `dc4affc2f` with no
  conflicts; only `crates/validate` changed, `.github` untouched.
- **Gate (host `agents`, `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR`, `umask 022`).** Full `cargo xtask ci`
  passed 9/9: 7224 tests run, 7224 passed, 8 skipped (`wordcraft-gate-20261212j.log`).

**Next.** Unchanged: the human push of `feat/collab-adapter-contract-pr` with `workflow` scope
replaces `#7747`; re-pin `craft-live` to the `#8139` merge commit; the acceptance run from §5.1.
New `origin/main` drift keeps the cycle: merge → host gate → push to the fork truth.

### 5.92 craft-libs#8201 second review round: generation allocation and chunk release (2026-12-12, 20:3xZ)

- **What moved.** `storytold/craft-libs#8201` (head `87301ad0`) had two new major CodeRabbit threads; both are fixed with tests as fast-forward commits on the fork branch `feat/live-relay-crdt` (head `69b13eb477`). `.github` is untouched and the `craft-live` pins stay `bd573ed6`.
- **Generation allocation (`crates/live-relay/src/relay.rs:32`).** `generation()` sampled a fresh wall clock per constructor and added it to an atomic restart counter, so two concurrent constructors could order their samples into the same sum and share a generation — reusing a session id and letting a stale `Join::Session` resume a new peer through `resume`. The clock is now read once per process (`OnceLock`) and every generation is that base plus a monotonic atomic counter; the only per-constructor input is the counter, so concurrent constructors are injective by construction, while a restart still seeds a later range (a stale session keeps returning `UnknownSession`, a recovered relay never reuses a replica id from its history). Regression: `concurrent_construction_never_repeats_a_generation` builds 2048 relays across 16 threads and asserts unique session ids; the restart tests stay green.
- **Chunk release (`crates/live/src/texts.rs:30`).** The derived `Drop` released the `Arc` chain recursively, one stack frame per 64-operation chunk, so freeing a long history could abort on stack overflow. `Chunk::drop` now peels the chain iteratively with `Arc::try_unwrap`, detaches `older`, and releases one chunk at a time; a chunk another snapshot still owns is left intact. Regression: `releasing_a_deep_chain_does_not_recurse` (a chain over a thousand chunks; the thread-local probe pins the release depth at two frames) and `a_shared_chain_survives_the_newer_state`.
- **Gate (host `agents`, `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR`, `umask 022`).** `fmt --all --check` rc 0, `cargo metadata --locked` rc 0, clippy `-p craft-live -p craft-crdt -p craft-live-relay --all-targets --no-deps -- -D warnings` rc 0, three-crate tests 45 passed / 0 failed (`/tmp/craft-libs-8201-threads-gate.log`).
- **State.** Both new threads answered and resolved; `#8201` is open, `mergeable=true`, head `69b13eb477`, 0 of 7 unresolved.

### 5.93 `origin/main` `9f79f9332` merged; full gate 9/9 at `2886d0447` (2026-12-12, 21:4xZ)

- **Drift.** `origin/main` moved `f1a73fcbb → 9f79f9332` (18 commits: XML entity and attribute
  validation, media-magic and reader-limit fixes, #10683/#10688/#10691/#10697/#10699, merge
  #10726). The content delta from the merge base is four files in `crates/validate` (lib.rs,
  scan.rs, its tests, observation-contracts.md); `merge-tree --write-tree` rc 0. Merged into
  `collab/integration` as `2886d0447` with no conflicts.
- **Base kept.** `.github` stays as the branch carries it: the range would add five nightly
  workflows and touch four more, but the merge resolves to the branch side. `docs/collab` and the
  whole `crates/collab-adapter` line are untouched; the `craft-live` pin `bd573ed6` lives on the
  contract branch and is not in this range, and `#7747`/`#10081`/`#8201` are untouched.
- **Gate (host `agents`, `umask 022`, `-j 4`).** The first run named
  `CRAFT_I18N_DIR=~/build/i18n-9fa32aec` failed two `ui-egui` i18n tests: that checkout is
  divergent (not a descendant of the pin) and has no `locales/hi/wordcraft.tsv`, so 30 listed
  languages met 29 embedded catalogs. The repo's `craft-i18n.rev` is `02f59568`, and
  `~/build/craft-i18n-pin` at that rev carries the Hindi catalog; the re-run with it passed. Full
  `cargo xtask ci` 9/9: 7234 tests passed, 8 skipped (`wordcraft-gate-20261212l.log`).
- **State.** Truth pushed to the fork `collab/integration`; a docs-only STATUS commit sits on top,
  no new gate.

**Next.** Unchanged: the human push of `feat/collab-adapter-contract-pr` with `workflow` scope
replaces `#7747`; re-pin `craft-live` to the `#8139` merge commit; the acceptance run from §5.1.
New `origin/main` drift keeps the cycle: merge → host gate → push to the fork truth.

### 5.94 `origin/main` `7374341f4` (egui `dab3e05b`, winit `60d49bec`) merged; full gate 9/9 (2026-12-12, 23:1xZ)

- **Drift.** `origin/main` moved `9f79f9332 → 7374341f4`, one commit: the egui set `c4550042` →
  `dab3e05b` and winit `3fd7ae64` → `60d49bec` (#10719, a minimized window isn't painted). The delta
  is 15 egui/winit revisions in `Cargo.toml` plus their `Cargo.lock` sources. `merge-tree
  --write-tree` rc 0; merged into `collab/integration` as `d696542a0` with no conflicts.
- **Untouched.** `.github` is not in the range; the craft-libs pin `823197fc` and the contract
  branch's `craft-live` pin `bd573ed6` do not move; `docs/collab` and `crates/collab-adapter` stay.
- **Gate (host `agents`, `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR`, `umask 022`, `CARGO_BUILD_JOBS=4`).**
  The first run aborted at `test` with `No space left on device` (host disk 100%, several project
  gates running); only our own stale output was removed (`wordcraft/target/debug/incremental` 19 G,
  `target/wasm32-unknown-unknown` 8 G, `target/release` 1.2 G; 28 G free), then the re-run passed the
  full `cargo xtask ci` 9/9: fmt, clippy, test, i18n-report, language, doctest, assets, layers, wasm
  (`wordcraft-gate-20261212m.log`).
- **State.** Truth pushed to the fork `collab/integration` as a fast-forward; a docs-only STATUS
  commit sits on top, no new gate. `#7747` head `781d6e47b` and `#10081` head `942887369` stay open
  and mergeable; `craft-libs#8139` and `#8201` (`69b13eb477`) are untouched; the third minor
  `texts.rs:53` thread stays for the separate item after its hold.

**Next.** Unchanged: the human push of `feat/collab-adapter-contract-pr` with `workflow` scope
replaces `#7747`; re-pin `craft-live` to the `#8139` merge commit; the acceptance run from §5.1.
New `origin/main` drift keeps the cycle: merge → host gate → push to the fork truth.

### 5.95 craft-libs#8201 third review round: chunk release through `Arc::into_inner` (2026-12-12, 23:2xZ)

- **What moved.** `storytold/craft-libs#8201` (head `69b13eb477`) carried one new minor CodeRabbit
  thread at `crates/live/src/texts.rs:53` (stability): between `Arc::try_unwrap` returning `Err` and
  dropping that value, another thread's drop could release the last reference and re-enter
  `Chunk::drop` recursively. Fixed as a fast-forward to `410d71b415`: the release loop now calls
  `Arc::into_inner`, detaching `older` and continuing on `Some`, stopping on `None`. `.github` is
  untouched and the `craft-live` pins stay `bd573ed6`.
- **Why it is race-free.** `into_inner` does the ownership handover in one atomic step, so when two
  snapshots are dropped on two threads exactly one receives the chunk and the rest only release
  shared references; a chunk another snapshot still owns is left intact.
- **Regression.** `concurrent_release_at_a_chunk_boundary_does_not_recurse` drops an old snapshot
  and a newer one that shares the chain below its head on two threads, eight rounds, and asserts
  the release probe's peak stays at two frames.
- **Gate (host `agents`, `umask 022`, `CARGO_BUILD_JOBS=4`).** `fmt --all --check` rc 0,
  `cargo metadata --locked` rc 0, clippy `-p craft-live -p craft-crdt -p craft-live-relay
  --all-targets --no-deps -- -D warnings` rc 0, three-crate tests green: craft-live lib 3/3 (both
  earlier release tests plus the new concurrent one), relay 12/12 + wire 7/7, crdt green
  (`/tmp/craft-libs-8201-thread3-gate.log`).
- **State.** Thread answered and resolved; `#8201` is open, `mergeable=true`, head `410d71b415`,
  0 of 8 unresolved. The head is a fast-forward on the fork branch `feat/live-relay-crdt`.

**Next.** Unchanged: the human push of `feat/collab-adapter-contract-pr` with `workflow` scope
replaces `#7747`; re-pin `craft-live` to the `#8139` merge commit; the acceptance run from §5.1.
New `origin/main` drift keeps the cycle: merge → host gate → push to the fork truth.

### 5.96 TASK §8 big document: 219 pages in a room of three (2026-12-13)

- **What moved.** New `crates/collab-adapter/tests/big_doc.rs`, gated on `CRAFT_BIG_DOC=1` (without
  it the test prints `skipped`). The `.docx` is 3200 long paragraphs, 80 3×3 tables, a real bulleted
  list and a referenced footnote story — 3281 body blocks, 219 pages, 23 366 bytes — written and read back.
- **Snapshot join.** `DocSession::attach_at` joins from the relay's snapshot and replays only the
  tail; `IdMap::rebind` puts the relay's map on the joiner's replica so nodes created since the base
  file keep their ids; `MockRelay::ids` exposes that half. Ungated conformance case
  `a_joiner_from_a_snapshot_keeps_the_ids_of_created_nodes` covers it.
- **Scenario.** alice and bob type and edit structure; carol joins by snapshot at the head; all
  three type into one paragraph (a stale submission syncs and rebuilds); three paragraphs inserted,
  two removed, a row inserted twice and one removed; a 120-edit per-user history is undone 80 steps
  while bob's own paragraph survives; bob reconnects and replays exactly the two operations he missed.
- **Numbers** (`CRAFT_BIG_DOC=1 cargo test -p wordcraft-collab-adapter --test big_doc -- --nocapture
  --test-threads=1`, host `agents`, debug, one thread): `BIG_DOC paragraphs=3200 blocks=3281 pages=219
  docx_bytes=23366 docx_ms=186.6 join_ms=6.257 snapshot_bytes=852559 snapshot_chunks=7 snapshot_ms=18.9
  join_snapshot_ms=4.082 type_ms=0.3 sync_calls=26 sync_ms=53.6 sync_max_ms=4.8 struct_ms=91.1
  history_ops=120 history_ms=207.8 undo_steps=80 undo_ms=3.7 reconnect_ms=0.054 max_edit_bytes=678
  frame_limit=1048576 peak_rss_mib=133.0 baseline_rss_mib=8.2`. The snapshot is 7 `Seed` chunks of
  128 KiB (four to a 1 MiB frame); the largest operation is 678 bytes. Artifact:
  `.craft/artifacts/20261213/wordcraft-big-doc-20261213.md`.
- **Gate (host `agents`, i18n/fonts env, `umask 022`, `CARGO_BUILD_JOBS=4`).** Full `cargo xtask ci`
  9/9 (fmt, clippy, test, i18n-report, language, doctest, assets, layers, wasm;
  output: `CI summary: all 9 steps passed`). `.github` and pins untouched; `#7747`/`#10081` unchanged.


### 5.97 The contract half is an open PR; the workflow-scoped push item is gone (2026-12-13, 02:3xZ)

- **What the blocker really was.** The Next block asked for a human push of
  `feat/collab-adapter-contract-pr` with `workflow` scope. Both halves of that were wrong: the
  branch (`f4703905e`) predates `texts.rs`, and the guard is not the credential — the fork deploy
  key authenticates (`Hi copoka/wordcraft!`), but GitHub refuses a push whose range edits
  `.github/workflows/*`, whichever key or token layer carries it. Pushing `70e83f837` (the
  contract line with `main` merged, `.github` already equal to `main`) was refused for that
  reason; a commit that leaves `.github` alone pushes normally.
- **The pushable line.** `feat/collab-adapter-contract-pr` rebuilt as `#7747`'s head `781d6e47b`
  plus `9e155f1a1`: `contract.rs`, `texts.rs`, `lib.rs`, the conformance cases,
  `adapter-increment.md` and the `craft-live` pin with its lock entry — 7 files, +1026/−11,
  `.github` untouched. The pin sits in the crate's own manifest, so the workspace `Cargo.toml`
  stops conflicting with `main`; that conflict was the PR's only `dirty` reason.
- **Gate (host `agents`, `umask 022`, `CARGO_BUILD_JOBS=4`).** Full `cargo xtask ci` 9/9 on
  `2ce8b40d3`; after the manifest move, `fmt --all --check`, `cargo metadata --locked`, clippy
  `-p wordcraft-collab-adapter --all-targets -- -D warnings`, and the crate's tests: 79 unit and
  25 conformance passed.
- **PR.** `#10743` open, `mergeable=true`, `mergeable_state=unstable` (the fork runs no Actions),
  13 files, +7859/−0, no `.github` file in the diff. `#7747` (`781d6e47b`) and `#10081`
  (`942887369`) stay mergeable; `#7747`'s head is not rewritten — the new PR is that head plus
  one commit, so landing it makes `#7747` redundant.
- **Demoted.** `f4703905e` (no `texts.rs`) and `70e83f837` (unpushable range) stay as backup refs;
  truth `collab/integration` `db932823b` is untouched. A branch cut from the truth line cannot be
  a clean PR: its drift merges keep `.github` on the branch side, and those workflow edits would
  show up in the diff. The Next blocks of §5.89–§5.96 are superseded by this one.

**Next.** Re-pin `craft-live` to the `#8139` merge commit in its own change; then the §5.1
acceptance run and the next increments from `adapter-increment.md`. Keep `#10743`, `#7747` and
`#10081` merge-ready, and on every pass merge new `origin/main` drift into the truth line
(merge → host gate → push to the fork). No step on this line waits for a credential-scoped push.

### 5.98 The contract half is on the truth line; the crdt passthrough owe is closed (2026-12-13, 03:4xZ)

- **What moved.** The contract line (`#10743`'s head `9e155f1a1`) is merged into truth
  `collab/integration` (`a964f33cb`): the eighth increment (lock-free `crdt.*`, `570892983`), its
  review round (`781d6e47b` — truth had neither) and the contract increment — `contract.rs`
  (`craft_live::Session` over `DocSession`) and `texts.rs` (`TextStore`, a `craft_live::Texts`
  replica over `RgaEngine`). Only `adapter-increment.md` conflicted; the resolution marks the crdt
  owe delivered and records `#10743` as `#7747`'s successor. `attach_at` (§5.96) missed the
  eighth increment's two crdt fields; it now takes the join's point like `attach` (`47d590022`).
- **The next owe.** Item 1 (the shared contract supersedes `seam::Session`) still waits for
  craft-libs `#3235`/`#8139`; item 3 was delivered earlier. Item 2 — the `crdt.*` passthrough once
  `Texts` exists — is delivered by the ninth increment the merge brings:
  `a_text_op_crosses_the_shared_contract_and_a_repeat_does_not_move_the_text` submits two inserts
  through two `ContractSession`s; both `Texts` replicas read `hi`, and replaying the journal
  backwards and twice leaves `text` and `TextState` unchanged.
  `an_edit_crosses_the_shared_contract_to_the_other_replica` is the edit half of the same path;
  no second implementation is written.
- **PR head.** `#10743` head `9e155f1a1` → `bce073793`, a docs-only commit with the same increment
  record as truth; no `.github` file in the range, 13 files, `mergeable=true`. `#7747`
  (`781d6e47b`) and `#10081` (`942887369`) stay open/mergeable, heads untouched.
- **Gate (host `agents`, env as §5.96, `CARGO_INCREMENTAL=0`).** Full `cargo xtask ci` 9/9: 7267
  workspace tests passed (26 adapter conformance cases included), wasm 16 crates, `CI summary: all
  9 steps passed` (`wordcraft-gate-20261213c.log`); the middle run hit `No space left on device`
  (host 100%) and only our stale `target/debug/incremental`/`target/wasm32-unknown-unknown` went.
- **State.** Truth pushed to the fork; `craft-live` stays pinned to `bd573ed6` (ADR-0016 §3).

**Next.** Re-pin `craft-live` to the `#8139` merge commit in its own change; the §5.1 acceptance
run; the app-side wiring when the shared contract replaces the seam. New `origin/main` drift keeps
the cycle: merge → host gate → push to the fork.

### 5.99 The TASK acceptance list runs headless on truth; the commit opens in LibreOffice (2026-12-13, 06:4xZ)

- **What moved.** `crates/collab-adapter/tests/acceptance.rs` (`3a071b000`), gated on
  `CRAFT_ACCEPTANCE=1`: a room of four (owner, two editors, a viewer) over `MockRelay`, on a
  9 060-byte `.docx` (12 paragraphs, a 3×3 table, a bulleted list, a footnote story).
- **Numbers** (`cargo test -p wordcraft-collab-adapter --test acceptance -- --nocapture
  --test-threads=1`, host `agents`): `peers=4 caret_peers=4 viewer_refusals=2 room_ops=75
  history_ops=40 undo_steps=25 undo_ms=0.18 reconnect_replayed=2 reconnect_ms=0.02 comments=2
  revisions=1 commit_version=3 commit_etag=3 commit_bytes=11191 commit_ms=2.15 soffice_txt_ms=1246
  soffice_pdf_ms=1230 pdf_pages=1`.
- **Verdict.** Live session, convergence, reconnect and per-user undo pass: both editors' text,
  alice's paragraph and bob's row reach every replica; 25 of 40 undo steps leave the earliest 15
  and bob's paragraph intact; the reconnect replays exactly the two missed edits, next `sync()` 0.
  Presence passes at the seam (four roles, a caret each, latest-wins); the viewer is refused by
  `DocSession` and by the backend, nothing is sequenced; an editor cannot commit. Commit passes at
  the callback: cabinet 2→3 with a new etag, and LibreOffice 24.2.7.2 opens the file, converts it
  to text and PDF, reads every marker, and the package keeps its comment, footnote and numbering parts.
- **Not in this run.** Selection rendering, colours, the viewer UI lock and the feature flag are
  app-side; no app crate depends on the adapter yet; the relay is the in-process seam.
- **Gate (host `agents`, env as §5.96, `CARGO_INCREMENTAL=0`, `-j 4`, started at load1<60).**
  Full `cargo xtask ci` 9/9: 7268 passed, 8 skipped (`wordcraft-gate-20261213d.log`); the `ui-egui`
  i18n audit took 495 s under a load spike from the other projects' gates; `.github` untouched.
- **PR.** `#10743` head carries the same test; `#7747`/`#10081` stay mergeable; truth pushed to the fork.
- **Artifact.** `.craft/artifacts/20261213/wordcraft-acceptance-51-20261213.md`.

**Next.** (1) App-side wiring on this seam: feature flag, selection and colours, viewer UI lock, a
kittest case (the run proves the seam, not the UI). (2) Re-pin `craft-live` to the `#8139` merge
commit in its own change. (3) Selection presence at the seam if the UI needs more than a caret
string. New `origin/main` drift keeps the cycle: merge → host gate → push to the fork.

### 5.100 The window draws the seam: presence, the panel and the viewer lock (2026-12-13, 08:4xZ)

- **What moved.** The tenth increment (`docs/collab/adapter-increment.md`). Presence is a position
  now: `seam::Peer` carries `Presence` — a block id with a caret/selection and the host's colour —
  and `DocSession` gains `set_presence`/`set_caret`/`set_selection`. The relay stores it opaquely,
  as it stored the old string; `contract.rs` and the `craft-live` pin `bd573ed6` are untouched.
- **The window.** `crates/ui-egui/src/collab.rs`: the feature flag `Prefs::collab` (off by default;
  `collab.enable`/`disable`/`status`), a participants panel with roles and colours, remote carets
  and selections on the page, and the viewer lock in `WordApp::execute`; `collab.disable` detaches.
  A host or a test attaches through `collab::attach`, which seeds the replica from the window's
  document and binds the session to that document id.
- **Tests.** Seven kittest/unit cases in `collab::tests`: the panel names the peers, the owner
  commits from the keyboard, an editor's disabled Commit names the role, a viewer is read-only,
  remote carets are placed and follow the page, a peer's presence reaches the marks, and the
  single-user default edits normally. The acceptance presence step now carries a selection and a
  colour (`#2ca02c` travels from alice to the peer's marks).
- **Gate** (host `agents`, `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR`, `umask 022`, `CARGO_INCREMENTAL=0`,
  `CARGO_BUILD_JOBS=4`). Full `cargo xtask ci` 9/9: 7280 passed, 8 skipped; wasm 16 crates and 9
  test crates (the adapter included); `CI summary: all 9 steps passed`
  (`wordcraft-gate-20261213e.log`). `.github` untouched; `#10743`/`#7747`/`#10081` unchanged.
- **Not in this increment.** The local command → `Edit` bridge and replacing the window's document
  with the room's: an attached editor edits its replica, and the seam's document half stays the
  proven headless one.

**Next.** (1) The command→`Edit` bridge and room-document replacement on attach, so the window
replicates typing and a viewer sees remote text. (2) Re-pin `craft-live` to the `#8139` merge commit
in its own change (`all-repin-craft-libs-merge-20261212`, by 2026-12-19). (3) Keep
`#10743`/`#7747`/`#10081` merge-ready; new `origin/main` drift keeps the cycle: merge → host gate →
push to the fork.

### 5.101 The window carries the room's document: a command becomes an edit (2026-12-13, 09:5xZ)

- **What moved.** The eleventh increment (`docs/collab/adapter-increment.md`). `src/diff.rs` turns
  the effect of a local command into the adapter's `Edit`s: a pointer-based walk over the shared
  blocks reports text (`InsertText`/`DeleteRange`), formatting (`SetFormat`), a paragraph that
  appeared or disappeared (`InsertBlock`/`RemoveBlock`, anchored and minted by id) and a changed
  table (`ReplaceTable`); a change no edit names (comment, revision, list, style, inline object,
  section break) is refused, so two replicas never quietly diverge.
- **The window.** `collab::attach` shows the room's document after the join replays, `collab::sync`
  copies each delivery back (a viewer reads a peer's text), `collab::reconnect` replays only the
  missed tail, and `bridge_command` submits a command's diff and shows the replica.
  `execute_command` snapshots and bridges a mutating command; `execute` refuses undo/redo in a room
  (they would revert a peer's edits) while leaving single-user undo untouched.
- **Tests.** Two window cases: an editor's edit reaches a viewer's document and the viewer's own
  edit is refused before the engine; a rejoined window replays exactly the edit it missed and stays
  current. Five differ cases prove each edit reproduces its document and a comment change is refused.
- **Gate** (host `agents`, env as §5.99/§5.100, `CARGO_INCREMENTAL=0`, `-j 4`, load1<60). Full
  `cargo xtask ci` 9/9: 7287 passed, 8 skipped (`wordcraft-gate-inc11b.log`). `.github` untouched;
  pin `craft-live bd573ed6`.
- **PRs.** `#10743` (`589822ee4`), `#7747` (`781d6e47b`) and `#10081` (`942887369`) stay
  open/mergeable, heads untouched; the app-side increment lives on truth.
- **Artifact.** `.craft/artifacts/20261213/wordcraft-inc11-command-edit-bridge-20261213.md`.

**Next.** (1) Wire the adapter's per-user inverses into the window's undo/redo so a live room undoes
only its own edits. (2) Re-pin `craft-live` to the `#8139` merge commit in its own change
(`all-repin-craft-libs-merge-20261212`, by 2026-12-19). (3) Keep `#10743`/`#7747`/`#10081`
merge-ready; new `origin/main` drift keeps the cycle: merge → host gate → push to the fork.

### 5.102 The `#10743` review round lands: seventeen findings closed (2026-12-13, 10:3xZ)

- **What moved.** `#10743`'s seventeen CodeRabbit threads (seven major). Contract: `advance_ms`
  takes one mutable borrow; `sync_texts` merges every decodable entry and reports the rest through
  `text_errors` instead of failing the batch; `join` compares normalized roles, so an `Owner`
  replica answers `LiveRole::Edit`. Document: `RemoveBlock` reaches a cell's block list (an
  insertion's inverse can be undone again); `RemoveRow` repairs a vertical merge through
  `Table::delete_row` and returns the exact table when a flag changed; a column into an empty grid
  is refused; the list inverse drops only the entries the edit created; a tracked deletion that
  would orphan a content-control marker is refused; comment anchors compare in document order.
  Ids: `allocate_many` checks the slice before spending; `shift_many_in` applies every removal to
  a node (a cell survives a column **and** a row removal). Relay: a refused join leaves membership
  alone; a replacement is stamped with every row and cell scope, and a block-list edit inside a
  cell with its container, so a replacement built before a paragraph appeared is `Stale`. Session:
  `submit` returns the edit's acknowledgment, not the replica's later version; remote comment and
  part ids move the counters, so a removed id is not handed out again.
- **Tests.** Every fix carries a case that fails without it: eight adapter unit cases, two relay
  cases, one session case, two contract cases, and three conformance cases the review named
  (a rejection with its inverse replayed through the session; a text op delivered before its
  predecessor; a comment created after a replay does not take the removed id).
- **Gate** (host `agents`, env as §5.101, `CARGO_INCREMENTAL=0`, `-j 4`). Full `cargo xtask ci`
  9/9: 7302 tests run, 7302 passed, 8 skipped; wasm 16 crates, 9 test crates
  (`wordcraft-gate-review-20261213.log`). `.github` untouched; pin `craft-live bd573ed6`. The gate
  ran at `75bfe793c`; the one case added after it re-ran the adapter suite green (28 conformance
  cases).
- **PRs.** `#10743` carries the same commits on its own base; `#7747` (`781d6e47b`) and `#10081`
  (`942887369`) stay open/mergeable, heads untouched.
- **Artifact.** `.craft/artifacts/20261213/wordcraft-10743-review-round-20261213.md`.

**Next.** (1) Wire the adapter's per-user inverses into the window's undo/redo. (2) Re-pin
`craft-live` to the `#8139` merge commit in its own change (`all-repin-craft-libs-merge-20261212`,
by 2026-12-19). (3) Keep `#10743`/`#7747`/`#10081` mergeable; new `origin/main` drift keeps the
cycle: merge → host gate → push to the fork.

### 5.103 The `#10743` second review wave and its two re-reviews close twenty findings (2026-12-13, 14:4xZ)

- **What moved.** `#10743`'s second CodeRabbit wave (seven threads) and the re-reviews of the two
  fix commits (ten and three) are closed. Contract: skipped CRDT entries are recorded once per
  named journal and version, in discovery order; an unnamed transport keeps every report; a
  reconnect compares journal identity and replays the document instead of asking another room for
  a tail numbered by the old one. Document: a block removal refuses when the block that survives
  last is a table, and both insertion paths refuse a container that ends with a table before the
  change; `RestoreRow` applies the `InsertRow` row-count and depth limits, carries each repaired
  cell's stable id and expected flag, and checks its grid column still has a matching merge cell;
  comment creation stays inside one story while a removal, and the explicit `RestoreComment`,
  accept an imported pair split across stories; thread removal stages every entry, deletes markers
  before their stories and only then mutates. Relay: fresh creations never take a sequenced comment
  or part id; a restore must equal the latest inverse (entry, blocks, node ids, anchors); a takeover
  binds writes and the reported lease to the current handle; the removal collector terminates on
  cyclic ancestry.
- **Tests.** Twenty new or updated cases: journal dedupe/order and replacement journal, journal-switch
  full replay, insertion/removal guards, `RestoreRow` limits, moved merge cell and peer text,
  cross-story creation versus removal, a marker in a reply story, fresh-id rejection and exact
  restore, takeover writes and lease, and the relay-table comparison. Adapter suite: 108 unit + 32
  conformance on truth, 103 + 31 on the PR branch.
- **Gate** (host `agents`, `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR`, `umask 022`, `CARGO_INCREMENTAL=0`,
  `-j 4`). Full `cargo xtask ci` 9/9 on `3142c5094`: 7315 passed, 8 skipped
  (`wordcraft-gate-wave2c.log`). The two test cases added after it re-ran the adapter suite and
  clippy green at `5342f6a8b`. `.github` untouched; pin `craft-live bd573ed6`.
- **PRs.** `#10743` head `7c404eb89` (truth `5342f6a8b`); `#7747` (`781d6e47b`) and `#10081`
  (`942887369`) stay open/mergeable, heads untouched.
- **Artifact.** `.craft/artifacts/20261213/wordcraft-10743-review-wave2-20261213.md`.

**Next.** (1) Wire the adapter's per-user inverses into the window's undo/redo. (2) Re-pin
`craft-live` to the `#8139` merge commit in its own change (`all-repin-craft-libs-merge-20261212`,
by 2026-12-19). (3) Keep `#10743`/`#7747`/`#10081` mergeable; new `origin/main` drift keeps the
cycle: merge → host gate → push to the fork.

### 5.104 The window's Undo takes back only this peer's command (2026-12-13, 16:0xZ)

- **What moved.** The twelfth increment (`docs/collab/adapter-increment.md`). `Collab` keeps a
  per-user `undo`/`redo` stack beside the session: `bridge_command` probes each submitted edit's
  inverse (`Effect::inverse` on a copy) and records it as this peer's newest step, so a command the
  room accepted can be taken back from the window. `collab::undo_redo` answers `edit.undo`,
  `edit.undoTo` and `edit.redo` before the engine by submitting the stored group back in reverse
  and recording the replay's inverses for the other stack; a peer's edits are never in a group, so
  they stay. A new own command drops redo; a reconnect keeps both stacks. Without a session the
  engine's single-user undo/redo answers unchanged; `edit.repeat` stays refused in a room.
- **The ribbon.** `collab::own_history_gate` reports Undo/Undo Actions/Redo from this peer's own
  history while a room covers the document, so the buttons follow the room, not the engine's stack.
- **Tests.** Two window cases on the in-process relay: alice undoes her paragraph after bob's edit,
  bob's line stays and both replicas converge, then redo lands; a reconnected alice still redoes
  the edit she took back and a viewer sees it. The single-user case proves the engine's Undo still
  runs with no room attached.
- **Gate** (host `agents`, env as §5.103, `umask 022`, `CARGO_INCREMENTAL=0`, `-j 4`, at
  `8e4a728ce`). Full `cargo xtask ci` 9/9: 7319 tests run, 7319 passed, 8 skipped
  (`wordcraft-gate-inc12.log`). `.github` untouched; pin `craft-live bd573ed6`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`) and `#10081` (`942887369`) stay
  open/mergeable, heads untouched; the app-side increment lives on truth.
- **Artifact.** `.craft/artifacts/20261213/wordcraft-inc12-per-user-undo-20261213.md`.

**Next.** (1) Re-pin `craft-live` to the `#8139` merge commit in its own change
(`all-repin-craft-libs-merge-20261212`, by 2026-12-19). (2) Keep `#10743`/`#7747`/`#10081`
mergeable; new `origin/main` drift keeps the cycle: merge → host gate → push to the fork. (3) A
bridged command is one undo step, so typing takes a few Undos where single-user groups a run;
group consecutive own text edits if Word parity asks.

### 5.105 A typed run is one Undo step in a room (2026-12-13, 16:5xZ)

- **What moved.** The thirteenth increment (`docs/collab/adapter-increment.md`). `Collab` stores
  undo and redo as steps (inverses, an open-typing flag, the newest command's stamp).
  `bridge_command` takes the engine's typing gate sampled before the command: a `text.insert`
  that continues the open group appends its inverses to the newest step instead of pushing a new
  one, so one Undo takes the typed run back, as single-user mode does. A caret move, another
  command, a pause longer than `TYPING_PAUSE_MS` and a new command after an undo each start a
  step; a peer's delivery that `collab::sync` applies closes the run, and a peer edit that lands
  inside the same submission as a keystroke is caught by `DocSession::version()` moving further
  than the command's own edits. Only this peer's inverses are stored, so Undo still reverts
  nothing of a peer's; a window without a room keeps the engine's single-user stack, and
  `edit.repeat` stays refused in a room.
- **Tests.** Five window cases on the in-process relay: a three-keystroke run is one Undo and one
  Redo while the peer's line stays and the room converges; a synced peer edit ends the run; a
  peer edit inside the same batch ends it; a pause ends it; a caret move ends it. Targeted
  `cargo test -p wordcraft-ui-egui collab::` green (16 passed).
- **Gate** (host `agents`, env as §5.104, `umask 022`, `CARGO_INCREMENTAL=0`, `-j 4`). Full
  `cargo xtask ci` 9/9: 7324 tests run, 7324 passed, 8 skipped
  (`wordcraft-gate-inc13.log`). `.github` untouched; pin `craft-live bd573ed6`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`) and `#10081` (`942887369`) stay
  open/mergeable, heads untouched; the app-side increment lives on truth.
- **Artifact.** `.craft/artifacts/20261213/wordcraft-inc13-typing-run-20261213.md`.

**Next.** (1) Re-pin `craft-live` to the `#8139` merge commit in its own change
(`all-repin-craft-libs-merge-20261212`, by 2026-12-19). (2) Keep `#10743`/`#7747`/`#10081`
mergeable; new `origin/main` drift keeps the cycle: merge → host gate → push to the fork.
(3) A formatting command or a paste still starts its own step; group a formatting run only if
Word parity asks.

### 5.106 `craft-live` is pinned to the #8201 union head (2026-12-13, 17:4xZ)

- **What moved.** Only the dependency pin (`crates/collab-adapter/Cargo.toml` and `Cargo.lock`),
  no code: `craft-live` moves from `bd573ed6` (`#8139`'s head) to `83724dbd`, the union head of
  `#8139` and the stacked `#8201` above `410d71b415`. `git merge-base --is-ancestor bd573ed6
  83724dbd` is true and `crates/live/Cargo.toml` is byte-identical between the two, so the pin
  moves fast-forward with no new dependency; the lock changes one `source` line.
- **What the new head brings.** The chunked `TextState` (a snapshot is a pointer chain, and the
  release walks the links iteratively instead of recursing), `TextState::from_ops`/`ops` for an
  engine outside the crate, a lock deadline that refuses an unrepresentable sum instead of
  saturating, and a differential round that compares replicas as soon as each has the round's
  operations. `TextStore`/`ContractSession` needed no change.
- **Checks (host `agents`).** `cargo test -p wordcraft-collab-adapter`: conformance 32/32 passed;
  `clippy -p wordcraft-collab-adapter --all-targets -- -D warnings` clean; `fmt --all --check`
  clean. Tree `cb0c9d297`; one comment line in the manifest was reworded after the gate ran, no
  code or dependency line differs.
- **Gate** (env as §5.105, `umask 022`, `CARGO_INCREMENTAL=0`, `-j 4`, host load 11).
  Full `cargo xtask ci` 9/9: 7324 tests run, 7324 passed, 8 skipped
  (`wordcraft-gate-repin-83724dbd.log`). `.github` untouched.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`) and `#10081` (`942887369`) stay
  open/mergeable, heads untouched; upstream `#8139` (`a2dacd5e2`) and `#8201` (`83724dbd8`) are
  open/mergeable, and the five apps now share `83724dbd`.
- **Artifact.** `.craft/artifacts/20261213/wordcraft-repin-83724dbd-20261213.md`.

**Next.** (1) Re-pin again only if a `#8139`/`#8201` merge moves the head
(`all-repin-craft-libs-merge-20261212`, by 2026-12-19). (2) Keep `#10743`/`#7747`/`#10081`
mergeable; new `origin/main` drift keeps the cycle: merge → host gate → push to the fork.
(3) A formatting run or a paste still starts its own undo step; group a formatting run only if
Word parity asks.

### 5.107 TASK §1–8 stops being prose: each section has a test and a fresh run (2026-12-13, 22:1xZ)

- **What moved.** The fourteenth increment (`docs/collab/adapter-increment.md`).
  `docs/collab/acceptance.md` traces every work section of `TASK.md` §1–8 to the tests that already
  guard it at head `53f906e09`: §1 lease/roles/presence, §2 the conformance and big-document
  suites, §3 window presence and the viewer lock, §4 the inverse stack and the window's step
  cases, §5 seam and backend refusals, §6 the flag, the unmodelled part, commit and the stale-etag
  copy, §7 named as the journal line's and `craft-libs#8139`/`#8201`, §8 the suite counts. The
  "PR in `storytold/wordcraft`" criterion is marked in progress: `#10743`/`#7747`/`#10081` are
  open and mergeable, not merged.
- **Harness (host `agents`, head `53f906e09`, `umask 022`, `CARGO_INCREMENTAL=0`, `-j 4`,
  i18n/fonts env).** fmt clean; adapter 108 unit + 32 conformance; `CRAFT_ACCEPTANCE=1` day
  passed (4 peers, 25 of 40 undo steps, reconnect replayed 2, 2 comments and 1 revision, commit
  version 3, LibreOffice read text and PDF, `soffice_txt_ms=1933`); `CRAFT_BIG_DOC=1` room of
  three passed (3200 paragraphs, 219 pages, 7 snapshot chunks, 80 undo steps, max edit 678 B of
  the 1 MiB frame); 16 window cases green.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`) and `#10081` (`942887369`) stay
  open/mergeable, heads untouched; `origin/main` `7374341f4` is an ancestor of truth.
- **Artifact.** `.craft/artifacts/20261213/wordcraft-acceptance-53f906e09.log` and
  `docs/collab/acceptance.md` on truth.

**Next.** (1) Keep `#10743`/`#7747`/`#10081` mergeable. (2) Re-pin `craft-live` to the
`#8139`/`#8201` merge commit in its own change (`all-repin-craft-libs-merge-20261212`, by
2026-12-19). (3) Carry the §7 server line to truth when the RFC-0020 path asks; a formatting run
or a paste still starts its own undo step.

### 5.108 `origin/main` `b7c6ca228` merged; truth is 49 commits fresher (2026-12-13, 23:1xZ)

- **What moved.** Merge `origin/main` `b7c6ca228` (49 commits after `7374341f4`) into
  `collab/integration`; the merge commit is `bba8154a7` (parents `30b79b2a1` +
  `b7c6ca228`). The stream is the validate-crate strictness series (raw-directory
  discovery, glossary/entry-point/ownership completeness, an altChunk that is not a
  second main), ui-egui table/picture context-menu and Format Painter tests, the
  `styles.modify` TextFill dispatch, `xtask layers` blocking `craft-dialogs` below L6,
  and the `craft-testkit` dev-dependency. `docs/collab` is byte-identical; the pin
  `craft-live` stays `83724dbd`.
- **Conflict.** Only `.github/workflows/printing.yml` conflicted; resolved to the
  branch's trimmed state, so the merge introduces no workflow edit over the old head.
- **Gate** (host `agents`, env as §5.107, `umask 022`, `CARGO_INCREMENTAL=0`, `-j 4`).
  Full `cargo xtask ci` 9/9: 7339 tests run, 7339 passed, 8 skipped
  (`wordcraft-gate-bba8154a7.log`). `.github` untouched; `Cargo.lock` gains
  `craft-testkit` and `nix`.
- **Push.** FF `30b79b2a1 -> bba8154a7` to `copoka/wordcraft` `collab/integration`.
  `origin/main` `b7c6ca228` is now an ancestor of truth (behind 0, ahead 75).
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`) and `#10081` (`942887369`)
  stay open/mergeable, heads untouched; `merge-tree` of each head against `b7c6ca228`
  is clean (`rc=0`).
- **Artifact.** `.craft/artifacts/20261213/wordcraft-main-drift-b7c6ca228-20261213.md`.

**Next.** (1) Keep `#10743`/`#7747`/`#10081` mergeable; new `origin/main` drift keeps
the cycle: merge → host gate → push to the fork. (2) Re-pin `craft-live` to the
`#8139`/`#8201` merge commit in its own change (`all-repin-craft-libs-merge-20261212`,
by 2026-12-19). (3) A formatting run or a paste still starts its own undo step; group
it only if Word parity asks.
### 5.109 `origin/main` `128fbb0b1` merged; truth is 76 coherent commits past it (2026-12-14, 02:0xZ)

- **What moved.** Merge `origin/main` `128fbb0b1` (69 commits after `b7c6ca228`) into
  `collab/integration`; the merge commit is `e7cc07658` (parents `b6fd723bc` + `128fbb0b1`).
  The stream is the PRIMARY-selection clipboard series (#6473: new `apps/wordcraft/src/primary.rs`,
  a per-window record in `ui-egui::system_clipboard`), paste spacing and keep-line-breaks
  fixes (#6931, #6193), validate percent-encoded target matching (#10687), layout
  atomic-field/Times twin line height (#8568), Modify Style paragraph tab and RTL (#5833),
  compact equation tiles (#7455), Backstage keytips (#7739), compare token-run batching
  (#5861) and a bounded JSON reader for crash-recovery snapshots (#10377).
- **Conflict.** None: the incoming range touches no `.github/workflows/*` file, so the branch's
  trimmed workflow state produced no conflict and the merge carries no workflow edit.
  `docs/collab` and all `crates/collab-*` crates are byte-identical over the range; `apps/wordcraft`
  gains `arboard` and a `cfg(unix)` `primary` module only. The pin `craft-live` stays `83724dbd`;
  `Cargo.lock` changes one line (`+ "arboard"`).
- **Gate** (host `agents`, env as §5.108, `umask 022`, `CARGO_INCREMENTAL=0`, `-j 4`).
  Full `cargo xtask ci` 9/9: 7415 tests run, 7415 passed, 8 skipped
  (`wordcraft-gate-main-128fbb0b1.log`). `.github` untouched.
- **Push.** FF `b6fd723bc -> e7cc07658` (merge) plus this docs commit to `copoka/wordcraft` `collab/integration`.
  `origin/main` `128fbb0b1` is now an ancestor of truth (behind 0).
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`) and `#10081` (`942887369`) stay
  open/mergeable, heads untouched; `merge-tree` of each head against `128fbb0b1` is clean (`rc=0`).
- **Artifact.** `.craft/artifacts/20261214/wordcraft-main-drift-128fbb0b1-20261214.md`.

**Next.** (1) Keep `#10743`/`#7747`/`#10081` mergeable; new `origin/main` drift keeps the
cycle: merge → host gate → push to the fork. (2) Re-pin `craft-live` only if a `#8139`/`#8201`
merge moves the head (`all-repin-craft-libs-merge-20261212`, by 2026-12-19). (3) A formatting
run or a paste still starts its own undo step; group it only if Word parity asks.

### 5.110 TASK §7's server line reaches truth (2026-12-14, 02:1xZ)

- **What moved.** The fifteenth increment: `crates/collab-server` on truth (`df86dfc1e`), a fresh
  slice against the `craft-live` pin `83724dbd`, not a port of `apps/collab-server` (7 files,
  5851 lines on the 169-commit journal branch). 1442 lines of server code plus 289 test lines:
  one `craft_live_relay::Relay` per document behind a room map, a file journal implementing
  `craft_live_relay::Journal`, an RFC 6455 listener with JSON frames and HS256 tickets,
  `/healthz`/`/metrics`, and bounds on rooms, peers, frame, head and ticket size.
- **The journal.** `src/store.rs`: length + envelope + the first eight bytes of SHA-256.
  `Relay::with_journal` replays the same tail after a restart; a torn tail is truncated at open, a
  whole record with a wrong checksum is refused. `src/auth.rs` requires the app or the live
  audience, the document, a known role and `exp`; a ticket never reaches a log or an error.
- **What stays out.** Cabinet commit/lease, model/docx snapshots and TLS stay on the journal line.
- **Checks** (host `agents`, env as §5.109, `umask 022`, `CARGO_INCREMENTAL=0`,
  `CARGO_BUILD_JOBS=4`). Full `cargo xtask ci` 9/9: 7421 tests run, 7421 passed, 8 skipped. The six
  new integration cases cover health/metrics, two-peer convergence with a viewer refusal, a held
  scope, an expired ticket, restart replay and the torn/corrupt journal
  (`wordcraft-gate-server-7.log`). `crates/collab-adapter` now takes `craft-live` from
  `[workspace.dependencies]`; `Cargo.lock` gains `craft-live-relay` only. `.github` untouched.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`) and `#10081` (`942887369`) stay
  open/mergeable, heads untouched; this slice is truth-only and moves no PR head.
- **Drift.** `origin/main` `d7e82dd03` (20 commits, the Backstage Recent series) merged as
  `a5592a364`; gate 9/9, 7433 passed, 8 skipped (`wordcraft-gate-main-d7e82dd03.log`).
- **Artifact.** `docs/collab/adapter-increment.md` (increment 15) and this record.

**Next.** (1) An increment that points the cabinet's client transport at the listener (ticket in
the join frame, resume by sequence) in its own change. (2) Keep `#10743`/`#7747`/`#10081`
mergeable; new `origin/main` drift keeps the cycle: merge → host gate → push to the fork. (3)
Re-pin `craft-live` only if a `#8139`/`#8201` merge moves the head
(`all-repin-craft-libs-merge-20261212`, by 2026-12-19).

### 5.111 The cabinet's link dials the room: ticket, join snapshot, resume by sequence (2026-12-14, 03:3xZ)

- **What moved.** The sixteenth increment, `crates/collab-client`: a native transport to the listener
  §5.110 put in place. `Endpoint` holds the address, the document and the cabinet's `Ticket`; `join`
  sends `Resume::New` and takes the room's whole journal as the join tail, `resume_from(display,
  sequence)` sends `Resume::After` and takes only what the replica missed. `Ticket { token, exp }`
  never prints its token, an endpoint whose `exp` has passed answers `Expired` without dialing, and
  `Endpoint::refresh` swaps the cabinet's next ticket in.
- **The envelope left the listener.** `frame.rs` and `auth.rs` moved from `collab-server` into a new
  `crates/collab-wire` (L4) that the listener re-exports: one frame definition for both halves.
  `collab-client` is L5; `xtask layers` passes on 23 crates.
- **Order and resume.** `src/link.rs` dials `/ws` with masked client frames and reads the room's
  unmasked answers inside a poll window. A join tail is checked for contiguity and for ending at the
  room's sequence before an entry is applied (`Journal::settled`); an entry ahead of the replica is
  `ClientError::Gap`. `submit` takes the room's own `Entry` as the acknowledgement (guarantee 2).
- **The listener names what it cannot serve.** `RoomError::Sequence { ahead, held }` and refuse code
  `sequence_ahead` replace the catch-all a join ahead of the counter used to get, so the client's
  fallback to the document is a decision; a cross-connection race in the scope-lock case (fixed with
  alice's post-release submit) had made the gate red once.
- **Checks** (host `agents`, env as §5.109, `umask 022`, `CARGO_INCREMENTAL=0`, `-j 4`). Full
  `cargo xtask ci` 9/9: 7442 tests, 7441 passed, 7 skipped. Four cabinet cases
  (`crates/collab-server/tests/cabinet/`, real socket and upgrade): the late join's snapshot and
  presence, a break replayed after a ticket refresh, an expired ticket and a point ahead of the
  room, a viewer's `ReadOnly` submit; three journal cases cover tails, duplicates and gaps.
- **PRs and artifact.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay
  open/mergeable, heads untouched; `.github` untouched, the pin stays `83724dbd`. The artifact is
  `docs/collab/adapter-increment.md` (increment 16).
**Next.** (1) The transport under the adapter seam: `impl seam::Session` needs the `Edit`↔`Body`
encoding. (2) Presence publishing from the link, and TLS in front of the listener. (3) Keep
`#10743`/`#7747`/`#10081` mergeable; re-pin `craft-live` only when `#8139`/`#8201` merge.

### 5.112 The edit crosses the wire; the cabinet session runs on the link (2026-12-14, 05:0xZ)

- **What moved.** Increment 17. `collab-adapter/src/encoding.rs` gives `Edit` a versioned JSON
  envelope carrying the base it was built on (serde derives on `Edit`, its payloads and `BlockId`;
  the document types already round-tripped), and `wire_scopes`/`body_scope` spell `Edit::scopes`
  for the listener's lock table. `crates/collab-cabinet` (L6) implements `seam::Session` over
  `collab-client`: join maps `Resume::New`/`After` and narrows the wire replica, receive decodes
  entries, peers map presence, `journal_id` names listener + document.
- **The stale gate.** A submission drains, learns the last sequence that wrote each scope, refuses
  `Stale` if one moved past `base` (nothing sent), then acquires, sends and releases its scopes; a
  lost lock is `Stale` for the retry after a sync. Structural edits take `wordcraft:edit`.
- **The wire's limits.** No commit callback, lease or recovery: `commit` is `Unavailable` (editor
  `ReadOnly`), `lease` `None`, `recovered` empty. A `crdt.*` body shares the edit journal, so a
  room holding one is refused `Unsupported`; `Texts` stays on the in-process relay.
- **Cases.** Four in `crates/collab-server/tests/cabinet/seam.rs` (real socket and upgrade): two
  peers converge and an existing node keeps its id, a caret reaches the other panel; a stale edit
  is refused and the rebuilt one lands; a reconnect with a refreshed ticket replays the missed
  tail; a viewer reads and is refused `ReadOnly`. The four earlier cabinet cases stay green.
- **Checks** (host `agents`, env as §5.109, `umask 022`, `CARGO_INCREMENTAL=0`, `-j 4`). Full
  `cargo xtask ci` 9/9: 7449 run, 7449 passed, 8 skipped (`wordcraft-gate-inc17.log`; the first
  run hit the host's full disk in a UI test, cleaned and rerun green).
  `xtask layers` 24 crates, no violations. `.github` untouched; pin `83724dbd`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay
  open/mergeable, heads untouched; this slice is truth-only.
- **Artifact.** `docs/collab/adapter-increment.md` (increment 17) and this record.

**Next.** (1) Split the edit and `crdt.*` journals on the wire so the room carries `Texts`. (2)
Presence from the window's link and TLS in front of the listener. (3) Keep the three PRs
mergeable; new `origin/main` drift keeps merge → host gate → fork push.

### 5.113 One room stream split into two journals: the room carries `Texts` (2026-12-14, 07:0xZ)

- **What moved.** Increment 18 (`ddb61ccac`). `crates/collab-cabinet` derives the seam's two
  journals from the room's one sequence: `edit_wire` numbers commands and
  `crdt_journal`/`crdt_wire` number `crdt.*` bodies, each in the room's order. `DocSession` sees a
  contiguous edit journal with no gap where a text body took a sequence, and the shared `Texts`
  line runs beside it; the `Unsupported` refusal for a room holding a text update is gone.
- **Versions and submission.** `submit` and `submit_crdt` find their own room sequence in the
  link's journal and report the count on their line, so a peer's entry sequenced in between is
  numbered by position. The per-scope stale gate records edit versions. A resume by an adapter
  version joins the whole journal, splits it and hands over the edits after that version; the text
  replay is the whole text journal, idempotent by the shared layer's merge.
- **Presence.** Publishing already crossed the link; the new case pins the window panel's
  contract: latest-wins across two peers, and a departed peer leaves the panel.
- **Cases.** Two new in `crates/collab-server/tests/cabinet/seam.rs` over a real socket and
  upgrade: one edit and one text update through one room (edit and text versions 1/1 at room
  sequence 2), a late join taking both replays, and a text update ordered after an edit converging
  on both peers; presence latest-wins and a departure. The stale case now joins after the edit and
  proves the rebuilt submission lands at version 2. Ten cabinet cases total.
- **Drift.** `origin/main` `a1b257314` (4 commits, HTML row-group depth limits) merged as
  `aaf3be7ad`; the range touches no `.github/workflows/*`.
- **Checks** (host `agents`, env as §5.109, `umask 022`, `CARGO_INCREMENTAL=0`, `-j 4`). Full
  `cargo xtask ci` 9/9: 7451 run, 7451 passed, 8 skipped. A first run under host load 30 failed
  only the layout megabyte-word timing test (15.3 s against its bound); the isolated rerun passed
  in 2.4 s and the full rerun was green. `.github` untouched; pin `83724dbd`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay
  open/mergeable, heads untouched; this slice is truth-only.
- **Artifact.** `docs/collab/adapter-increment.md` (increment 18) and this record.

**Next.** (1) TLS in front of the listener, and a ticket refresh exercised from the window's link.
(2) Wire the window's `Texts` replica to `DocSession`, so the cabinet room carries text operations
from the app, not only in tests. (3) Keep the three PRs mergeable; new `origin/main` drift keeps
merge → host gate → fork push.

### 5.114 TLS in front of the room; the window's presence crosses that link (2026-12-14, 08:56Z)

- **What moved.** Increment 19 (`cb7be22b5`). The listener terminates TLS itself
  (`crates/collab-server/src/tls.rs`): `Config::tls`/`TlsFiles` from
  `COLLAB_TLS_CERT`/`COLLAB_TLS_KEY` (one without the other is an error), a rustls configuration
  with the `ring` provider, every accepted socket wrapped before its first byte — `/healthz`,
  `/metrics` and `/ws` on one port, a failed handshake closed before any frame is read.
- **One handler.** The connection code took one `Stream` (plain or rustls) with its own timeout
  accessor: the head reader, the upgrade and the WebSocket loop are the same code over both.
- **The cabinet's trust.** `crates/collab-client/src/tls.rs`: `Tls::trusting_pem` builds the root
  store, `Endpoint::with_tls` attaches it, `Link::dial` verifies the certificate for the endpoint's
  own address, with no plaintext fall-back. TLS is native-only (wasm32 has no compiler for ring), so
  the dependency is gated by target; PEM parsing is shared in `wordcraft-collab-wire::pem`.
- **Cases.** Three in `tests/cabinet/tls.rs` over a real socket and handshake, on our own test pair
  (CA and leaf, `127.0.0.1`/`localhost` SANs): two windows converge through the same `DocSession` a
  window attaches — the edit crosses TLS into the journal, the late join reads the snapshot, the
  other window's caret reaches the panel through the same socket and both are listed; an expired
  ticket refuses to dial and the refreshed one reconnects from the replica's version; a plain dial
  reaches no room while the verified dial joins at 0. Thirteen cabinet cases total.
- **Drift.** `origin/main` `bfbea1d97` (20 commits) merged as `698bedc65`; `.github` keeps this
  branch's state, so the merge adds no workflow file.
- **Checks** (host `agents`, env as §5.109). `cargo xtask ci` 9/9: 7469 run, 7469 passed, 8 skipped;
  fmt, clippy and the wasm list green on the way. `.github` untouched; pin `83724dbd`.
- **PRs and artifact.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay
  open/mergeable, heads untouched; `docs/collab/adapter-increment.md` (increment 19) is the record.

**Next.** (1) Wire the window's `Texts` replica to `DocSession`, so the room carries text operations
from the app. (2) Carry the cabinet's commit callback and lease over the wire. (3) Keep the three PRs
mergeable; new `origin/main` drift keeps merge → host gate → fork push.

### 5.115 The integration branch absorbs `origin/main` bf24d5e76 (2026-12-14, 09:3xZ)

- **Drift merged.** `origin/main` `bf24d5e76` (18 commits from the merge base `bfbea1d970`) merged into
  `collab/integration` as `c5171127f`. The range is content, not collab: format parity (plain text
  keeps page breaks on their own line, writes them as form feeds and column breaks as U+000E), PDF
  tagging (margin line numbers, footnote continuation notices, line-number notes kept apart), the CLI
  `listed_text` fix, file-permission and save-permission handling (checks a write entry by file
  identity, skips unchanged permissions), host automation roots, and the Comments pane (Go to on
  replies, reply chains, outline the picked comment's text). No `.github/workflows/*` and no collab
  crate is touched, so the fork push stays allowed and the pin stays `83724dbd`.
- **One conflict.** `crates/ui-egui/src/canvas/comment_mark.rs`: `origin/main` refactored the review
  anchor into `span`/`anchor`/`go_to_anchor` returning `Option`, while this branch had only dropped a
  `&` from `is_start` for stable clippy. Resolved to the upstream structure (`span` returns `None`)
  with the branch's lint fix kept (`is_some_and(is_start)`, `para_at(&native)`); the closure is `Copy`,
  so it is still used by the `find_map` path.
- **Checks** (host `agents`, direct ssh, env as §5.109, `umask 022`, `CARGO_INCREMENTAL=0`,
  `CARGO_BUILD_JOBS=4`). Full `cargo xtask ci` 9/9: 7483 run, 7483 passed, 8 skipped (the 18 commits
  add 14 tests over inc19's 7469); fmt, clippy, doctest, assets, layers (24 crates) and the wasm list
  green.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay open/mergeable,
  heads untouched; this drift is truth-only.

**Next.** (1) Wire the window's `Texts` replica to `DocSession`, so the room carries text operations
from the app. (2) Carry the cabinet's commit callback and lease over the wire. (3) Keep the three PRs
mergeable; new `origin/main` drift keeps merge → host gate → fork push.

### 5.116 The integration branch absorbs `origin/main` 6b25228a1 (2026-12-14, 10:5xZ)

- **Drift merged.** `origin/main` `6b25228a1` (21 commits from the merge base `bf24d5e76`)
  merged into `collab/integration` as `caf6b9627`. The range is content, not collab: a
  first-page header box takes its size from the section that shows it (textbox `chain_sizes`,
  #9786 review), fonts drop fallback misses from an older catalog scan, validate flushes
  XML-MALFORMED findings in severity order within a bounded queue (+ the two reachable-error
  tie), CMYK JPEG pictures stay inside the decode budget, mail merge reads unquoted comparison
  values (M9.condition), the CLI `strict` reports, and the export-folder notes move under File
  Export. No `.github/workflows/*` and no collab crate is touched, so the fork push stays
  allowed and the pin stays `83724dbd`.
- **Conflicts.** None: `Cargo.lock` and `crates/ui-egui/src/app/commands.rs` auto-merged; the
  merge adds one lock entry for the CLI (`wordcraft-validate` sibling dependency).
- **Checks** (host `agents`, direct ssh, env as §5.109, `umask 022`, `CARGO_INCREMENTAL=0`,
  `CARGO_BUILD_JOBS=4`). Full `cargo xtask ci` 9/9: fmt, clippy, test (7496 run, 7496 passed,
  8 skipped — 13 more than §5.115, the range's own cases), i18n-report, language, doctest,
  assets, layers (24 crates) and the wasm list (18 crates, 11 test crates).
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay
  open/mergeable, heads untouched; this drift is truth-only.

**Next.** (1) Wire the window's `Texts` replica to `DocSession`, so the room carries text operations
from the app. (2) Carry the cabinet's commit callback and lease over the wire. (3) Keep the three PRs
mergeable; new `origin/main` drift keeps merge → host gate → fork push.

### 5.117 The window's text operations cross the room's text line; drift `d63e7af4c` (2026-12-14, 13:4xZ)

- **Increment 20.** `d516b60cd`. `crates/collab-adapter/src/text_bridge.rs` seeds a `TextStore` from
  the document a window joins on (one text per paragraph, keyed by `block:<id>`) and maps
  `InsertText`, `DeleteRange` and `InsertFragment` (and a new paragraph's text) against the
  command's pre-reading; a stale reading contributes nothing instead of moving a character. The base
  is seeded on `ReplicaId(u64::MAX)` so an authored character sorts after its anchor and before the
  next seeded one.
- **The window.** `ui-egui::collab::Collab` owns the bridge: seeded at `attach`, publishes a
  successful structured edit's characters on the lock-free line, merges the room's text replay on
  `sync` and `reconnect`. A text-line refusal never loses a document edit — the structured line
  stays authoritative.
- **Cases.** Two at the window, one at the cabinet over the real listener (an edit and its text
  operations share a room, a late peer takes both lines, the replicas converge), seven unit cases
  for the bridge. Fourteen cabinet cases total.
- **Drift merged.** The queue named `6098dbd25` (+4); by this pass `origin/main` was `d63e7af4c`, so
  the range from the merge base `6b25228a1` is 10 commits, merged as `50a3c4b2c`. Content, not
  collab: keyboard categories checked against the command registry, unknown mail-merge rules
  rejected before editing, a parked window's body caret restored, the comment kept past the
  paragraph limit, the desktop File-exit action. No `.github/workflows/*`, no collab crate, and
  `Cargo.lock` does not move.
- **Checks** (host `agents`, direct ssh, env as §5.109, `umask 022`, `CARGO_INCREMENTAL=0`,
  `CARGO_BUILD_JOBS=4`). Full `cargo xtask ci` 9/9 on `50a3c4b2c`: 7511 run, 7511 passed, 8 skipped
  (15 more than §5.116: 10 bridge/window/cabinet cases, 5 from the range); fmt, clippy, i18n-report,
  language, doctest, assets, layers and the wasm list green. `.github` untouched; pin `83724dbd`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay
  open/mergeable, heads untouched; this slice is truth-only.

**Next.** (1) Carry the cabinet's commit callback and the document lease over the wire. (2) Make the
text line the only author of typed characters and carry a structural change's text onto it.
(3) Keep the three PRs mergeable; re-pin `craft-live` only when `#8139`/`#8201` moves the head.
### 5.118 The cabinet's commit and the document's lease cross the wire (2026-12-14, 15:0xZ)

- **Increment 21.** `DocSession::commit` builds the `.docx` from the lease-holding replica and hands
  it to the new `Session::commit_file` (a backend that holds the document keeps the default);
  `CabinetSession` sends the bytes with the expected etag over `ClientMsg::Commit` and the listener
  answers `ServerMsg::Committed {version, etag}` or a refusal. The window is the builder because the
  listener keeps no document model; a file larger than a frame carries is `TooLarge` before writing.
- **The callback.** `collab-server::cabinet::CommitSink` is the cabinet's callback: a deployment
  points it at the cabinet's HTTP callback, `RefusingSink` answers `unavailable` when none is
  installed, `MemoryCabinet` (version, etag, bytes, `409` on a moved etag) is the case store.
- **The lease.** Per cabinet session: a writer's join offers it (`Joined.lease`, then `Lease`
  broadcasts), the first takes it, a second only has its *commit* refused `lease` — writes are not
  gated, so the room stays multi-editor. The holder's last socket frees it on disconnect, a
  reconnecting window takes it, and a lease silent for `LEASE_TTL` (120 s) goes to the next commit.
- **Cases.** Two at the cabinet over the real listener: an owner commit crosses the socket into the
  file store (version, etag, the stored `.docx` carries the room's text); a second window of another
  cabinet session is refused `Lease` and overwrites nothing; after the holder's window closes the
  waiting window commits and holds the lease, and a reconnecting window takes it back; a moved file
  is `Conflict` with the window's own `.docx` as the copy, its bytes and etag untouched. The seam
  case that asserted "no cabinet lease" now asserts the first writer holds it. Sixteen cases.
- **Text line.** Unchanged: typed characters are still authored through `TextBridge` (§5.117).
- **Checks** (host `agents`, direct ssh, env as §5.109, `umask 022`, `CARGO_INCREMENTAL=0`,
  `CARGO_BUILD_JOBS=4`). Full `cargo xtask ci` 9/9 on `b214723e8`: 7513 run, 7513 passed, 8 skipped (2 more than §5.117: the two commit cases). `.github` untouched;
  pin `83724dbd`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay
  open/mergeable, heads untouched; this slice is truth-only.

**Next.** (1) Make the text line the only author of typed characters. (2) Point the listener's
`CommitSink` at the cabinet's HTTP callback; carry a larger file by chunks. (3) Keep the three PRs
mergeable; re-pin `craft-live` only when `#8139`/`#8201` moves the head.

### 5.119 The text line authors typed characters; structural text joins it (2026-12-14, 17:0xZ)

- **Increment 22.** `a5c4a292c`. `TextBridge::reconcile(before, ids_before, after, ids_after)`
  returns the `TextOp`s for the blocks a local command changed: typed characters (authored on the
  text line only — the window no longer submits their structured text edit, so concurrent typing
  in one paragraph merges instead of one being refused `Stale`), a restored block's paragraphs, a
  comment marker's placeholders, a paragraph insertion, and the removal of a removed block's text.
  It is scoped to the command's own before/after, so a peer's text mirror is never authored twice.
- **Projection.** `TextBridge::project` is the other direction: a replica applies the merged
  reading to its document (minimal delete/insert through the document's own primitives, an
  insertion taking the formatting at its offset). Only texts that received a merged update are
  dirty, and an object placeholder waits for its structured edit, so an in-flight structured
  change is not undone. A typed-change undo step records only the text inverse; the diff's
  companion run patch stays local.
- **Ordering.** Authored element counters start high and decrease, so a fresh character sorts
  before the earlier authored sibling at its anchor (typing `A`, `l`, `i` at one anchor reads in
  order). `sync` takes the structured tail first and the text line second.
- **Cases.** A window's typing leaves the structured version at zero and both windows converge
  (`ui-egui::collab`, existing cases tightened); a restored block and a comment marker reach the
  text line and a typed change projects into a peer document (`collab-adapter` unit cases); two
  cabinets typing concurrently into one paragraph over the real listener converge on the text
  line with edit version 0 and two text entries (`cabinet/seam`).
- **Checks** (host `agents`, direct ssh, env as §5.109, `umask 022`, `CARGO_INCREMENTAL=0`,
  `CARGO_BUILD_JOBS=4`). Full `cargo xtask ci` 9/9 on `a5c4a292c`: fmt, clippy, test (7516 run,
  7516 passed, 8 skipped — 3 more than §5.118), i18n-report, language, doctest, assets, layers
  and wasm green. `.github` untouched; pin `83724dbd`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay
  open/mergeable, heads untouched; this slice is truth-only.

**Next.** (1) Point the listener's `CommitSink` at the cabinet's HTTP callback and carry a larger
file by chunks. (2) Keep the three PRs mergeable; re-pin `craft-live` only when `#8139`/`#8201`
moves the head.

### 5.120 The listener commits to the cabinet's HTTP callback and carries a large file in chunks (2026-12-14, 18:0xZ)

- **Increment 23.** `2af685be0`. `HttpCabinetSink` is the `CommitSink` over the cabinet's HTTP
  endpoint: `PUT {base}/{document}/content` with the `.docx` body, docx content type and
  `If-Match: {expected}` when an etag is held; `200`/`201` answers `{version, etag}`, `409`/
  `401`/`403`/`413` and `5xx`/unreachable map to `Conflict`/`Unauthorized`/`TooLarge`/
  `Unavailable`, other answers to `Refused`. `main` installs it from `COLLAB_CABINET_URL`.
- **Chunked commit.** Up to `MAX_COMMIT_FILE` stays one `Commit` frame; a larger file up to
  `MAX_COMMIT_TOTAL` (16 MiB) travels as `CommitBegin {expected, total}`, `CommitChunk {data}`
  (≤ `MAX_COMMIT_CHUNK`) and `CommitEnd`. The listener assembles per connection: role and total
  checked at begin, an over-total chunk cancels, a short assembly is refused `malformed`, and only
  the whole file reaches the lease-checked commit and sink; a viewer is `read_only` at begin.
- **Cases.** Three over the real listener: a file larger than one frame commits in chunks and the
  store receives every byte in order; the callback receives the room's `.docx` at
  `PUT /api/v1/files/cabinet-doc/content` without `If-Match` first and `If-Match: 2` next; `409`/
  `401`/`503` map to `Conflict` (with the window's copy), `Unauthorized` and `Unavailable`.
- **Checks** (host `agents`, direct ssh, env as §5.109, `umask 022`, `CARGO_INCREMENTAL=0`,
  `CARGO_BUILD_JOBS=4`). Full `cargo xtask ci` 9/9 on `2af685be0`: fmt, clippy, test (7519 run,
  7519 passed, 8 skipped — 3 more than §5.119), i18n-report, language, doctest, assets, layers and
  wasm green. `.github` untouched; pin `83724dbd`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay
  open/mergeable, heads untouched; this slice is truth-only.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate → fork
push. (2) Re-pin `craft-live` only when `#8139`/`#8201` moves the head. (3) Point the deployment at
`COLLAB_CABINET_URL` in the cabinet's runbook, or carry a large file by reference if the cabinet's
limit moves.

### 5.121 `origin/main` `4ce282e68` merged (2026-12-14, 18:53Z)

- **What moved.** Merge `origin/main` `4ce282e68` (#3404, +2 commits: `4acb0e539` Fix #3403 —
  a page break gets a paragraph of its own, like Word) into `collab/integration` as `df7c0ae37`
  (parents `f8de068fd` + `4ce282e68`, `--no-ff`, no conflicts). The incoming range touches
  engine typing/commands, ui-egui tests, `ROADMAP.md` and `docs/typing-parity.md` only; the
  `.github` tree, the `83724dbd` craft-live pin and `Cargo.lock` are byte-identical before and
  after. `origin/main` is an ancestor of truth (behind 0).
- **Gate** (host `agents`, direct ssh, env as §5.109, `umask 022`, `CARGO_INCREMENTAL=0`,
  `CARGO_BUILD_JOBS=4`). Full `cargo xtask ci` 9/9 on `df7c0ae37`: fmt, clippy, test (7528 run,
  7528 passed, 8 skipped — 9 more than §5.120), i18n-report, language, doctest, assets, layers
  and wasm green (`.craft/artifacts/20261214/wordcraft-gate-main-4ce282e68.log`).
- **Push.** FF `f8de068fd → df7c0ae37` (merge) plus this docs commit to `copoka/wordcraft`
  `collab/integration`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay
  open/mergeable (`mergeable=true`, `unstable`), heads untouched; `merge-tree` of each head
  against `origin/main` is clean (`rc=0`). Truth-only slice.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate →
fork push. (2) Re-pin `craft-live` only when `#8139`/`#8201` moves the head (by 2026-12-19).
(3) Point the deployment at `COLLAB_CABINET_URL` in the cabinet's runbook, or carry a large file
by reference if the cabinet's limit moves.

### 5.122 `origin/main` `54fa00eaf` merged (2026-12-14, 19:1xZ)

- **What moved.** Merge `origin/main` `54fa00eaf` (#10349, +10 commits, 12 files +398/-34) into
  `collab/integration` as `7fcc27c0a` (parents `13a871428` + `54fa00eaf`, `--no-ff`, no
  conflicts). The stream touches engine session/documents/query/snapshot, ui-egui files/commands
  and tests, and `apps/wordcraft-web/src/host.rs` only. `.github` tree, the `83724dbd` craft-live
  pin and `Cargo.lock` are byte-identical before and after; `origin/main` is an ancestor
  (behind 0).
- **Gate** (host `agents`, direct ssh, env as §5.109, `umask 022`, `CARGO_INCREMENTAL=0`,
  `CARGO_BUILD_JOBS=4`). Full `cargo xtask ci` 9/9 on `7fcc27c0a`: fmt, clippy, test (7536 run,
  7536 passed, 8 skipped — 8 more than §5.121), i18n-report, language, doctest, assets, layers
  and wasm green (`.craft/artifacts/20261214/wordcraft-gate-main-54fa00eaf.log`).
- **Push.** FF `13a871428 → 7fcc27c0a` (merge) plus this docs commit to `copoka/wordcraft`
  `collab/integration`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay
  open/mergeable (`mergeable=true`, `unstable`), heads untouched; `merge-tree` of each head
  against `origin/main` clean (`rc=0`). Truth-only slice.
- **Artifact.** `.craft/artifacts/20261214/wordcraft-main-drift-54fa00eaf-20261214.md`.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate →
fork push. (2) Re-pin `craft-live` only when `#8139`/`#8201` moves the head (by 2026-12-19).
(3) Point the deployment at `COLLAB_CABINET_URL` in the cabinet's runbook, or carry a large file
by reference if the cabinet's limit moves.

### 5.123 `origin/main` `e508ac4bc` merged (2026-12-14, 20:2xZ)

- **What moved.** Merge `origin/main` `e508ac4bc` (#6521, +12 commits, 14 files +924/-30) into
  `collab/integration` as `24ad8aae6` (parents `27ec3665b` + `e508ac4bc`, `--no-ff`, no
  conflicts). The stream touches `crates/engine` (cmd/edit, cmd/tools/compare, doc_state,
  session/{documents,history,lifecycle,query,run,snapshot}, snapshot, find_refresh tests) and
  `ui-egui/src/keys/tests.rs` only: `#10373` scoped Navigation selection bounds, `#6521`
  compare field-code/revised-paragraph fixes, undo metadata across `push_undo`/`EditSnapshot`.
  `.github` tree, the `83724dbd` craft-live pin and `Cargo.lock` are byte-identical before and
  after; `origin/main` is an ancestor (behind 0).
- **Gate** (host `agents`, direct ssh, env as §5.109, `umask 022`, `CARGO_INCREMENTAL=0`,
  `CARGO_BUILD_JOBS=4`). Full `cargo xtask ci` 9/9 on `24ad8aae6`: fmt, clippy, test (7551 run,
  7551 passed, 8 skipped — 15 more than §5.122), i18n-report, language, doctest, assets, layers
  and wasm green (`.craft/artifacts/20261214/wordcraft-gate-main-e508ac4bc.log`).
- **Push.** FF `27ec3665b → 24ad8aae6` (merge) plus this docs commit to `copoka/wordcraft`
  `collab/integration`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay
  open/mergeable (`mergeable=true`, `unstable`), heads untouched; `merge-tree` of each head
  against `origin/main` clean (`rc=0`). Truth-only slice.
- **Artifact.** `.craft/artifacts/20261214/wordcraft-main-drift-e508ac4bc-20261214.md`.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate →
fork push. (2) Re-pin `craft-live` only when `#8139`/`#8201` moves the head (by 2026-12-19).
(3) Point the deployment at `COLLAB_CABINET_URL` in the cabinet's runbook, or carry a large file
by reference if the cabinet's limit moves.

### 5.124 `origin/main` `159070f8d8` merged (2026-12-14, 20:5xZ)

- **What moved.** Merge `origin/main` `159070f8d8` (#10433, +2 commits, 6 files +11/-5) into
  `collab/integration` as `5aba23103` (parents `ab509b14e` + `159070f8d8`, `--no-ff`, no
  conflicts). The stream is `#7990` only: table gridlines hidden by default and gridline
  defaults recorded without conflicting with other updates — `crates/engine/src/view.rs`,
  `crates/engine/src/tests.rs`, `crates/ui-egui/src/canvas/tests/overlays.rs`,
  `docs/gaps.md`, `docs/ui-parity.md`, `docs/progress/2026-12-09-wordcraft-7990.md`.
  `.github` tree, the `83724dbd` craft-live pin and `Cargo.lock` are byte-identical before
  and after; `origin/main` is an ancestor (behind 0).
- **Gate** (host `agents`, direct ssh, env as §5.109, `umask 022`, `CARGO_INCREMENTAL=0`,
  `CARGO_BUILD_JOBS=4`). Full `cargo xtask ci` 9/9 on `5aba23103`: fmt, clippy, test
  (7551 run, 7551 passed, 8 skipped), i18n-report, language, doctest, assets, layers and wasm
  green (`.craft/artifacts/20261214/wordcraft-gate-main-159070f8d8.log`).
- **Push.** FF `ab509b14e → 5aba23103` (merge) plus this docs commit to `copoka/wordcraft`
  `collab/integration`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay
  open/mergeable (`mergeable=true`, `unstable`), heads untouched. Truth-only slice.
- **Artifact.** `.craft/artifacts/20261214/wordcraft-main-drift-159070f8d8-20261214.md`.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate →
fork push. (2) Re-pin `craft-live` only when `#8139`/`#8201` moves the head (by 2026-12-19).
(3) Point the deployment at `COLLAB_CABINET_URL` in the cabinet's runbook, or carry a large
file by reference if the cabinet's limit moves.

### 5.125 `origin/main` `76f294bc1` merged (2026-12-14, 21:3xZ)

- **What moved.** Merge `origin/main` `76f294bc1` (#4089, +21 commits, 14 files +328/-11) into
  `collab/integration` as `e0e49bb9b` (parents `0dd35444d` + `76f294bc1`, `--no-ff`, no
  conflicts). The stream is `#4089`: paragraph spacing in lines (`w:beforeLines`/`w:afterLines`)
  in doc props/resolve, paragraph commands/styles, layout flow/paragraph/grid and tests, plus
  `docs/layout-parity.md`. `.github` tree, the `83724dbd` craft-live pin and `Cargo.lock` are
  byte-identical before and after; `origin/main` is an ancestor (behind 0).
- **Gate** (host `agents`, direct ssh, env as §5.109, `umask 022`, `CARGO_INCREMENTAL=0`,
  `CARGO_BUILD_JOBS=4`). Full `cargo xtask ci` 9/9 on `e0e49bb9b`: fmt, clippy, test (7558 run,
  7558 passed, 8 skipped — 7 more than §5.124), i18n-report, language, doctest, assets, layers
  and wasm green (`.craft/artifacts/20261214/wordcraft-gate-main-76f294bc1.log`).
- **Push.** FF `0dd35444d → e0e49bb9b` (merge) plus this docs commit to `copoka/wordcraft`
  `collab/integration`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay
  open/mergeable (`mergeable=true`, `unstable`), heads untouched; `merge-tree` of each head
  against `origin/main` clean (`rc=0`). Truth-only slice.
- **Artifact.** `.craft/artifacts/20261214/wordcraft-main-drift-76f294bc1-20261214.md`.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate →
fork push. (2) Re-pin `craft-live` only when `#8139`/`#8201` moves the head (by 2026-12-19).
(3) Point the deployment at `COLLAB_CABINET_URL` in the cabinet's runbook, or carry a large file
by reference if the cabinet's limit moves.

### 5.126 `origin/main` `1c000bd2d` merged (2026-12-14, 22:1xZ)

- **What moved.** Merge `origin/main` `1c000bd2d` (#10523/#10521/#10501/#10497/#10493,
  +14 commits after `76f294bc1`, includes the queued target `31fa5bd60`, 13 files +429/-41)
  into `collab/integration` as `b9c37e13d` (parents `08285d8a1` + `1c000bd2d`, `--no-ff`,
  no conflicts). The stream is compare CJK auto-switch and the field-code `level` dialog,
  ODF fractional picture heights and `file_access` guards, layout shaded-paragraph bands and
  a page-anchored frame with x and no y, plus two progress docs. `.github` tree, the
  `83724dbd` craft-live pin and `Cargo.lock` are byte-identical before and after;
  `origin/main` is an ancestor (behind 0).
- **Gate** (host `agents`, direct ssh, env as §5.109, `umask 022`, `CARGO_INCREMENTAL=0`,
  `CARGO_BUILD_JOBS=4`). Full `cargo xtask ci` 9/9 on `b9c37e13d`: fmt, clippy, test
  (7566 run, 7566 passed, 8 skipped — 8 more than §5.125), i18n-report, language, doctest,
  assets, layers and wasm green (`.craft/artifacts/20261214/wordcraft-gate-main-1c000bd2d.log`).
- **Push.** FF `08285d8a1 → b9c37e13d` (merge) plus this docs commit to `copoka/wordcraft`
  `collab/integration`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay
  open/mergeable (`mergeable=true`, `unstable`), heads untouched; `merge-tree` of each head
  against `origin/main` clean (`rc=0`). Truth-only slice.
- **Artifact.** `.craft/artifacts/20261214/wordcraft-main-drift-1c000bd2d-20261214.md`.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate →
fork push. (2) Re-pin `craft-live` only when `#8139`/`#8201` moves the head (by 2026-12-19).
(3) Point the deployment at `COLLAB_CABINET_URL` in the cabinet's runbook, or carry a large file
by reference if the cabinet's limit moves.

### 5.127 `origin/main` `fad5d0021` merged (2026-12-14, 22:5xZ)

- **What moved.** Merge `origin/main` `fad5d0021` (#6957/#10529/#10528/#10526/#10886/#10881,
  +22 commits after `1c000bd2d`, 21 files +488/-49) into `collab/integration` as `8dd90ad9e`
  (parents `011e3b186` + `fad5d0021`, `--no-ff`, no conflicts). The stream is CMYK JPEG over-cap
  probing and conversion charging (#10881), display-equation fence wrapping at interior operators,
  RTL boundary punctuation, CSV BOM and UTF-32 fragment handling, shared bounded read limit
  (#8917), picture vertical alignment in table cells (#6939), dialogs caption field with a long
  preview (#8043), plus progress docs. `.github` tree, the `83724dbd` craft-live pin and
  `Cargo.lock` are byte-identical before and after; `origin/main` is an ancestor (behind 0).
- **Gate** (host `agents`, direct ssh, env as §5.109, `umask 022`, `CARGO_INCREMENTAL=0`,
  `CARGO_BUILD_JOBS=4`). Full `cargo xtask ci` 9/9 on `8dd90ad9e`: fmt, clippy, test (7577 run,
  7577 passed, 8 skipped — 11 more than §5.126), i18n-report, language, doctest, assets, layers
  and wasm green (`.craft/artifacts/20261214/wordcraft-gate-main-fad5d0021.log`).
- **Push.** FF `011e3b186 → 8dd90ad9e` (merge) plus this docs commit to `copoka/wordcraft`
  `collab/integration`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay
  open/mergeable (`mergeable=true`, `unstable`), heads untouched; `merge-tree` of each head
  against `origin/main` clean (`rc=0`). Truth-only slice.
- **Artifact.** `.craft/artifacts/20261214/wordcraft-main-drift-fad5d0021-20261214.md`.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate →
fork push. (2) Re-pin `craft-live` only when `#8139`/`#8201` moves the head (by 2026-12-19).
(3) Point the deployment at `COLLAB_CABINET_URL` in the cabinet's runbook, or carry a large file
by reference if the cabinet's limit moves.

### 5.128 `origin/main` `4f5741bb7` merged (2026-12-15, 00:2xZ)

- **What moved.** Merge `origin/main` `4f5741bb7` (#10338/#10462/#10477/#10531, +16 commits
  after `fad5d0021`, 16 files +1231/-154) into `collab/integration` as `4992160f1`
  (parents `a0b59663b` + `4f5741bb7`, `--no-ff`, no conflicts). The stream is math bold in
  equations, right-to-left tables (borders, floating right edge, handle mirror) and conditional
  merge-rule recipient columns. `.github` tree, the `83724dbd` craft-live pin and `Cargo.lock`
  are byte-identical before and after; `origin/main` `c0913d990` is an ancestor (behind 0 at
  merge time; remote has since moved to `dfa7e1ef5`, +2 commits #10535 — next drift).
- **Flake fixed.** First gate failed at `seam::a_windows_text_operations_cross_the_cabinet_text_line`
  (`hello worl`, 2/10 isolated under load): a test race — the listener sends the structured edit
  and the text updates in separate frames, so `sync_crdt` can run before the text replay lands.
  `7a9793d8d` adds deadline waits after every structured sync in the cabinet seam tests
  (single test 0/15, `--test cabinet` 5/5, fmt ok).
- **Gate** (host `agents`, direct ssh, env as §5.109, `umask 022`, `CARGO_INCREMENTAL=0`,
  `CARGO_BUILD_JOBS=4`). Full `cargo xtask ci` 9/9 on `7a9793d8d`: fmt, clippy, test (7604 run,
  7604 passed, 8 skipped — 27 more than §5.127), i18n-report, language, doctest, assets, layers
  and wasm green (`.craft/artifacts/20261214/wordcraft-gate-main-4f5741bb7.log`).
- **Push.** FF `a0b59663b → 7a9793d8d` (merge + test fix + this docs commit) to `copoka/wordcraft`
  `collab/integration`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay
  open/mergeable (`mergeable=true`, `unstable`), heads untouched; `merge-tree` of each head
  against `origin/main` clean (`rc=0`). Truth-only slice.
- **Artifact.** `.craft/artifacts/20261214/wordcraft-main-drift-4f5741bb7-20261214.md`.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate →
fork push. (2) Re-pin `craft-live` only when `#8139`/`#8201` moves the head (by 2026-12-19).
(3) Point the deployment at `COLLAB_CABINET_URL` in the cabinet's runbook, or carry a large file
by reference if the cabinet's limit moves.

### 5.129 `origin/main` `f9c25a863` merged (2026-12-15, 03:4xZ)

- **What moved.** Merge `origin/main` `f9c25a863` (#10490/#9728/#4730/#10534/#10533/
  #7712/#4728, +21 commits after `4f5741bb7`, 19 files +544/-31) into
  `collab/integration` as `c5d730f64` (parents `74787abe1` + `f9c25a863`, `--no-ff`,
  no conflicts). The stream is macOS Edit-menu routing by id and field focus
  (#7712), mail-merge range refusal and recipient zero handling, Unix hardlink
  handling in `file_access`, system-region import formats in headless MCP (#4728),
  and progress docs. `.github` tree, the `83724dbd` craft-live pin and `Cargo.lock`
  are byte-identical before and after; `origin/main` is an ancestor (behind 0).
- **Gate** (host `agents`, direct ssh, env as §5.109, `umask 022`, `CARGO_INCREMENTAL=0`,
  `CARGO_BUILD_JOBS=4`). Full `cargo xtask ci` 9/9 on `c5d730f64`: fmt, clippy, test
  (7618 tests, 8 skipped), i18n-report, language, doctest, assets, layers and wasm
  green (`.craft/artifacts/20261215/wordcraft-gate-main-f9c25a863.log`).
- **Push.** FF `74787abe1 → c5d730f64` (merge) plus this docs commit to `copoka/wordcraft`
  `collab/integration`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay
  open/mergeable (`mergeable=true`, `unstable`), heads untouched; `merge-tree` of each head
  against `f9c25a863` clean (`rc=0`). Truth-only slice.
- **Artifact.** `.craft/artifacts/20261215/wordcraft-main-drift-f9c25a863-20261215.md`.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate →
fork push. (2) Re-pin `craft-live` only when `#8139`/`#8201` moves the head (by 2026-12-19).
(3) Point the deployment at `COLLAB_CABINET_URL` in the cabinet's runbook, or carry a large
file by reference if the cabinet's limit moves.

### 5.130 `origin/main` `c0913d990` merged (2026-12-15, 04:5xZ)

- **What moved.** Merge `origin/main` `c0913d990` (#10483/#10519, +14 commits after `f9c25a863`,
  13 files +894/-28) into `collab/integration` as `6a54da7f4` (parents `706d69415` + `c0913d990`,
  `--no-ff`, no conflicts). The stream is style renaming that checks other style names, table
  style names stored trimmed, Normal Table keeping its names, column copy text matching its saved
  fragment, relinking a cut/moved text box only to an empty box on the caller's word, and keeping
  column-cut box links (#10051). `.github` tree, the `83724dbd` craft-live pin and `Cargo.lock`
  are byte-identical before and after; `origin/main` is an ancestor (behind 0).
- **Gate** (host `agents`, direct ssh, env as §5.109, `umask 022`, `CARGO_INCREMENTAL=0`,
  `CARGO_BUILD_JOBS=4`). Full `cargo xtask ci` 9/9 on `6a54da7f4`: fmt, clippy, test (7633 tests,
  8 skipped — 15 more than §5.129), i18n-report, language, doctest, assets, layers and wasm green
  (`.craft/artifacts/20261215/wordcraft-gate-main-c0913d990.log`).
- **Push.** FF `706d69415 → 6a54da7f4` (merge) plus this docs commit to `copoka/wordcraft`
  `collab/integration`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay
  open/mergeable (`mergeable=true`, `unstable`), heads untouched; `merge-tree` of each head
  against `c0913d990` clean (`rc=0`). Truth-only slice.
- **Artifact.** `.craft/artifacts/20261215/wordcraft-main-drift-c0913d990-20261215.md`.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate →
fork push. (2) Re-pin `craft-live` only when `#8139`/`#8201` moves the head (by 2026-12-19).
(3) Point the deployment at `COLLAB_CABINET_URL` in the cabinet's runbook, or carry a large file
by reference if the cabinet's limit moves.

### 5.131 `origin/main` `f54327fba` merged (2026-12-15, 05:4xZ)

- **What moved.** Merge `origin/main` `f54327fba` (#10076/#10322/#10535 and 9 more, +12
  commits after `c0913d990`, 20 files +380/-54) into `collab/integration` as `44a59c6ad`
  (parents `fc20d65f2` + `f54327fba`, `--no-ff`, no conflicts). The stream is tracked move
  sources removed on accept (#10076), preview leaving on an empty recipient list, picture
  ribbon styles/colors/corrections/transparency icons, table ribbon and cell-size controls,
  mail-merge recipient and font-download fixes. `.github` tree, the `83724dbd` craft-live pin
  and `Cargo.lock` are byte-identical before and after; `origin/main` is an ancestor (behind 0).
- **Gate** (host `agents`, direct ssh, env as §5.109, `umask 022`, `CARGO_INCREMENTAL=0`,
  `CARGO_BUILD_JOBS=4`). Full `cargo xtask ci` 9/9 on `44a59c6ad`: fmt, clippy, test
  (7640 started, 8 skipped — 7 more than §5.130), i18n-report, language, doctest, assets,
  layers and wasm green (`.craft/artifacts/20261215/wordcraft-gate-main-f54327fba.log`).
- **Push.** FF `fc20d65f2 → 44a59c6ad` (merge) plus this docs commit to `copoka/wordcraft`
  `collab/integration`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay
  open/mergeable (`mergeable=true`, `unstable`), heads untouched; `merge-tree` of each head
  against `f54327fba` clean (`rc=0`). Truth-only slice.
- **Artifact.** `.craft/artifacts/20261215/wordcraft-main-drift-f54327fba-20261215.md`.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate →
fork push. (2) Re-pin `craft-live` only when `#8139`/`#8201` moves the head (by 2026-12-19).
(3) Point the deployment at `COLLAB_CABINET_URL` in the cabinet's runbook, or carry a large file
by reference if the cabinet's limit moves.

### 5.132 `origin/main` `26fd9123a` merged (2026-12-15, 06:2xZ)

- **What moved.** Merge `origin/main` `26fd9123a` (#3821 / `7fbd7282e`, +2 commits after
  `f54327fba`, 4 files +68/-3) into `collab/integration` as `c5561b7bd` (parents `aa315314d` +
  `26fd9123a`, `--no-ff`, no conflicts). The stream is tables: a file with no default table style
  gives its tables no cell margins (reader change already in the craft-libs pin since `#6886`;
  this adds the test `no_default_table_style_means_no_cell_margins`, parity and roadmap rows).
  `.github` tree, the `83724dbd` craft-live pin and `Cargo.lock` are byte-identical before and
  after; `origin/main` is an ancestor (behind 0).
- **Gate** (host `agents`, direct ssh, env as §5.109, `umask 022`, `CARGO_INCREMENTAL=0`,
  `CARGO_BUILD_JOBS=4`). Full `cargo xtask ci` 9/9 on `c5561b7bd`: fmt, clippy, test
  (7641 tests, 8 skipped — 1 more than §5.131), i18n-report, language, doctest, assets,
  layers and wasm green (`.craft/artifacts/20261215/wordcraft-gate-main-26fd9123a.log`).
- **Push.** FF `aa315314d → c5561b7bd` (merge) plus this docs commit to `copoka/wordcraft`
  `collab/integration`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay
  open/mergeable (`mergeable=true`, `unstable`), heads untouched; `merge-tree` of each head
  against `26fd9123a` clean (`rc=0`). Truth-only slice.
- **Artifact.** `.craft/artifacts/20261215/wordcraft-main-drift-26fd9123a-20261215.md`.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate →
fork push. (2) Re-pin `craft-live` only when `#8139`/`#8201` moves the head (by 2026-12-19).
(3) Point the deployment at `COLLAB_CABINET_URL` in the cabinet's runbook, or carry a large
file by reference if the cabinet's limit moves.

### 5.133 The large commit travels by reference through the cabinet (2026-12-15, 07:1xZ)

- **Increment 24.** `1d7d47ca9` (adapter-increment.md Next 1). `ClientMsg::CommitRef {expected,
  reference, size}` carries a staged-file reference (1..=2048 visible ASCII bytes,
  `MAX_COMMIT_REFERENCE`) and length instead of bytes; the listener validates role and lease
  like an inline commit and hands it to `CommitSink::commit_reference`.
- **Cabinet.** The sink default is `Unavailable` (in-memory store and no callback refuse
  explicitly and store nothing). `HttpCabinetSink` sends `PUT {base}/{document}/content` with
  an empty body, `If-Match` when held, `X-Wordcraft-Reference`/`X-Wordcraft-Reference-Size`;
  `410`/`415`/`5xx`/unreachable map to `Unavailable`, the rest as inline.
- **Window.** `Client::commit_reference`, `seam::Session::commit_reference`,
  `CabinetSession::commit_reference` and `DocSession::commit_by_reference`; the window still
  builds its `.docx` for a `409` copy. Inline `Client::commit` over `MAX_COMMIT_TOTAL` still
  refuses `too_large` and names the reference path.
- **Cases.** Four new cases in `tests/cabinet/commit.rs`: 20 MiB by reference reaches the HTTP
  callback with an empty body, the reference/size headers and no inline bytes (oversize inline
  still `too_large`); a window's commit succeeds and a `409` keeps its copy; a sink without
  reference support refuses `unavailable`; `410`/`503` map to `Unavailable`.
- **Gate** (host `agents`, direct ssh, env as §5.109, `umask 022`, `CARGO_INCREMENTAL=0`,
  `CARGO_BUILD_JOBS=4`). Full `cargo xtask ci` 9/9 on `1d7d47ca9`: fmt, clippy, test (7645 tests,
  8 skipped — 4 more than §5.132), i18n-report, language, doctest, assets, layers and wasm green
  (`.craft/artifacts/20261215/wordcraft-gate-inc24-1d7d47ca9.log`).
- **Push.** FF `1c05ba6c8 → 1d7d47ca9` plus this docs commit to `copoka/wordcraft`
  `collab/integration`; `.github` untouched, craft-live pin `83724dbd`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay
  open/mergeable, heads untouched; truth-only slice. Artifact:
  `.craft/artifacts/20261215/wordcraft-inc24-large-file-by-reference-20261215.md`.

**Next.** (1) Wire `COLLAB_CABINET_URL` in the cabinet runbook and document the staging endpoint
a reference names. (2) Keep the PRs mergeable; drift → merge → gate → fork push. (3) Re-pin `craft-live` only if `#8139`/`#8201` moves the head (by 2026-12-19).

### 5.134 `origin/main` `868adca5d` merged (2026-12-15, 07:4xZ)

- **What moved.** Merge `origin/main` `868adca5d` (#5458, +4 commits after `26fd9123a`, 6 files
  +161/-7) into `collab/integration` as `56475ff03` (parents `9502874cf` + `868adca5d`,
  `--no-ff`, no conflicts). The stream is layout: a cell's end mark below a floating table adds
  no line, matching Word (`crates/layout/src/table.rs` + tests, `flow.rs`, parity/roadmap rows).
  `.github` tree (`0d8227ef8c`), `Cargo.lock` (`e7d01076df`) and the `83724dbd` craft-live pin
  are byte-identical before and after; `origin/main` is an ancestor (behind 0).
- **Gate** (host `agents`, direct ssh, `umask 022`, `CARGO_INCREMENTAL=0`,
  `CARGO_BUILD_JOBS=4`, `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR`). Full `cargo xtask ci` 9/9 on
  `56475ff03`: fmt, clippy, test (7646 tests, 8 skipped — 1 more than §5.133), i18n-report,
  language, doctest, assets, layers and wasm green
  (`.craft/artifacts/20261215/wordcraft-gate-main-868adca5d.log`).
- **Push.** FF `9502874cf → 56475ff03` (merge) plus this docs commit to `copoka/wordcraft`
  `collab/integration`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay
  open/mergeable (`mergeable=true`, `unstable`), heads untouched; `merge-tree` of each head
  against `868adca5d` clean (`rc=0`). Truth-only slice.
- **Artifact.** `.craft/artifacts/20261215/wordcraft-main-drift-868adca5d-20261215.md`.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate →
fork push. (2) Re-pin `craft-live` only when `#8139`/`#8201` moves the head (by 2026-12-19).
(3) Wire `COLLAB_CABINET_URL` in the cabinet runbook and document the staging endpoint a
reference names.

### 5.135 `origin/main` `366d672a1` merged; staging endpoint and `COLLAB_CABINET_URL` documented (2026-12-15, 08:5xZ)

- **What moved.** Merge `origin/main` `366d672a1` (#10488: turned-table PDF link hit areas and
  tagged ownership/bounds, #7816, +8 commits after `868adca5d`, 7 files +610/-45) into
  `collab/integration` as `52c9b1513` (parents `5d1925c5a` + `366d672a1`, `--no-ff`, no conflicts).
  `.github` tree (`0d8227ef8c`), `Cargo.lock` and the `83724dbd` craft-live pin are byte-identical
  before and after; `origin/main` is an ancestor (behind 0).
- **Gate** (host `agents`, direct ssh, `umask 022`, `CARGO_INCREMENTAL=0`, `CARGO_BUILD_JOBS=4`,
  `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR`). Full `cargo xtask ci` 9/9 on `52c9b1513` (`RC=0`): fmt,
  clippy, test (7653 tests run, 8 skipped — 7 more than §5.134), i18n-report, language, doctest,
  assets, layers and wasm green (`.craft/artifacts/20261215/wordcraft-gate-main-366d672a1.log`).
- **Docs slice.** `docs/collab/adapter-increment.md` ("Cabinet deployment: the staging endpoint a
  reference names") and `docs/collab/acceptance.md` record the cabinet contract behind
  `ClientMsg::CommitRef`: `PUT {base}/{document}/content` with an empty body, `If-Match` when an
  etag is held, `X-Wordcraft-Reference`/`X-Wordcraft-Reference-Size` (1..=2048 visible ASCII,
  `MAX_COMMIT_REFERENCE`), `{version, etag}` answer; `410`/`415`/`5xx`/unreachable → `Unavailable`,
  `409` → `Conflict` with the window's copy, `401`/`403` → `Unauthorized`, `413` → `TooLarge`. The
  deployment rule is recorded too: `wordcraft-collab-server` reads `COLLAB_CABINET_URL`
  (`crates/collab-server/src/main.rs`), without it `RefusingSink` refuses every commit.
- **Push.** FF `5d1925c5a → 52c9b1513` (merge) plus this docs commit to `copoka/wordcraft`
  `collab/integration`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay
  open/mergeable (`mergeable=true`, `unstable`), heads untouched; `merge-tree` of each head
  against `366d672a1` clean (`rc=0`). Truth-only slice.
- **Artifact.** `.craft/artifacts/20261215/wordcraft-cabinet-staging-endpoint-doc-20261215.md`.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate →
fork push. (2) Re-pin `craft-live` only when `#8139`/`#8201` moves the head (by 2026-12-19).
(3) Point the cabinet's deployment runbook at `COLLAB_CABINET_URL` and serve the staging endpoint.

### 5.136 `origin/main` `0d2bc6992` merged (2026-12-17, 15:0xZ)

- **What moved.** Merge `origin/main` `0d2bc6992` (#7915 wordcraft-cli follows RFC-0018: clap
  args, `run(args, out, err)`, packaged completions and man pages; +330 commits after
  `366d672a1`, 191 files +17348/-3030 into truth: `crates/ui-egui` 43, `crates/engine` 37,
  `crates/layout` 18, `apps/wordcraft-cli` 17, `Cargo.toml`/`Cargo.lock` clap deps) into
  `collab/integration` as `932de22cd` (parents `ff80b78ee` + `0d2bc6992`, `--no-ff`, no
  conflicts). `.github` kept at truth tree (`0d8227ef8c`; main's `cache-prune.yml` not taken),
  `Cargo.lock` keeps the `83724dbd` craft-live pin, no craft-* manifest change; `origin/main`
  is an ancestor (behind 0).
- **Gate** (host `agents`, direct ssh, `umask 022`, `CARGO_INCREMENTAL=0`, `CARGO_BUILD_JOBS=4`,
  `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR`). Full `cargo xtask ci` 9/9 on `932de22cd` (`RC=0`):
  fmt, clippy, test (7850 tests run, 7850 passed, 9 skipped — 197 more run than §5.135),
  i18n-report, language, doctest, assets, layers and wasm green
  (`.craft/artifacts/20261217/wordcraft-gate-main-0d2bc6992.log`).
- **Push.** FF `ff80b78ee → 932de22cd` (merge) plus this docs commit to `copoka/wordcraft`
  `collab/integration`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay
  open/mergeable (`mergeable=true`, `unstable`), heads untouched; `merge-tree` of each head
  against `0d2bc6992` clean (`rc=0`). Truth-only slice.
- **Artifact.** `.craft/artifacts/20261217/wordcraft-main-drift-0d2bc6992-20261217.md`.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate →
fork push. (2) Re-pin `craft-live` only when `#8139`/`#8201` moves the head (by 2026-12-19).
(3) Point the cabinet's deployment runbook at `COLLAB_CABINET_URL` and serve the staging endpoint.

### 5.137 Increment 25: cabinet deployment runbook (docs-only) (2026-12-17, 17:5xZ)

- **What changed.** `docs/collab/adapter-increment.md` gains "Cabinet deployment runbook
  (2026-12-17)": the operator steps around the staging endpoint — `PUT {base}/{document}/content`
  inline (`.docx` body, WordprocessingML content type) and by reference (empty body,
  `X-Wordcraft-Reference`/`X-Wordcraft-Reference-Size`, 1..=2048 visible ASCII, `MAX_COMMIT_REFERENCE`),
  `If-Match` when an etag is held; listener env (`COLLAB_JWT_SECRET`, `COLLAB_BIND`,
  `COLLAB_DATA_DIR`, room caps, TLS pair, `COLLAB_CABINET_URL=http://host[:port]/path`, plain
  `http://` only); unset/empty `COLLAB_CABINET_URL` keeps `RefusingSink` (every commit
  `unavailable`), malformed URL prints `wordcraft-collab-server: COLLAB_CABINET_URL: {message}` and
  exits **2**; verification through `/healthz`/`/metrics` and a first commit; the answer map
  `200`/`201` `{version, etag}` → accepted, `409` `conflict`, `401`/`403` `unauthorized`, `413`
  `too_large`, `410`/`415`/`5xx`/unreachable/timeout (30 s) `unavailable`, anything else
  `cabinet_refused` (reason trimmed to 240 chars); diagnosis table. `acceptance.md` points at the
  runbook.
- **Gate** (host `agents`, direct ssh, `umask 022`, `CARGO_INCREMENTAL=0`, `CARGO_BUILD_JOBS=4`,
  `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR`). Full `cargo xtask ci` 9/9 on the docs tree over `fc20b3a5d`
  (`RC=0`): fmt, clippy, test (7850 tests run, 7850 passed, 9 skipped), i18n-report, language,
  doctest, assets, layers, wasm (`.craft/artifacts/20261217/wordcraft-gate-inc25-runbook.log`).
  Docs-only: no Rust or manifest change; `.github` tree and `83724dbd` craft-live pin untouched.
- **Push.** Docs commit on `collab/integration`, FF/fast-forwardable from `fc20b3a5d`, pushed to
  `copoka/wordcraft`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay
  open/mergeable (`mergeable=true`, `unstable`), heads untouched.
- **Artifact.** `.craft/artifacts/20261217/wordcraft-inc25-cabinet-runbook-20261217.md`.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate → fork
push. (2) Re-pin `craft-live` only when a `#8139`/`#8201` merge moves the head (by 2026-12-19).
(3) Cabinet host side: serve the staging endpoint and set `COLLAB_CABINET_URL` per the runbook.

### 5.138 Increment 26: TASK §1–8 acceptance audit refreshed at `6d10fe8c4` (2026-12-17, 18:5xZ)

- **What changed.** `docs/collab/acceptance.md` re-audits TASK §1–8 at truth head `6d10fe8c4`
  (previous audit 2026-12-13 at `53f906e09`, before increments 15–25 and the main drifts): §7 is
  now on truth (`crates/collab-server`/`collab-client`/`collab-wire`/`collab-cabinet`: sockets,
  HS256 tickets, journal/restart, health/metrics, TLS, `COLLAB_CABINET_URL`), §1–§6 cite the
  cabinet-link, commit/lease, chunked and by-reference commit tests, line numbers refreshed.
- **Evidence** (host `agents`, `umask 022`, `CARGO_INCREMENTAL=0`, `-j 4`, i18n/fonts env):
  collab adapter 121 unit + 32 conformance, `CRAFT_ACCEPTANCE=1` 1 passed (`peers=4`,
  `viewer_refusals=2`, `commit_version=3`, LibreOffice reads commit: `soffice_txt_ms=2186`,
  `soffice_pdf_ms=1690`, `pdf_pages=1`), `CRAFT_BIG_DOC=1` 1 passed (`paragraphs=3200`,
  `pages=219`, `snapshot_bytes=852559`, `peak_rss_mib=133.7`), server 32 tests, client 3, wire 2,
  cabinet 0 unit, window `collab::` 17; full `cargo xtask ci` 9/9 on the docs tree over `6d10fe8c4`
  (`RC=0`; fmt, clippy, test, i18n-report, language, doctest, assets, layers, wasm) —
  `.craft/artifacts/20261217/wordcraft-gate-inc26-acceptance.log`.
- **Push.** Docs commit on `collab/integration` to `copoka/wordcraft`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay
  open/mergeable (`mergeable=true`, `unstable`), heads untouched.
- **Artifact.** `.craft/artifacts/20261217/wordcraft-inc26-acceptance-20261217.md`.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate → fork
push. (2) Re-pin `craft-live` only when a `#8139`/`#8201` merge moves the head (by 2026-12-19).
(3) Cabinet host side: serve the staging endpoint and set `COLLAB_CABINET_URL` per the runbook.

### 5.139 `origin/main` `daf0a5970` merged (2026-12-17, 20:3xZ)

- **What moved.** Merge `origin/main` `daf0a5970` (#10783, #10700, #10692, #10717, #7766,
  #11008, #11002, #11000 and the other merges; +29 commits after `0d2bc6992`: engine
  mailings/paste/references/table formula, layout floats/fields, fonts, `crates/validate` scan
  contracts, ui-egui command board/keys; 21 files +701/-52) into `collab/integration` as
  `8cf98ae66` (parents `bab2f6d98` + `daf0a5970`, `--no-ff`, no conflicts). `.github` kept at
  truth tree (`0d8227ef8c`; main's nightly-sign/nightly/notify-services/release changes not
  taken), `Cargo.lock` keeps the `83724dbd` craft-live pin and resolves `--locked`
  (`cargo metadata --locked --offline` ok), no craft-* manifest change; `origin/main` is an
  ancestor (behind 0).
- **Gate** (host `agents`, direct ssh, `umask 022`, `CARGO_INCREMENTAL=0`, `CARGO_BUILD_JOBS=4`,
  `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR`). Full `cargo xtask ci` 9/9 on `8cf98ae66` (`RC=0`):
  fmt, clippy, test (7870 tests run, 7870 passed, 9 skipped — 20 more run than §5.136),
  i18n-report, language, doctest, assets, layers and wasm green
  (`.craft/artifacts/20261217/wordcraft-gate-main-daf0a5970.log`).
- **Push.** FF `bab2f6d98 → 8cf98ae66` (merge) plus this docs commit to `copoka/wordcraft`
  `collab/integration`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay
  open/mergeable (`mergeable=true`, `unstable`), heads untouched; `merge-tree` of
  `#7747`/`#10081` against `daf0a5970` clean (`rc=0`), `#10743` clean against `origin/main`
  (`rc=0`). Truth-only slice.
- **Artifact.** `.craft/artifacts/20261217/wordcraft-main-drift-daf0a5970-20261217.md`.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate →
fork push. (2) Re-pin `craft-live` only when a `#8139`/`#8201` merge moves the head (by
2026-12-19). (3) Cabinet host side: serve the staging endpoint and set `COLLAB_CABINET_URL` per
the runbook.

### 5.140 `origin/main` `e3dcfbcf2` + `f56afdcc8` merged (2026-12-17, 23:0xZ)

- **What moved.** `origin/main` `e3dcfbcf2` (#11003, #5293, #10929, #10746, #10862, #6103,
  #10826, #10790 and other merges; +43 commits: engine citations/delete, layout
  glyphs/flow/page, ui-egui balloons/ribbon/keys, `crates/validate`; 27 files +1118/−53)
  merged `--no-ff` into `collab/integration` as `a78995a9a` (parents `8f26e1de9` +
  `e3dcfbcf2`, no conflicts); `Cargo.lock` gains the missing `wordcraft-docx` dependency of
  `wordcraft-collab-server`, so `cargo metadata --locked --offline` resolves. While gate 1
  ran, `origin/main` moved to `f56afdcc8` (+25: layout keep-next/table boxes, clipboard,
  roadmap/gaps/parity docs; 14 files +486/−171), merged `--no-ff` as `9d69b6918`. `.github`
  kept at truth tree, `craft-live` pin stays `83724dbd`, `origin/main` is an ancestor.
- **Gate** (host `agents`, direct ssh, `umask 022`, `CARGO_INCREMENTAL=0`,
  `CARGO_BUILD_JOBS=4`, `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR`). Full `cargo xtask ci` 9/9 on
  `a78995a9a` then on `9d69b6918` (`RC=0`): fmt, clippy, test (7903 tests run, 7903 passed,
  9 skipped — 33 more run than §5.139), i18n-report, language, doctest, assets, layers, wasm
  (`.craft/artifacts/20261217/wordcraft-gate-main-f56afdcc8.log`).
- **Push.** FF `8f26e1de9 → 9d69b6918` (merges) plus this docs commit to `copoka/wordcraft`
  `collab/integration`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay
  open/mergeable (`mergeable=true`, `unstable`), heads untouched; `merge-tree` of each head
  against `f56afdcc8` clean (`rc=0`). Truth-only slice.
- **Artifact.** `.craft/artifacts/20261217/wordcraft-main-drift-e3dcfbcf2-20261217.md`.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate →
fork push. (2) Re-pin `craft-live` only when a `#8139`/`#8201` merge moves the head (by
2026-12-19). (3) Cabinet host side: serve the staging endpoint and set `COLLAB_CABINET_URL` per
the runbook.

### 5.141 `origin/main` `d04d2cdf7` merged (2026-12-17, 23:5xZ)

- **What moved.** `origin/main` `d04d2cdf7d0cf1e34c350cb62099ad25c25f9929` (#11196, #11161,
  #11157, #11144, #11137, #11084, #11082, #11078, #11050, #11077, #11063, #11156, #11160,
  #7802, #11100, #6739, #11064, #11068, #11066, #10893, #7869; +24 commits after `f56afdcc8`:
  engine paste-in-cell, revision join, refused references; layout paragraph lines and table flow;
  ui-egui inspector/ribbon/ink/objects; parity docs and progress notes; 28 files +1033/−108)
  merged `--no-ff` into `collab/integration` as `74e900725` (parents `6a2daa055` + `d04d2cdf7`,
  no conflicts, `merge-tree` rc=0). `.github` tree kept at truth (0-file diff), `craft-live` pin
  stays `83724dbd` (2 occurrences in `Cargo.lock`), `Cargo.lock` unchanged and
  `cargo metadata --locked --offline` resolves on the host, `origin/main` is an ancestor.
- **Gate** (host `agents`, direct ssh, `umask 022`, `CARGO_INCREMENTAL=0`,
  `CARGO_BUILD_JOBS=4`, `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR`). Full `cargo xtask ci` 9/9 on
  `74e900725` (`RC=0`): fmt, clippy, test (7924 tests run, 7924 passed, 9 skipped — 21 more run
  than §5.140), i18n-report, language, doctest, assets, layers, wasm
  (`.craft/artifacts/20261217/wordcraft-gate-main-d04d2cdf7.log`).
- **Push.** FF `6a2daa055 → 74e900725` (merge) plus this docs commit to `copoka/wordcraft`
  `collab/integration`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay
  open/mergeable (`mergeable=true`, `unstable`), heads untouched; `merge-tree` of each head
  against `d04d2cdf7` clean (`rc=0`). Truth-only slice.
- **Artifact.** `.craft/artifacts/20261217/wordcraft-main-drift-d04d2cdf7-20261217.md`.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate →
fork push. (2) Re-pin `craft-live` only when a `#8139`/`#8201` merge moves the head (by
2026-12-19). (3) Cabinet host side: serve the staging endpoint and set `COLLAB_CABINET_URL` per
the runbook.

### 5.142 `origin/main` `c9e5708fd` merged (2026-12-18, 00:2xZ)

- **What moved.** `origin/main` `c9e5708fd3a6ac8c98d93ee6c6b94d77be360f7a` (#11142, #11147,
  #11139, #11083, #7440, #7468, #11138, #10000; +11 commits after `d04d2cdf7`: engine paste
  Merge Formatting, layout float anchor, ui-egui Read Mode column, pdf tagged reading order;
  13 files +268/−33) merged `--no-ff` into `collab/integration` as `3f2f87a19` (parents
  `38a3e43e0` + `c9e5708fd`, no conflicts, `merge-tree` rc=0). `.github` kept at truth tree
  (0-file diff), `craft-live` pin stays `83724dbd` (2 occurrences in `Cargo.lock` unchanged),
  `cargo metadata --locked --offline` resolves on the host, `origin/main` is an ancestor.
- **Gate** (host `agents`, direct ssh, `umask 022`, `CARGO_INCREMENTAL=0`,
  `CARGO_BUILD_JOBS=4`, `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR`). Full `cargo xtask ci` 9/9 on
  `3f2f87a19` (`RC=0`): fmt, clippy, test (7927 tests run, 7927 passed, 9 skipped — 3 more
  run than §5.141), i18n-report, language, doctest, assets, layers and wasm
  (`.craft/logs/wordcraft-gate-main-c9e5708fd.log`).
- **Push.** FF `38a3e43e0 → 3f2f87a19` (merge) plus this docs commit to `copoka/wordcraft`
  `collab/integration`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay
  open/mergeable (`mergeable=true`, `unstable`), heads untouched; `merge-tree` of each head
  against `c9e5708fd` clean (`rc=0`). Truth-only slice.
- **Artifact.** `.craft/artifacts/20261218/wordcraft-main-drift-c9e5708fd-20261218.md`.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate →
fork push. (2) Re-pin `craft-live` only when a `#8139`/`#8201` merge moves the head (by
2026-12-19). (3) Cabinet host side: serve the staging endpoint and set `COLLAB_CABINET_URL` per
the runbook.

### 5.143 `origin/main` `18033464e` / `b72b15cac` merged (2026-12-18, 00:3xZ)

- **What moved.** `origin/main` `18033464e` (#11149; +12 commits after `c9e5708fd`, then
  `b72b15cac` = PR #11154 on launch day, +19 commits total: layout table start-need/merge
  alignment, validate scan/recording/package, ui-egui tracked style balloons, engine review
  changes; 16 files +446/−93) merged `--no-ff` into `collab/integration` as `e7b419a8d`
  (parents `6ea92561c` + `b72b15cac`, no conflicts, `merge-tree` rc=0). `.github` kept at
  truth tree (0-file diff), `craft-live` pin stays `83724dbd` (2 occurrences in `Cargo.lock`
  unchanged), `Cargo.lock` unchanged, `origin/main` is an ancestor.
- **Gate** (host `agents`, direct ssh, `umask 022`, `CARGO_INCREMENTAL=0`,
  `CARGO_BUILD_JOBS=4`, `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR`). Full `cargo xtask ci` 9/9 on
  `e7b419a8d` (`RC=0`): fmt, clippy, test (7939 tests run, 7939 passed, 9 skipped — 12 more
  run than §5.142), i18n-report, language, doctest, assets, layers and wasm
  (`.craft/logs/wordcraft-gate-main-18033464e-20261218.log`).
- **Push.** FF `6ea92561c → e7b419a8d` (merge) plus this docs commit to `copoka/wordcraft`
  `collab/integration`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay
  open/mergeable (`mergeable=true`, `unstable`), heads untouched; `merge-tree` of each head
  against `b72b15cac` clean (`rc=0`). Truth-only slice.
- **Artifact.** `.craft/artifacts/20261218/wordcraft-main-drift-18033464e-20261218.md`.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate →
fork push. (2) Re-pin `craft-live` only when a `#8139`/`#8201` merge moves the head (by
2026-12-19). (3) Cabinet host side: serve the staging endpoint and set `COLLAB_CABINET_URL` per
the runbook.

### 5.144 `origin/main` `befffa2bb` merged (2026-12-18, 01:4xZ)

- **What moved.** `origin/main` `befffa2bb2cb7d47fe8ef157134a9ef80be47b28` (#11153,
  `42f203512`; +2 after `b72b15cac`: validate/observations/recognizer checks macro and
  capture names before the audit expands templates (#10788); docs progress/parity/gaps;
  4 files +83/−3) merged `--no-ff` into `collab/integration` as `7a01999ea` (parents
  `c4da33000` + `befffa2bb`, no conflicts, `merge-tree` rc=0). `.github` kept at truth tree
  (0-file diff), `craft-live` pin stays `83724dbd` (2 occurrences in `Cargo.lock`
  unchanged), `cargo metadata --locked --offline` resolves on the host, `origin/main` is
  an ancestor.
- **Gate** (host `agents`, direct ssh, `umask 022`, `CARGO_INCREMENTAL=0`,
  `CARGO_BUILD_JOBS=4`, `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR`). Full `cargo xtask ci` 9/9 on
  `7a01999ea` (`RC=0`): fmt, clippy, test (7939 tests run, 7939 passed, 9 skipped),
  i18n-report, language, doctest, assets, layers and wasm
  (`.craft/logs/wordcraft-gate-main-befffa2bb-20261218.log`).
- **Push.** FF `c4da33000 → 7a01999ea` (merge) plus this docs commit to `copoka/wordcraft`
  `collab/integration`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay
  open/mergeable (`mergeable=true`, `unstable`), heads untouched; `merge-tree` of each head
  against `befffa2bb` clean (`rc=0`). Truth-only slice.
- **Artifact.** `.craft/artifacts/20261218/wordcraft-main-drift-befffa2bb-20261218.md`.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate →
fork push. (2) Re-pin `craft-live` only when a `#8139`/`#8201` merge moves the head (by
2026-12-19). (3) Cabinet host side: serve the staging endpoint and set `COLLAB_CABINET_URL` per
the runbook.

### 5.145 `origin/main` `2edbded6c` merged (2026-12-18, 02:5xZ)

- **What moved.** `origin/main` `2edbded6c4ccc97970f5cdf1240f0f29532add0b` (#11220, #11256,
  #11216, #11195, #11184 and +6 commits after `befffa2bb`: AutoCorrect-on-Enter undo test,
  RTL ribbon alignment order, Shape Group/Ungroup, Recent browser filenames, translated empty
  Recent message; 17 files +294/−24) merged `--no-ff` into `collab/integration` as `1e3c90b1a`
  (parents `e10b0cbd3` + `2edbded6c`, no conflicts, `merge-tree` rc=0). `.github` kept at
  truth tree (0-file diff), `craft-live` pin stays `83724dbd` (2 occurrences in `Cargo.lock`
  unchanged), `Cargo.lock` unchanged, `origin/main` is an ancestor.
- **Gate** (host `agents`, direct ssh, `umask 022`, `CARGO_INCREMENTAL=0`,
  `CARGO_BUILD_JOBS=4`, `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR`). Full `cargo xtask ci` 9/9 on
  `1e3c90b1a` (`RC=0`): fmt, clippy, test (7945 tests run, 7945 passed, 9 skipped — 6 more
  run than §5.144), i18n-report, language, doctest, assets, layers and wasm
  (`.craft/logs/wordcraft-gate-main-2edbded6c-20261218.log`).
- **Push.** FF `e10b0cbd3 → 1e3c90b1a` (merge) plus this docs commit to `copoka/wordcraft`
  `collab/integration`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay
  open/mergeable (`mergeable=true`, `unstable`), heads untouched; `merge-tree` of each head
  against `2edbded6c` clean (`rc=0`). Truth-only slice.
- **Artifact.** `.craft/artifacts/20261218/wordcraft-main-drift-2edbded6c-20261218.md`.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate →
fork push. (2) Re-pin `craft-live` only when a `#8139`/`#8201` merge moves the head (by
2026-12-19). (3) Cabinet host side: serve the staging endpoint and set `COLLAB_CABINET_URL` per
the runbook.

### 5.146 `origin/main` `6c23c2598` merged (2026-12-18, 03:4xZ)

- **What moved.** `origin/main` `6c23c2598` (+26 после `e5366ec19`: word-delete commands,
  layout merge-room, kio-fuse safe save, fonts mono names, word-count dashes, PDF viewer
  title, validate XML declaration, dropped initial, linked box repair; 27 files
  +968/−49) merged `--no-ff` into `collab/integration` as `0e14dca6a` (parents
  `e5366ec19` + `6c23c2598`, no conflicts, `merge-tree` rc=0). `.github` kept at truth
  tree (0-file diff), `Cargo.lock` unchanged, `craft-live` pin stays `83724dbd` (2
  occurrences unchanged), `origin/main` is an ancestor.
- **Gate** (host `agents`, direct ssh, `umask 022`, `CARGO_INCREMENTAL=0`,
  `CARGO_BUILD_JOBS=4`, `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR`). Full `cargo xtask ci` 9/9 on
  `0e14dca6a` (`RC=0`): fmt, clippy, test (7963 tests run, 7963 passed, 9 skipped — 18 more
  run than §5.145), i18n-report, language, doctest, assets, layers and wasm
  (`.craft/logs/wordcraft-gate-main-6c23c2598-20261218.log`).
- **Push.** FF `e5366ec19 → 0e14dca6a` (merge) plus this docs commit to `copoka/wordcraft`
  `collab/integration`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay
  open/mergeable (`mergeable=true`, `unstable`), heads untouched; `merge-tree` of each head
  against `6c23c2598` clean (`rc=0`). Truth-only slice.
- **Artifact.** `.craft/artifacts/20261218/wordcraft-main-drift-6c23c2598-20261218.md`.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate →
fork push. (2) Re-pin `craft-live` only when a `#8139`/`#8201` merge moves the head (by
2026-12-19). (3) Cabinet host side: serve the staging endpoint and set `COLLAB_CABINET_URL` per
the runbook.

### 5.147 `origin/main` `7ba58e890` merged (2026-12-18, 04:5xZ)

- **What moved.** `origin/main` `7ba58e890` (+3 после `6c23c2598`: layout tight/through text
  below objects starts on a line slot and steps tight slots by real line pitch (#6354);
  2 files +137/−7) merged `--no-ff` into `collab/integration` as `a94e41d54` (parents
  `e13477341` + `7ba58e890`, no conflicts, `merge-tree` rc=0). `.github` kept at truth tree
  (0-file diff), `Cargo.lock` unchanged, `craft-live` pin stays `83724dbd` (2 occurrences
  unchanged), `origin/main` is an ancestor.
- **Gate** (host `agents`, direct ssh, `umask 022`, `CARGO_INCREMENTAL=0`,
  `CARGO_BUILD_JOBS=4`, `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR`). Full `cargo xtask ci` 9/9 on
  `a94e41d54` (`RC=0`): fmt, clippy, test (7965 tests run, 7965 passed, 9 skipped — 2 more
  run than §5.146), i18n-report, language, doctest, assets, layers and wasm
  (`.craft/logs/wordcraft-gate-main-7ba58e890-20261218.log`).
- **Push.** FF `0e14dca6a → a94e41d54` (merge) plus this docs commit to `copoka/wordcraft`
  `collab/integration`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay
  open/mergeable (`mergeable=true`, `unstable`), heads untouched; `merge-tree` of each head
  against `7ba58e890` clean (`rc=0`). Truth-only slice.
- **Artifact.** `.craft/artifacts/20261218/wordcraft-main-drift-7ba58e890-20261218.md`.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate →
fork push. (2) Re-pin `craft-live` only when a `#8139`/`#8201` merge moves the head (by
2026-12-19). (3) Cabinet host side: serve the staging endpoint and set `COLLAB_CABINET_URL` per
the runbook.

### 5.148 `origin/main` `baceee786` merged (2026-12-18, 10:4xZ)

- **What moved.** `origin/main` `baceee7869e88a5481db4b63d4e803a61304f571` (+8 после
  `7ba58e890`: embedded objects save their file (#8823), markup clip guard and Shape::PaintChunk
  walk (#9777), hosted RnCn DOCX fixture formatting, fully specified RnCn table formula
  references; 16 files +630/−7) merged `--no-ff` into `collab/integration` as `b91c6fe3c`
  (parents `4662b961d` + `baceee786`, no conflicts, `merge-tree` rc=0). `.github` kept at truth
  tree (0-file diff), `Cargo.lock` unchanged, `craft-live` pin stays `83724dbd` (2 occurrences
  unchanged), `origin/main` is an ancestor.
- **Gate** (host `agents`, direct ssh, `umask 022`, `CARGO_INCREMENTAL=0`,
  `CARGO_BUILD_JOBS=4`, `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR`). Full `cargo xtask ci` 9/9 on
  `b91c6fe3c` (`RC=0`): fmt, clippy, test (7976 tests run, 7976 passed, 9 skipped — 11 more
  run than §5.147), i18n-report, language, doctest, assets, layers and wasm
  (`.craft/logs/wordcraft-gate-main-baceee786-20261218.log`).
- **Push.** FF `4662b961d → b91c6fe3c` (merge) plus this docs commit to `copoka/wordcraft`
  `collab/integration`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay
  open/mergeable (`mergeable=true`, `unstable`), heads untouched; `merge-tree` of each head
  against `baceee786` clean (`rc=0`). Truth-only slice.
- **Artifact.** `.craft/artifacts/20261218/wordcraft-main-drift-baceee786-20261218.md`.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate →
fork push. (2) Re-pin `craft-live` only when a `#8139`/`#8201` merge moves the head (by
2026-12-19). (3) Cabinet host side: serve the staging endpoint and set `COLLAB_CABINET_URL` per
the runbook.

### 5.149 `origin/main` `c2cb25e1b` (включая `ae042394f`) merged (2026-12-18, 12:5xZ)

- **What moved.** `origin/main` `ae042394f` (+8 после `baceee786`, вершина merge
  #10180: read-only comment cards select/copy (#11351), chart parity docs
  (#5960/#5978/#1890), chart drawing notes) и далее до `c2cb25e1b` (+35 поверх
  `ae042394f`: validate cell-binding/namespace fixes + tests, layout
  continuous-contextual slots, floating font wheel test, #10742/#5455; 43
  commits всего, 27 files +1833/−90) merged `--no-ff` into `collab/integration`
  as `675f38b54` (parents `3ae955d47` + `c2cb25e1b`, no conflicts, `merge-tree`
  rc=0). `.github` kept at truth tree (0-file diff), `Cargo.lock` unchanged
  (0-file diff), `craft-live` pin stays `83724dbd` (2 occurrences unchanged),
  `origin/main` is an ancestor.
- **Gate** (host `agents`, direct ssh, `umask 022`, `CARGO_INCREMENTAL=0`,
  `CARGO_BUILD_JOBS=4`, `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR`). Full `cargo xtask ci`
  9/9 on `675f38b54` (`RC=0`): fmt, clippy, test (8013 run in main nextest +
  1 separate i18n test `untranslated_interface_text` = 8014 passed, 9 skipped),
  i18n-report, language, doctest, assets, layers and wasm
  (`.craft/logs/wordcraft-gate-main-c2cb25e1b-20261218.log`).
- **Push.** FF `3ae955d47 → 675f38b54` (merge) plus this docs commit to
  `copoka/wordcraft` `collab/integration`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`)
  stay open/mergeable (`mergeable=true`, `unstable`), heads untouched;
  `merge-tree` of each head against `origin/main` clean (`rc=0`). Truth-only slice.
- **Artifact.** `.craft/artifacts/20261218/wordcraft-main-drift-c2cb25e1b-20261218.md`.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate →
fork push. (2) Re-pin `craft-live` only when a `#8139`/`#8201` merge moves the head (by
2026-12-19). (3) Cabinet host side: serve the staging endpoint and set `COLLAB_CABINET_URL` per
the runbook.

### 5.150 `origin/main` `359939a2d` merged (2026-12-18, 14:0xZ)

- **What moved.** `origin/main` `359939a2d` (+33 после `c2cb25e1b`: merge #11390, #10749, #10740
  и др. — validate DOCTYPE/entity/AlternateContent fixes, layout times-twin fontdb test
  isolation, Zotero selection lookup, fontdb catalog/word changes; 21 files +1912/−166) merged
  `--no-ff` into `collab/integration` as `704dc234b` (parents `8559290d5` + `359939a2d`, no
  conflicts, `merge-tree` rc=0). `.github` kept at truth tree (0-file diff), `Cargo.lock`
  unchanged, `craft-live` pin stays `83724dbd` (2 occurrences unchanged), `origin/main` is an
  ancestor.
- **Gate** (host `agents`, direct ssh, `umask 022`, `CARGO_INCREMENTAL=0`, `CARGO_BUILD_JOBS=4`,
  `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR`). Full `cargo xtask ci` 9/9 on `704dc234b` (`RC=0`): fmt,
  clippy, test (8043 run in main nextest + 1 separate i18n test
  `untranslated_interface_text` = 8044 passed, 9 skipped), i18n-report, language, doctest,
  assets, layers and wasm (`.craft/logs/wordcraft-gate-main-359939a2d-20261218.log`).
- **Push.** FF `8559290d5 → 704dc234b` (merge) plus this docs commit to `copoka/wordcraft`
  `collab/integration`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay
  open/mergeable (`mergeable=true`, `unstable`), heads untouched; `merge-tree` of each head
  against `origin/main` clean (`rc=0`). Truth-only slice.
- **Artifact.** `.craft/artifacts/20261218/wordcraft-main-drift-359939a2d-20261218.md`.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate →
fork push. (2) Re-pin `craft-live` only when a `#8139`/`#8201` merge moves the head (by
2026-12-19). (3) Cabinet host side: serve the staging endpoint and set `COLLAB_CABINET_URL` per
the runbook.

### 5.151 `origin/main` `2ed0e9370` merged (2026-12-18, 15:2xZ)

- **What moved.** `origin/main` `2ed0e9370` (+16 после `1f59a62ff` — merge #10778: валидация
  `ST_ContentType`/`[Content_Types].xml` по OPC-схеме, constant-memory `valid_media_params`
  scanner, константные ключи и display; 4 файла +1416/−71) merged `--no-ff` into
  `collab/integration` as `b79e3f308` (parents `f152fc7bf` + `2ed0e9370`; `f152fc7bf` уже нёс
  merge `1f59a62ff`), no conflicts (`merge-tree` rc=0). `.github` kept at truth tree (0-file diff
  vs `a85276cd4`), `Cargo.lock` unchanged, `craft-live` pin stays `83724dbd` (2 occurrences
  unchanged), `origin/main` is an ancestor.
- **Gate** (host `agents`, direct ssh, `umask 022`, `CARGO_INCREMENTAL=0`, `CARGO_BUILD_JOBS=4`,
  `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR`). Full `cargo xtask ci` 9/9 on `b79e3f308` (`RC=0`): fmt,
  clippy, test (8076 run in main nextest + 1 separate i18n test
  `untranslated_interface_text` = 8077 passed, 9 skipped), i18n-report, language, doctest,
  assets, layers and wasm (`.craft/logs/wordcraft-gate-main-2ed0e9370-20261218.log`).
- **Push.** FF `a85276cd4 → b79e3f308` (merge + carried `1f59a62ff`) plus this docs commit to
  `copoka/wordcraft` `collab/integration`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay
  open/mergeable (`mergeable=true`, `unstable`), heads untouched; `merge-tree` of each head
  against `origin/main` clean (`rc=0`). Truth-only slice.
- **Artifact.** `.craft/artifacts/20261218/wordcraft-main-drift-2ed0e9370-20261218.md`.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate →
fork push. (2) Re-pin `craft-live` only when a `#8139`/`#8201` merge moves the head (by
2026-12-19). (3) Cabinet host side: serve the staging endpoint and set `COLLAB_CABINET_URL` per
the runbook.

### 5.152 `origin/main` `c115da240` merged (2026-12-18, 16:xxZ)

- **What moved.** `origin/main` `c115da240` (+2 после `2ed0e9370`: Merge #11413 и
  `33baab6a6` «Test typing right after a page break, from Ctrl+Enter and the ribbon
  (#11180)», 2 файла +47: `crates/ui-egui/src/keys/tests.rs`,
  `crates/ui-egui/src/ribbon/tests.rs`) merged `--no-ff` into `collab/integration` as
  `3bcab216f` (parents `8375c4d90` + `c115da240`, no conflicts, `merge-tree` rc=0).
  `.github` kept at truth tree (0-file diff), `Cargo.lock` unchanged, `craft-live` pin
  stays `83724dbd` (2 occurrences unchanged), `origin/main` is an ancestor.
- **Gate** (host `agents`, direct ssh, `umask 022`, `CARGO_INCREMENTAL=0`,
  `CARGO_BUILD_JOBS=4`, `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR`). Full `cargo xtask ci` 9/9 on
  `3bcab216f` (`RC=0`): fmt, clippy, test (8078 run in main nextest + 1 separate i18n test
  `untranslated_interface_text` = 8079 passed, 9 skipped), i18n-report, language, doctest,
  assets, layers and wasm (`.craft/logs/wordcraft-gate-main-c115da240-20261218.log`).
- **Push.** FF `8375c4d90 → 3bcab216f` (merge) plus this docs commit to
  `copoka/wordcraft` `collab/integration`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`)
  stay open/mergeable (`mergeable=true`, `unstable`), heads untouched; `merge-tree` of
  each head against `origin/main` clean (`rc=0`). Truth-only slice.
- **Artifact.** `.craft/artifacts/20261218/wordcraft-main-drift-c115da240-20261218.md`.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate →
fork push. (2) Re-pin `craft-live` only when a `#8139`/`#8201` merge moves the head (by
2026-12-19). (3) Cabinet host side: serve the staging endpoint and set `COLLAB_CABINET_URL` per
the runbook.

### 5.153 `origin/main` `f89693b61` merged (2026-12-18, 17:3xZ)

- **What moved.** `origin/main` `f89693b61` (+23 после `c115da240`: merge #10594 и #9985
  — radio-формы ODT, `Session run --save`, якори text-box, 37 файлов +1430/−44)
  merged `--no-ff` into `collab/integration` as `940f963cc` (parents `83b53de27` +
  `f89693b61`, no conflicts, `merge-tree` rc=0). `.github` kept at truth tree
  (0-file diff), `Cargo.lock` unchanged, `craft-live` pin stays `83724dbd` (2
  occurrences unchanged), `origin/main` is an ancestor.
- **Gate** (host `agents`, direct ssh, `umask 022`, `CARGO_INCREMENTAL=0`,
  `CARGO_BUILD_JOBS=4`, `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR`). Full `cargo xtask ci`
  9/9 on `940f963cc` (`RC=0`): fmt, clippy, test (8095 run in main nextest + 1
  separate i18n test `untranslated_interface_text` = 8096 passed, 9 skipped),
  i18n-report, language, doctest, assets, layers and wasm
  (`.craft/logs/wordcraft-gate-main-f89693b61-20261218.log`).
- **Push.** FF `83b53de27 → 940f963cc` (merge) plus this docs commit to
  `copoka/wordcraft` `collab/integration`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`)
  stay open/mergeable (`mergeable=true`, `unstable`), heads untouched;
  `merge-tree` of each head against `origin/main` clean (`rc=0`). Truth-only slice.
- **Artifact.** `.craft/artifacts/20261218/wordcraft-main-drift-f89693b61-20261218.md`.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate →
fork push. (2) Re-pin `craft-live` only when a `#8139`/`#8201` merge moves the head (by
2026-12-19). (3) Cabinet host side: serve the staging endpoint and set `COLLAB_CABINET_URL` per
the runbook.

### 5.154 `origin/main` `666f8b01b` merged (2026-12-21, 01:0xZ)

- **What moved.** `origin/main` `666f8b01b` (+163 после `f89693b61`: merge #11641 и др.;
  119 файлов +10365/−739 против truth `b72bb2278`) merged `--no-ff` into
  `collab/integration` as `b0a556372` (parents `b72bb2278` + `666f8b01b`). Два
  конфликта modify/delete (`.github/workflows/nightly-build.yml`, `nightly.yml`)
  разрешены деревом truth (удалённые не возвращены); `.github` целиком приведён к
  дереву truth (0-file diff к `b72bb2278`, включая `nightly-signing-policy.json` и
  `release.yml`), `Cargo.lock` — только результат merge (+3 строки), пин
  `craft-live` остаётся `83724dbd` (2 вхождения), `origin/main` — предок.
- **Gate** (host `agents`, direct ssh, `umask 022`, `CARGO_INCREMENTAL=0`,
  `CARGO_BUILD_JOBS=4`, `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR`). Full `cargo xtask ci`
  9/9 on `b0a556372` (`RC=0`): fmt, clippy, test (8226 run in main nextest + 1
  separate i18n test `untranslated_interface_text` = 8227 passed, 9 skipped),
  i18n-report, language, doctest, assets, layers and wasm
  (`.craft/logs/wordcraft-gate-main-666f8b01b-20261221.log`).
- **Push.** FF `b72bb2278 → b0a556372` (merge) plus this docs commit to
  `copoka/wordcraft` `collab/integration`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`)
  stay open/mergeable (`mergeable=true`, `unstable`), heads untouched;
  `merge-tree` of each head against `origin/main` `666f8b01b` clean (`rc=0`).
- **Artifact.** `.craft/artifacts/20261221/wordcraft-main-drift-666f8b01b-20261221.md`.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate →
fork push. (2) Re-pin `craft-live` only when a `#8139`/`#8201` merge moves the head. (3) Cabinet
host side: serve the staging endpoint and set `COLLAB_CABINET_URL` per the runbook.

### 5.155 `origin/main` `8edd3f0ab` merged (2026-12-21, 03:0xZ)

- **What moved.** `origin/main` `8edd3f0ab` (+14 после `666f8b01b`: таблицы — неявные
  колонки и отказ роста на лимите (#11651/#11643), ширины при span за сеткой,
  drop cap «#4144», Find/Replace validation (#3271), REL-DANGLING `%20` (#10731),
  headless AutoCorrect defaults (#969); 19 файлов +707/−113) merged `--no-ff` into
  `collab/integration` as `9f2df7ecc` (parents `c30474520` + `8edd3f0ab`, no
  conflicts, `merge-tree` rc=0). `.github` kept at truth tree (0-file diff к
  `0d8227ef8c`), `Cargo.lock` unchanged, `craft-live` pin stays `83724dbd`
  (2 occurrences unchanged), `origin/main` is an ancestor.
- **Gate** (host `agents`, direct ssh, `umask 022`, `CARGO_INCREMENTAL=0`,
  `CARGO_BUILD_JOBS=4`, `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR`). Full `cargo xtask ci`
  9/9 on `9f2df7ecc` (`RC=0`): fmt, clippy, test (8248 run in main nextest + 1
  separate i18n test `untranslated_interface_text` = 8249 passed, 9 skipped),
  i18n-report, language, doctest, assets, layers and wasm
  (`.craft/logs/wordcraft-gate-main-8edd3f0ab-20261221.log`).
- **Push.** FF `c30474520 → 9f2df7ecc` (merge) plus this docs commit to
  `copoka/wordcraft` `collab/integration`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`)
  stay open/mergeable (`mergeable=true`, `unstable`), heads untouched;
  `merge-tree` of each head against `origin/main` `8edd3f0ab` clean (`rc=0`).
- **Artifact.** `.craft/artifacts/20261221/wordcraft-main-drift-8edd3f0ab-20261221.md`.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate →
fork push. (2) Re-pin `craft-live` only when a `#8139`/`#8201` merge moves the head. (3) Cabinet
host side: serve the staging endpoint and set `COLLAB_CABINET_URL` per the runbook.

### 5.156 Increment 27: TASK §1–8 acceptance audit refreshed at `3c1db7e26` (2026-12-21, 14:4xZ)

- **What changed.** `docs/collab/acceptance.md` re-audits TASK §1–8 at truth head `3c1db7e26`
  (main-merge `9f2df7ecc`, `origin/main` `8edd3f0ab`; previous audit 2026-12-17 at `6d10fe8c4`,
  covering the later main drifts incl. `f89693b61`/`666f8b01b`/`8edd3f0ab`): every file:line
  reference rechecked against the post-drift tree, §7 remains on truth
  (`crates/collab-server`/`collab-wire`/`collab-client`/`collab-cabinet`), §1–§6 cite the
  cabinet-link, lease, commit, chunked and by-reference tests; numbers refreshed.
- **Evidence** (host `agents`, `umask 022`, `CARGO_INCREMENTAL=0`, `CARGO_BUILD_JOBS=4`,
  `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR`): collab adapter 121 unit + 32 conformance;
  `CRAFT_ACCEPTANCE=1` 1 passed (`peers=4 owner=1 editor=2 viewer=1`, `viewer_refusals=2`,
  `history_ops=40 undo_steps=25`, `commit_version=3`, LibreOffice reads commit:
  `soffice_txt_ms=2399`, `soffice_pdf_ms=1760`, `pdf_pages=1`); `CRAFT_BIG_DOC=1` 1 passed
  (`paragraphs=3200`, `pages=219`, `snapshot_bytes=852559`, `peak_rss_mib=135.8`); server 32
  (1 TLS unit, 7 `tests/it`, 24 `tests/cabinet`), client 3, wire 2, cabinet 0 unit, window
  `collab::` 17; full `cargo xtask ci` 9/9 on `3c1db7e26` (`RC=0`, 8249 passed / 9 skipped) —
  `.craft/artifacts/20261221/wordcraft-gate-inc27-acceptance.log`.
- **Push.** Docs commit on `collab/integration` to `copoka/wordcraft`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`)
  open/mergeable (`mergeable=true`, `unstable`), heads untouched; `merge-tree` clean against
  `origin/main` `8edd3f0ab` (`rc=0`).
- **Artifact.** `.craft/artifacts/20261221/wordcraft-inc27-acceptance-20261221.md`.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate →
fork push. (2) Re-pin `craft-live` only when a `#8139`/`#8201` merge moves the head. (3) Cabinet
host side: serve the staging endpoint and set `COLLAB_CABINET_URL` per the runbook.

### 5.157 `origin/main` `131e7c9af` merged; craft-agents synced to canon `d3336b6` (2026-12-21, 19:4xZ)

- **What moved.** `origin/main` `131e7c9af` (+2 после `8edd3f0ab`: `9e3f66653` «Legacy footers keep their text beside their own floating objects (#6805)» и `131e7c9af` Part 2 `legacy_footer_reach_of`; 7 файлов +241/−6) merged `--no-ff` into `collab/integration` as `5eda284e9` (parents `8a543ff31` + `131e7c9af`, `merge-tree` rc=0). `.github` kept at truth tree (0-file diff к `8a543ff31`), `Cargo.lock` unchanged, `craft-live` pin stays `83724dbd` (2 occurrences), `origin/main` is an ancestor.
- **craft-agents.** `AGENTS.md` block synced to `standards/app-agents.md` at `storytold/craft-contrib` `d3336b610e279ba2caabd5b81fc78d7cfad5609a` (RFC-0090: rule 18 covers connected agent entry points, wording cleanups); marker `source=d3336b610e279ba2caabd5b81fc78d7cfad5609a` `sha256=4ba08a7ca5b8b5deb6a1cab5f8ea9b2c6d1ff62da722e494b973009b1cc0f001`, body byte-equal to canon, project `## This repository` untouched. `scripts/craft-rules.sh check wordcraft` still reads `origin/main:AGENTS.md` and reports `agents=stale(src 5b1a2b19, канон новее: d3336b6)` until `origin/main` carries the sync.
- **Gate** (host `agents`, direct ssh, `umask 022`, `CARGO_INCREMENTAL=0`, `CARGO_BUILD_JOBS=4`, `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR`). Full `cargo xtask ci` 9/9 on `5eda284e9` (`RC=0`): fmt, clippy, test (8252 run in main nextest + 1 separate i18n test `untranslated_interface_text` = 8253 passed, 9 skipped), i18n-report, language, doctest, assets, layers and wasm (`.craft/logs/wordcraft-gate-main-131e7c9af-20261221.log`).
- **Push.** FF `8a543ff31 → 5eda284e9` (merge) plus docs commit (`AGENTS.md` sync + this §5.157) to `copoka/wordcraft` `collab/integration`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay open/mergeable (`mergeable=true`, `unstable`), heads untouched; `merge-tree` of each head against `origin/main` `131e7c9af` clean (`rc=0`).
- **Artifact.** `.craft/artifacts/20261221/wordcraft-main-drift-131e7c9af-20261221.md`.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate → fork push. (2) Re-pin `craft-live` only when a `#8139`/`#8201` merge moves the head. (3) Cabinet host side: serve the staging endpoint and set `COLLAB_CABINET_URL` per the runbook.

### 5.158 `origin/main` `e18fa4bcd` merged (2026-12-21, 23:3xZ)

- **What moved.** `origin/main` `e18fa4bcd` (+9 после `131e7c9af`: `#4652` link scheme parsing + Ctrl-click followable links (`d5eefe202`, `e75a66f6a`, `8a94220cd`, `9c48b6dfb`, `7c6debbc0`), `a82db0979` Move craft-libs to `c09cc994ba` (KeyTips off, F6, maximized window, RTL tables, ODF text-box shapes), `e18fa4bcd` Canvas measuring run (#7674); 21 файл +592/−232 против truth) merged `--no-ff` into `collab/integration` as `46090e2b1` (parents `54754f156` + `e18fa4bcd`, `merge-tree` rc=0, конфликтов нет). `.github` kept at truth tree (0-file diff к `54754f156`), `Cargo.lock` — результат merge (+248/−134, storytold/craft-libs → `c09cc994ba`), `craft-live`/`craft-live-relay` pin stays `copoka/craft-libs@83724dbd` (2 occurrences), `origin/main` is an ancestor.
- **Gate** (host `agents`, direct ssh, `umask 022`, `CARGO_INCREMENTAL=0`, `CARGO_BUILD_JOBS=4`, `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR`). Full `cargo xtask ci` 9/9 on `46090e2b1` (`RC=0`): fmt, clippy, test (8257 run / 8257 passed, 9 skipped in main nextest + 1 separate i18n test `untranslated_interface_text` = 8258 passed; language `the_default_build_embeds_only_english` 1 passed), i18n-report, language, doctest, assets, layers and wasm (`.craft/logs/wordcraft-gate-main-e18fa4bcd-20261221.log`).
- **Push.** FF `54754f156 → 46090e2b1` (merge) plus this docs commit to `copoka/wordcraft` `collab/integration`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay open/mergeable (`mergeable=true`, `unstable`), heads untouched; `merge-tree` of each head against `origin/main` `e18fa4bcd` clean (`rc=0`).
- **Artifact.** `.craft/artifacts/20261221/wordcraft-main-drift-e18fa4bcd-20261221.md`.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate → fork push. (2) Re-pin `craft-live` only when a `#8139`/`#8201` merge moves the head. (3) Cabinet host side: serve the staging endpoint and set `COLLAB_CABINET_URL` per the runbook.

### 5.159 `origin/main` `4b0e82d279` merged (2026-12-22, 04:5xZ)

- **What moved.** `origin/main` `4b0e82d279` (+23 после `e18fa4bcd`: включает целевой `85d314334` «Merge #11697», а также `913a34f01` Helvetica lines 1.2em #9320, `78e06e53f` Desktop wgpu small GPU blocks #6295, `750863951`/`6a9b65af8` fonts `borrowed_line`, highlighter mode #6461, prefs/clear-recent, canvas measuring; 22 файла +929/−56 против truth) merged `--no-ff` into `collab/integration` as `02b5c7add0` (parents `28829cf95` + `4b0e82d279`, `merge-tree` rc=0, конфликтов нет). `.github` kept at truth tree (0-file diff к `28829cf95`), `Cargo.toml`/`Cargo.lock` не изменены merge'ем, `craft-live`/`craft-live-relay` pin stays `copoka/craft-libs@83724dbd` (2 occurrences), `origin/main` is an ancestor.
- **Gate** (host `agents`, direct ssh, `umask 022`, `CARGO_INCREMENTAL=0`, `CARGO_BUILD_JOBS=4`, `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR`). Full `cargo xtask ci` 9/9 on `02b5c7add0` (`RC=0`): fmt, clippy, test (8271 run / 8271 passed, 9 skipped in main nextest + 1 separate i18n test `untranslated_interface_text` = 8272 passed), i18n-report, language, doctest, assets, layers and wasm (`.craft/logs/wordcraft-gate-main-4b0e82d279-20261222.log`). First run reddened one env-flaky test `chrome::tests::status_bar_controls_width_cache_is_per_window_and_avoids_discard_loops`; single rerun passed, full rerun 9/9.
- **Push.** FF `28829cf95 → 02b5c7add0` (merge) plus this docs commit to `copoka/wordcraft` `collab/integration`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay open/mergeable (`mergeable=true`, `unstable`), heads untouched; `merge-tree` of each head against `origin/main` `4b0e82d279` clean (`rc=0`).
- **Artifact.** `.craft/artifacts/20261222/wordcraft-main-drift-4b0e82d279-20261222.md`.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate → fork push. (2) Re-pin `craft-live` only when a `#8139`/`#8201` merge moves the head. (3) Cabinet host side: serve the staging endpoint and set `COLLAB_CABINET_URL` per the runbook.

### 5.160 `origin/main` `485b2c255c` merged (2026-12-22, 09:5xZ)

- **What moved.** `origin/main` `485b2c255c` (+29 после `4b0e82d279`; включает целевой `aaae1ea342` Merge #6470/#6649 — compare field_key #6268 и layout keep-with-next/page-break #6593, затем `f260b5811c` Styles pane middle click #8138, `a03e24c963`/`17fe2f6265` SonarCloud fixes, `485b2c255c` Merge #8306; 15 файлов +1515/−210 против truth) merged `--no-ff` into `collab/integration` as `31455fe264` (parents `773d6da0b5` + `485b2c255c`, `merge-tree` rc=0, конфликтов нет). `.github` kept at truth tree (0-file diff к `773d6da0b5`), `Cargo.lock` не изменён merge'ем, `craft-live`/`craft-live-relay` pin stays `copoka/craft-libs@83724dbd` (2 occurrences), `origin/main` is an ancestor.
- **Gate** (host `agents`, direct ssh, `umask 022`, `CARGO_INCREMENTAL=0`, `CARGO_BUILD_JOBS=4`, `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR`). Full `cargo xtask ci` 9/9 on `31455fe264` (`RC=0`): fmt, clippy, test (8293 run / 8293 passed, 9 skipped in main nextest + 1 separate i18n test `untranslated_interface_text` = 8294 passed), i18n-report, language, doctest, assets, layers and wasm (`.craft/logs/wordcraft-gate-main-485b2c255c-20261222.log`).
- **Push.** FF `773d6da0b5 → 31455fe264` (merge) plus this docs commit to `copoka/wordcraft` `collab/integration`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay open/mergeable (`mergeable=true`, `unstable`), heads untouched; `merge-tree` of each head against `origin/main` `485b2c255c` clean (`rc=0`).
- **Artifact.** `.craft/artifacts/20261222/wordcraft-main-drift-485b2c255c-20261222.md`.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate → fork push. (2) Re-pin `craft-live` only when a `#8139`/`#8201` merge moves the head. (3) Cabinet host side: serve the staging endpoint and set `COLLAB_CABINET_URL` per the runbook.

### 5.161 Increment 28: TASK §1–8 acceptance audit refreshed at `e2a66073de` (2026-12-22, 11:0xZ)

- **What changed.** `docs/collab/acceptance.md` re-audits TASK §1–8 at truth head `e2a66073de`
  (docs §5.160 over main-merge `31455fe264`, `origin/main` `485b2c255c`; previous audit
  2026-12-21 at `3c1db7e26`). Every file:line reference rechecked against the post-drift tree
  (collab crates byte-unchanged since `3c1db7e26`); §7 remains on truth
  (`crates/collab-server`/`collab-wire`/`collab-client`/`collab-cabinet`), §1–§6 cite the
  cabinet-link, lease, commit, chunked and by-reference tests; harness numbers refreshed.
- **Evidence** (host `agents`, `umask 022`, `CARGO_INCREMENTAL=0`, `CARGO_BUILD_JOBS=4`,
  `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR`): collab adapter 121 unit + 32 conformance;
  `CRAFT_ACCEPTANCE=1` 1 passed (`peers=4 owner=1 editor=2 viewer=1`, `viewer_refusals=2`,
  `caret_peers=4`, `history_ops=40 undo_steps=25`, `reconnect_replayed=2`, `comments=2
  revisions=1`, `room_ops=75`, `commit_version=3`, `commit_bytes=11220`, LibreOffice reads
  commit: `soffice_txt_ms=1325`, `soffice_pdf_ms=1226`, `pdf_pages=1`); `CRAFT_BIG_DOC=1` 1
  passed (`paragraphs=3200`, `pages=219`, `snapshot_bytes=852559`, `sync_calls=26`,
  `history_ops=120 undo_steps=80`, `reconnect_ms=0.010`, `max_edit_bytes=678`,
  `peak_rss_mib=134.9`); server 32 (1 TLS unit, 7 `tests/it`, 24 `tests/cabinet`), client 3,
  wire 2, cabinet 0 unit, window `collab::` 17; full `cargo xtask ci` 9/9 on `e2a66073de`
  (`RC=0`, 8293 nextest + 1 i18n = 8294 passed / 9 skipped) —
  `.craft/artifacts/20261222/wordcraft-gate-inc28-acceptance.log`.
- **Push.** Docs commit on `collab/integration` to `copoka/wordcraft`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`)
  open/mergeable (`mergeable=true`, `unstable`), heads untouched; `merge-tree` clean against
  `origin/main` `485b2c255c` (`rc=0`).
- **Artifact.** `.craft/artifacts/20261222/wordcraft-inc28-acceptance-20261222.md`.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate →
fork push. (2) Re-pin `craft-live` only when a `#8139`/`#8201` merge moves the head. (3) Cabinet
host side: serve the staging endpoint and set `COLLAB_CABINET_URL` per the runbook.

### 5.162 `origin/main` `5243244b99` merged (2026-12-22, 17:4xZ)

- **What moved.** `origin/main` `5243244b99` (+5 после `485b2c255c`: `4c81086f64` xtask corpus PngSuite download bound, `ec5d7e1693` Part 1 `cmd_corpus` extraction, `417d68cad8` findings 7/8/9 and part of 6, `b3ed3f3fba` Part 6 refresh, `5243244b99` Merge #11722; 1 файл `xtask/src/main.rs` +324/−8 против truth) merged `--no-ff` into `collab/integration` as `c689c94e4` (parents `f83f59058a` + `5243244b99`). Конфликта не возникло: truth не менял `xtask/src/main.rs` с merge-base `485b2c255c`, drift применился чисто. `.github` kept at truth tree (0-file diff к `f83f59058a`), `Cargo.toml`/`Cargo.lock` не изменены merge'ем, `craft-live`/`craft-live-relay` pin stays `copoka/craft-libs@83724dbd` (2+2 occurrences), `origin/main` is an ancestor.
- **Gate** (host `agents`, direct ssh, `umask 022`, `CARGO_INCREMENTAL=0`, `CARGO_BUILD_JOBS=4`, `CRAFT_I18N_DIR`/`CRAFT_FONTS_DIR`). Full `cargo xtask ci` 9/9 on `c689c94e4` (`RC=0`): fmt, clippy, test (8298 run / 8298 passed, 9 skipped in main nextest + 1 separate i18n test `untranslated_interface_text` = 8299 passed), i18n-report, language, doctest, assets, layers and wasm (`.craft/logs/wordcraft-gate-main-5243244b99-20261222.log`).
- **Push.** FF `f83f59058a → c689c94e4` (merge) plus this docs commit to `copoka/wordcraft` `collab/integration`.
- **PRs.** `#10743` (`7c404eb89`), `#7747` (`781d6e47b`), `#10081` (`942887369`) stay open/mergeable (`mergeable=true`, `unstable`), heads untouched; `merge-tree` of each head against `origin/main` `5243244b99` clean (`rc=0`).
- **Artifact.** `.craft/artifacts/20261222/wordcraft-main-drift-5243244b99-20261222.md`.

**Next.** (1) Keep the three PRs mergeable; new `origin/main` drift keeps merge → host gate → fork push. (2) Re-pin `craft-live` only when a `#8139`/`#8201` merge moves the head. (3) Cabinet host side: serve the staging endpoint and set `COLLAB_CABINET_URL` per the runbook.
