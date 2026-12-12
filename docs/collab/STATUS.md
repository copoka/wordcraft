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
