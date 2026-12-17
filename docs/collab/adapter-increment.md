# The first adapter increment: the session seam and its five cases

`crates/collab-adapter` is where a WordCraft document meets a live session. It is the first
increment of the adapter path RFC-0020 sets out: the shared layer owns the contracts, each
application owns an adapter of its own pull request, and the app's document is edited only through
its own primitives.

## Why the seam is app-side for now

RFC-0020's landing order puts the live-session contract in a crate beside `craft-cloud`, with the
in-process mock and the degrade-to-absent tests, before any backend or app adapter. That crate does
not exist yet — the storage contract (`crates/cloud`, `crates/cloud-local`) and the presence
control (`crates/ui/src/presence.rs`) are there, the session, the invites, the conversation and the
`Texts` boundary are not. The gap is written up in storytold/craft-libs#3235.

So this crate names the seam itself, in the RFC's vocabulary, and nothing else:

- it carries **no wire type**: no envelope, no message kind, no encoding, no operation id space on
  the wire. The payload the seam passes is the application's own `Edit`, and a backend may put
  anything it likes on the socket;
- it does **not** pin an unmerged revision: the branch is cut from `origin/main` and the
  `craft-libs` revision under it is unchanged;
- when the shared trait lands, it replaces `seam::Session`, a thin `impl` delegates to the backend
  below it, and the document half (`ids`, `edit`, `session`) does not change. That is why the seam
  goes first.

## What the increment holds

| module | lines | what it does |
|---|---|---|
| `seam` | 170 | the trait: join at a role and a sequence point, ordered submission against the version applied, the operations after that version, presence per peer, the text a removal orphaned. `RefusalCode` says why a submission did not land. |
| `ids` | 680 | session node ids: every node of every story — a body or part block, a table row, a cell and the paragraphs inside it — numbered alike on every replica; a peer's own ids minted in the space the relay grants it (RFC-0020 constraint 3); paths rebased by id after a structural edit; a gone id is refused, never re-pointed. |
| `edit` | 2049 | the edits — text, a fragment, a paragraph or block, formatting, table geometry, a list, a comment, a tracked change — applied through the document's own primitives; each reports the inverse a per-user undo stack stores; every refusal is decided before the document changes. |
| `relay` | 410 | the in-process backend the cases run against: one sequence number that outlives a peer's handle, the journal a reconnect replays, one authoritative role per peer, presence latest-wins, and scope locks: the last version that wrote a paragraph or a table's shape refuses an edit built before it as `Stale`, never applied out of order. |
| `session` | 447 | a replica: joins, applies what the relay sequenced in that order, submits against the version it applied, replays only the tail on reconnect, rebuilds from the document only when the journal refuses the point, refuses a viewer before a submission leaves the process, and mints the ids and part/comment/list definitions an edit carries. |

The document model is `wordcraft_doc::Document`; nothing here re-encodes a part it does not model.
The first four increments addressed the body only: part stories (footnotes, text boxes, comments)
are not re-encoded, an object that a session or an undo carries keeps the story id it had, and a
part the model does not read still round-trips byte for byte. Increment 5 addresses the parts that
are stories, so a footnote or a text box is typed into like a body paragraph.

## The first five cases (`tests/conformance.rs`)

| case | what it shows |
|---|---|
| two clients converge and a late joiner catches up | two replicas edit different paragraphs and the same one (the second submission is refused `Stale`, synced and retried); a third joins afterwards, replays the journal and agrees byte for byte with both and with the relay's copy |
| a reconnect replays the journal it missed | one peer works on while the other is away; the returning peer asks for the version it applied and receives only the tail; it does not resubmit, and the journal length is unchanged. A peer asking for a point the journal cannot serve is told `Resync` |
| a structural edit against a text edit on the same scope | the text is sequenced first, then the paragraph is removed; every replica drops it the same way, the removed text does not resurrect the paragraph, and the text the second edit carried is handed back to its author through `Recovered` |
| a viewer is refused | the adapter refuses before the submission leaves the process *and* the backend refuses a submission that bypasses it; nothing is sequenced, the document does not move. Presence is published by the viewer and read latest-wins by the editor's participant list |
| a hundred-page document round-trips through `.docx` | 3000 paragraphs paginate at 100+ pages identically on both replicas and on the relay; a custom XML part related from the main part, which the model does not read, survives the session *and* the save byte for byte; the saved file opens with the edited text and the same pagination |

## What this increment does not restore

Two gaps were named here rather than fixed, because both need per-character or per-fragment data
that the first increment's payloads did not carry. The third increment (§ below) closed the first;
the second stays open:

- **An inverse restored text only.** The first increment's removal re-created the paragraph with
  default paragraph and character properties and without the non-text content the removal dropped;
  a deleted range's inverse re-inserted its characters without their formatting. Increment 3's
  fragment-carrying inverse replaced both.
- **Accepted typing that another peer's removal takes away is not in the recovery list.** The list
  holds the text of edits the relay *refused* (`Gone`): an insertion under a removed anchor, a text
  edit whose paragraph is gone. When a paragraph that already holds somebody's accepted typing is
  removed, every replica drops that typing — one visible result — and no recovery entry is made,
  because saying whose characters were dropped needs per-character authorship, which arrives with
  `Texts`.

## The second increment: formatting and table structure (2026-12-07)

The same seam, one step further into the document. `ids` addresses every node of the body, not
only the top-level blocks: a table, its rows, its cells and the paragraphs inside a cell each get an
id from the same document-order walk, so a text edit in a cell is an ordinary paragraph edit and a
table edit names the table by id. A structural edit shifts the paths of the container it happened
in and leaves every other id alone; a removed node's subtree is gone, and a late edit that names it
is `Gone`.

Four edits join the four of the first increment:

| edit | what it does | inverse |
|---|---|---|
| `SetFormat` | replaces a paragraph's runs, paragraph mark and/or paragraph properties with the values the author computed | exact: the previous runs, mark and props |
| `InsertRow` | inserts a row at a row index; the row's content and the ids of the row, its cells and their blocks travel with the edit | `RemoveRow` |
| `RemoveRow` | removes a row with its content; the removed row and freshly minted ids ride in the inverse | exact: the row comes back with its cells and text |
| `InsertColumn` | inserts a grid column; the ids of each created cell and its paragraph travel in row order | `RemoveColumn` |
| `RemoveColumn` | removes a grid column whose cells are empty, on a plain rectangular grid | exact: `InsertColumn` re-creates the same empty cells |

A run list must cover the paragraph's text exactly and end on character boundaries: a formatting
edit built on a text that has since changed is refused (`Mismatch`, relayed as `BadRequest`), and
nothing is sequenced. The relay's stale rule covers formatting too: a `SetFormat` and a text edit on
the same paragraph are ordered, and the one built on the older version is refused `Stale`.

What is deliberately not here, and why:

- **Merged cells, content-carrying column removal, merge and split.** Their restoration needs the
  fragment-carrying inverse (`collab-doc` on the collaboration branch). A half-restore that
  silently drops a cell's text is worse than a refusal, so the adapter refuses the operation
  (`Unsupported`) before the document changes.
- **Paragraph insertion and removal inside a cell.** A cell paragraph can be edited and formatted,
  but the two top-level paragraph edits still check for a top-level path. The ids and the walk are
  in place; the edit variant is a next-increment change.
- **Lists, parts, comments and tracked changes.** Lists and the fragment-carrying inverse arrive in
  increment 3; part stories, comments and tracked changes are still not edited by the adapter.

Conformance cases added (`tests/conformance.rs`): formatting crosses the relay and a run list that
does not cover the text is refused without a sequence number; two clients type in different cells,
a row insert lands on both and a cell keeps its id across the shift; a removed row comes back with
its content through its inverse on both replicas.

## The third increment: fragment-carrying inverses, lists and scope locks (2026-12-08)

The first gap of the first increment is closed and lists join the seam. The same document half,
three changes:

- **A deletion and a block removal restore everything, not only characters.** `Edit::DeleteRange`
  carries a `TextFragment` — the removed span's stored text, the runs clipped to it and the inline
  objects wholly inside it. Its inverse, `Edit::InsertFragment`, splices the fragment into the
  paragraph directly (not through a paste), so a picture, field, note reference or text-box anchor
  comes back with the formatting and the story id it had. `Edit::RemoveBlock`'s inverse is
  `Edit::InsertBlock`, carrying the removed block and the ids of every node inside it
  (`ids::block_node_paths`); a replay therefore mints no id and a restored table (or paragraph)
  keeps the identities the session knew. A deletion over an object is no longer refused.
- **Lists are document-level definitions, so the edit names one.** `Edit::ApplyList` carries the
  list id and abstract id it attaches to; `DocSession::list_target` reuses a list of the same
  `ListKind` (`Numbering::find_kind`) or computes the next free ids from the document at the
  caller's version. `ensure_list` creates the definition when it is absent and refuses `Stale` when
  another kind already took the id, so two peers never join different lists under one number. The
  inverse `Edit::RestoreList` puts every paragraph's previous numbering back and drops the
  definition it created when nothing else references it; its own inverse is the same `ApplyList`,
  so undo of an undo recreates the same list id. Lists on paragraphs that are gone are refused
  `Gone`, never re-pointed.
- **Scope locks formalise the ordering.** `Edit::scopes` names the paragraph a text, formatting,
  fragment or list edit depends on, and the table a positional row/column edit depends on. The
  relay keeps one map from scope to the last version that wrote it and refuses an edit built before
  that version as `Stale`; a block removed by an acknowledged structural edit is still checked
  first and answered `Gone`, so its text reaches the author's recovery list. The room lock is held
  for the whole submission, so the version guard is a logical lock: no interleaving inside an
  edit, and no half-applied command.

Parts are carried, not edited: an object restored by a fragment keeps its part id, a text box's
story is not re-adopted, and the hundred-page case still round-trips a custom XML part byte for
byte. Editing text inside a part story, merged cells and content-carrying column removal remain
below.

Tests: 38 unit (five new: block paths, a deleted object and its runs returning, a list's creation
and its inverse dropping it, a taken list id of another kind being `Stale`, and a redo recreating
the definition) and 9 conformance (the new one: two clients apply different list kinds and both
numbering tables converge, the relay's copy included).

## The fourth increment: merged cells, merge/split and paragraphs in a cell (2026-12-08)

The table shape that increment 2 refused is now modelled, and the column and paragraph edits reach
into it. Four changes, all through the document's own primitives:

- **A column removal carries its content.** `Edit::RemoveColumn` no longer asks for a plain grid of
  empty cells: a spanning cell shrinks instead of disappearing, a cell taken away loses its text,
  runs, inline objects and any nested table, and a row the removal empties is dropped. The inverse
  is the new `Edit::ReplaceTable`, carrying the table exactly as it was and the ids its nodes had,
  so merged cells, uneven widths and full cells restore without a half-state.
- **Merge and split are whole-table replacements.** `DocSession::merge_cells` and
  `DocSession::split_cell` compute the result with `Table::merge` / `Table::split_cell_grid` and
  submit it as `Edit::ReplaceTable`: the table keeps its own id, the author mints an id for every
  node inside the new content, and the inverse is the exact previous table with the previous ids.
  A merge or split therefore re-numbers the nodes inside the changed table (not the table), and a
  concurrent edit addressed to one of the old ids is refused `Gone` and its text handed back; the
  inverse puts every old id back. This is the cheap, exact end of the trade-off: no half-applied
  merge, no guessing which moved block kept which identity.
- **A column insert works on a merged grid.** `InsertColumn` dropped its plain-rectangle check: a
  cell spanning the insertion point widens (no id minted), a row that really gains a cell carries
  the two ids the edit names, and the same batch shift moves the cells after it.
- **A paragraph can live, be inserted and be removed inside a cell.** `InsertParagraph` and
  `RemoveParagraph` take any block path, not only a top-level one: the anchor's container is the
  innermost block list, the ids of the blocks after the insertion shift, and an inverse that has to
  insert at the start of a cell names the cell id as its anchor (a cell path reads as "index 0 of
  this cell"). A cell keeps at least one block and the body keeps its last paragraph, so removing
  the last one is refused `LastParagraph` rather than leaving an unaddressable blank behind.

`Edit::ReplaceTable` is the shared structural inverse: applying it forgets the table's old subtree
and records the table it replaced, so undo and redo are symmetric. A carried id that is still live
outside the table is a collision and the edit is refused before the document changes.

Tests: 42 unit (four new: a paragraph inserted and removed inside a cell keeping its id, a
content-carrying column removal restoring what it dropped, a merged cell unchanged by a column
removal and restored by the inverse, and a whole-table replacement restoring the old ids) and 12
conformance (three new: a merge crossing the relay and its inverse restoring the cells; a
content-carrying column removal crossing the relay and restoring; a paragraph inserted in a cell,
typed into by the other peer by its id and converging).

## The fifth increment: part stories, comments and tracked changes (2026-12-08)

A document has more than one story, and the session now reaches them all. The id map is keyed by a
`(StoryRef, path)` pair, so a body block and a part block with the same path never collide; `bind`
numbers the body first and then every part in part-id order (`BTreeMap`), and `put_in`/`shift_in`/
`remove_in`/`forget_subtree_in` keep a part's nodes in the same identity space. Three changes ride
on that:

- **Part stories are ordinary text targets.** Footnotes, endnotes, text boxes and comment texts are
  `Document::parts` with their own block list, and a paragraph in one is addressed by the same id
  as a body paragraph. A text, fragment, formatting or paragraph edit names the block id and the
  adapter reads the story from the map; `InsertParagraph` and `InsertBlock` carry the story they
  insert into, so a paragraph is inserted at the start of a note or a text box as well as in the
  body. A table inside a part keeps its geometry edits: the story travels with the table id.
- **Comments are operations.** `Edit::InsertComment` carries the comment id, its `Comment` entry,
  its text story and that story's node ids, plus the two anchors. `Edit::RemoveComment` carries the
  anchors it removes, so the relay orders it against text edits of the same paragraph by the same
  scope lock and its inverse restores the markers and the story exactly;
  `Edit::SetCommentResolved` flips the flag with its own inverse. A comment anchor is carried in
  the stable frame "the paragraph without this comment's own two markers", so insertion and
  removal are inverses of each other even after other edits; `apply` adds or takes out the start
  placeholder when it reads or writes the stored text. The comment's text is addressed like any
  other story paragraph, so `DocSession::comment_paragraph` is all a caller needs to edit it. A
  comment with replies is refused until thread removal is modelled, and a reply is removed before
  its parent.
- **Tracked changes are operations.** `Edit::TrackInsert` inserts text whose run carries
  `ins = Some(revision)`; `Edit::TrackDelete` marks a span `del = Some(revision)` without removing
  it. The revision is appended to `Document::revisions` on every replica in the same order, so the
  marker's index converges without travelling on the wire. The inverse of a tracked deletion is the
  new `Edit::SetRevisionMarks`, which puts back the exact `ins`/`del` values of each run segment
  (and whose own inverse is the marks it found), so undo and redo are exact; a tracked insertion's
  inverse is the ordinary `DeleteRange`, whose fragment inverse brings the tracked run back. Accept
  and reject themselves remain the app's review commands: this increment records and reverses the
  change, it does not decide it.

Tests: 46 unit (four new: a footnote paragraph addressed and typed into, a paragraph inserted at
the start of a part and removed, a comment created/edited/removed/restored, tracked marks set,
cleared and re-set) and 15 conformance (three new: a comment crosses the relay, its text is edited
by the other peer and it is removed leaving no marker; a footnote story is typed into from both
sides; a tracked insertion and deletion converge with their revisions).

## The sixth increment: accept/reject and comment threads (2026-12-08)

**Resolving a revision is an operation.** `Edit::ResolveRevision { block, revision, accept }` reads
the paragraph's run ranges where `ins` or `del` is `Some(revision)`: accept drops the text a
deletion marked and clears an insertion's mark; reject drops the text an insertion marked and keeps
a deletion. Before anything changes it captures the dropped spans as `TextFragment`s and the markers
it clears, and returns `Edit::RestoreRevision`, whose own inverse resolves the same revision again —
so undo and redo are exact and a replay mints no id. A formatting-only revision is refused
`Unsupported` (tracked formatting is not carried yet), and a revision with no mark in the block is
`Stale`. The edit is scoped to the paragraph, so the relay orders it against typing.
`DocSession::resolve_revision` is the app-side call; the revision index is the position in
`Document::revisions`, the append order every replica shares.

**Replies and threads are operations.** `Edit::InsertReply` adds a comment entry with a `parent`
and its own text story but no markers (a reply shares the root's anchor); its inverse is
`Edit::RemoveComment` with empty anchors. `Edit::RemoveCommentThread` removes the root, every
descendant and the root's markers; its inverse `Edit::InsertCommentThread` restores every entry and
the markers. A single `RemoveComment` on a root with replies is still refused, so the wrong half of
a thread cannot be left behind. `DocSession::add_reply`, `remove_comment` (now reply-aware) and
`remove_comment_thread` are the session-level calls.

Tests: **50 unit** (four new: accept and reject an insertion and a deletion with undo/redo, a stale
revision, a reply and its thread removed and restored) and **17 conformance** (two new: accept/reject
of a tracked insertion and deletion across the relay; a reply and a thread removal converging).

### The shared contract is still absent (measured 2026-12-08)

The §2 half is done; §1 is not, and the reason is measured rather than chosen. `storytold/craft-libs`
`main` at `44c99a2f` has no live-session crate and no `trait Session`: `crates/collab` exists only in
PR #3897, and that crate is the wire contract (base64, crypto, awareness), not the session trait. The
tracking issue is #3235, still open. `seam::Session` therefore stays as it is; when the trait lands it
supersedes the seam, a thin `impl` delegates to the backend, and the document half does not change.

## The seventh increment: the cabinet commit surface and the lease (2026-12-08)

The seam now carries the cabinet's side of a session, so the desktop and web wiring can ask the
session to save instead of reaching into a transport. Three additions, all behind `Session`:

- **A commit is an operation.** `Session::commit(expected)` publishes the room's document and
  answers [`seam::Committed`] `{version, etag}` — the cabinet's file version, not the room's, and
  the etag the next commit is checked against. The room builds the `.docx`; the application never
  sees a serializer, a base64 body or a token. `DocSession::commit` sends the etag the last
  accepted commit returned and keeps the new one; `cabinet_etag()` exposes it for the panel.
- **A stale etag is refused, and the room's file comes back as a copy.** A cabinet that holds a
  version the session did not see answers `409`; `CommitRefusal { code: Conflict, copy: Some(bytes) }`
  carries the room's `.docx` as it stands, so the owner saves a copy and the cabinet's version is
  never overwritten (TASK.md §6, `docs/collab/production.md`). Other answers map to
  `Unauthorized`, `TooLarge`, `Unavailable` and `Refused`; an editor or viewer is refused
  `ReadOnly` before anything is built, by the adapter and again by the room.
- **The lease is part of the seam.** `Session::lease()` names the cabinet session that may write
  and commit and whether this peer belongs to it. A writer of another session is refused
  `RefusalCode::Lease` at join and at submission; an owner of another session takes the document,
  and any other writer waits until the holder has been silent for the lease's TTL (ADR WC-0008).
  `DocSession::lease()` is what the participants panel shows instead of guessing why writing is
  paused.

`MockCabinet` is the test double for the callback: it holds a version, an etag and the bytes it
accepted, and `edited_outside()` simulates a file changed outside the session. `MockRelay` gains
`connect_in(peer, cabinet_session)`, `with_lease_ttl` and `advance(secs)` so the lease is
deterministic in a test. Conformance adds four cases: a commit stores the room's bytes and returns
the cabinet's version and etag (a second commit sends the first etag); a stale etag is `409` with
the room's bytes as a copy and the cabinet untouched; only the owner commits and a viewer is
refused at the seam and at the room; a session that lost the lease can neither write nor commit.
Unit tests add the lease rules (a foreign writer waits for the TTL; an owner of another session
takes the document and the old writer stops).

What is deliberately not here: the web and desktop *wiring* itself — this branch is the adapter,
not the app — and the socket side of the callback, which is the collaboration branch's
`apps/collab-server/src/cabinet.rs`. The UI's participants panel and remote carets have no kittest
test yet; the panel's rows are plain labels and the carets are painted decoration, so the test
belongs with the UI branch and is recorded as an open item rather than claimed here.

## The eighth increment: the lock-free `crdt.*` passthrough (2026-12-08)

The seam now carries RFC-0020's other submission kind, without waiting for `Texts`: the passthrough
is contract-shaped, and only the merge stays the shared layer's.

- **Two methods, no wire type.** `Session::submit_crdt(update: Vec<u8>)` and
  `Session::crdt_updates(since)` carry the shared layer's bytes opaquely. The adapter defines no
  message kind, envelope or encoding; when `Texts` lands it supplies the payload and the merge, and
  the trait is replaced by the shared contract in one `impl`. A viewer is refused `ReadOnly` and a
  writer without the lease `Lease`, the same gates as `submit`.
- **A journal of its own.** CRDT updates are sequenced apart from the edit journal: a text update
  moves `crdt_head`, never `head`, and takes no scope lock, so it is never refused `Stale` and can
  never gate a structural submission. `Join` carries `crdt_version` and `crdt_replay` (the whole
  journal), because idempotence makes replaying everything safe for a reconnect.
- **Client half.** `DocSession::submit_crdt` delegates without applying anything; `DocSession::sync_crdt`
  hands the pending join replay plus the journal tail to the caller and advances `crdt_version`.
  The adapter still owns no CRDT state — that is the point of the seam.
- **Data the test writes.** `MockRelay` exposes `crdt_head`/`crdt_journal_len`. The conformance case
  uses a grow-only set as the shared CRDT: it submits two members after a paragraph's scope lock,
  submits one twice, applies the journal in order, backwards and twice on separate replicas, and
  checks a late joiner's replay and a viewer's refusal produce the same set. 52 unit and 22
  conformance tests pass; clippy `-D warnings`, `fmt --check` and `xtask layers` (19 crates) are
  green on the local fallback.

Deliberately not here: applying updates to the document. That is `Texts` (craft-libs #345/#3235),
and the adapter must not grow a second CRDT to fill the wait.

## The review round: what the first fresh review found (2026-12-08)

The first CodeRabbit round on the head that carries all eleven increments returned eighteen
findings; each was checked against the code, fixed where it held, and covered by a test. The
shapes worth remembering:

- **A whole-table replacement is not one scope.** It carried only `Scope::Shape(table)`, so a
  merge built before a peer's acknowledged typing in one of its cells overwrote that text, and a
  nested table kept its id while its rows changed under an older positional edit. The relay now
  widens the replacement's scopes to every paragraph and every nested table it overwrites and
  records, so the later submission is `Stale` and is rebuilt instead (`replacement_scopes`).
- **The grid walk counted from zero.** A row with `w:gridBefore`, or one that ended before the
  inserted column, put the new cell somewhere other than the column, and the removal could not
  reach it. Column insert and removal now refuse such a table before it changes; a column removal
  also batches its cell and row removals into one `remove_many_in` pass instead of two scans per
  cell under the room lock.
- **Half-restored things.** A revision restore applied its fragments one by one and could fail
  after the first; it now builds the paragraph on a copy and publishes it whole. A thread whose
  start marker was gone removed the stories before discovering it; markers are resolved first.
  A range that would keep one half of a content control is refused rather than duplicated.
- **Identities.** Thread restore validates comment, part and node ids across the whole batch; a
  new comment no longer takes a removed comment's id; `TrackInsert` refused `Gone` hands its text
  back like `InsertText`; a refused CRDT tail keeps the join replay for the next call; the first
  cabinet commit is checked against the etag the room opened at.
- **Depth.** List references, comment anchors and the replacement scopes use the adapter's own
  paragraph walk to `MAX_TABLE_DEPTH`, not `Document::para_paths` (which stops at 16).

Tests: 67 unit and 23 conformance pass; clippy `-D warnings`, `fmt --check` and `xtask layers`
(19 crates) are green on the local fallback.

## What the next increment owes

1. The shared contract supersedes `seam::Session` once craft-libs #3235 lands (measured above); the
   adapter delegates instead of declaring.
2. (delivered) The `crdt.*` passthrough for text: increment 8 carries the bytes, and the ninth
   increment puts `craft_live::Texts` behind the seam — `TextStore` owns the merge and the journal
   replay, `ContractSession::submit_text`/`sync_texts` are the payload path, and the seam's own
   `submit_crdt` stays the opaque wire form.
3. (delivered) The cabinet commit surface and the lease behind the seam, and their app-side call
   sites. Increment 7 put `Session::commit`/`Session::lease` behind the seam. The app-side
   counterparts live on the UI branch (`feature/realtime-collaboration`): `Collab::commit` on the
   Commit button and `Collab::lease` in the participants panel, with the kittest cases that drive
   them and the remote carets (`docs/collab/STATUS.md` §5.71, §5.72; commit `8018bd3ee`). The four
   commit/lease conformance cases exercise the adapter's `DocSession::commit`/`lease` directly.
   Binding the adapter object itself to the panel is the app-side migration, not a separate owe:
   the adapter's `Session` is synchronous and the app's transport is a queue, so the two meet when
   the shared contract (§1) replaces the seam. While both lines exist, no second panel is written.

## The contract increment: `craft-live` and the §1 delegation (2026-12-12)

The shared live-session contract exists: storytold/craft-libs#8139 (`craft-live`, head
`bd573ed6`) carries the session, presence, invites, conversation and `Texts` traits with an
in-process `MockHub`. The merge is not on the critical path (ADR-0027), so the crate is pinned by
the ADR-0016 §3 fork rule in the workspace manifest:

```toml
craft-live = { git = "https://github.com/copoka/craft-libs", rev = "bd573ed6ab04b057d404bc99ec2ea3a67c9ec2da", version = "0.1.0" }
```

That revision is `copoka/craft-libs` `feat/live-session-contracts`; it is the documented
house-rule-10 exception while #8139 is open. Re-pinning to the merge commit is its own change once
the PR lands, not part of this increment.

`crates/collab-adapter/src/contract.rs` is the §1 delegation: `ContractSession` implements
`craft_live::Session` over an already joined `DocSession`. `submit` hands the app's `Edit` to the
replica's own `submit`, so the document half (`edit`, `ids`, `session`), every inverse and all
existing cases are unchanged. `join` reports the session, peer and replica the replica already
has; `acquire`/`refresh`/`release`/`leave` keep a scope table on the wrapper; a viewer is refused
`ReadOnly` and a command without its scope is `LockRequired`.

The forms do not line up one for one, so the seam stays the internal compatibility layer:

- the contract's `Body` carries opaque bytes and `Edit` has no wire form on this line — the
  wrapper queues the edit and sends a token, which is honest for an in-process backend but not a
  wire format;
- `craft_live::Session` has no `receive`/tail call, no author per entry, and no commit or lease;
  those stay on `seam::Session` and `DocSession`; `join` answers an empty tail;
- presence is a separate contract trait and stays with the app's panel; `leave` drops local
  scope locks only;
- `Owner` maps to `Edit` (commit policy stays adapter-side) and the contract's `Comment` maps to
  the adapter's `Editor` until a finer gate exists;
- `Stale`, `Gone`, `Lease`, `Unsupported`, `BadRequest`, `NoReplica` and `Resync` have no contract
  counterpart and arrive as `SessionError::Invalid` with the adapter code in words;
- the `crdt.*` body now reaches the replica's own journal through `DocSession::submit_crdt`
  (a viewer is refused `ReadOnly`, a writer without the lease `Lease`); applying the journal is
  still `Texts`, and `join`'s tail stays empty because the contract has no tail call.

The cases: 74 unit tests (seven in `contract.rs`) and 24 conformance tests, the new ones
`an_edit_crosses_the_shared_contract_to_the_other_replica` (submitting through
`craft_live::Session` and converging with a peer on the internal seam) and two on a `Body::Crdt`
reaching the replica's journal without moving the edit head. `fmt`, `clippy -D warnings` and the full
`cargo xtask ci` gate ran on the build host.

## The contract line carries the adapter half of increments 8–11; `#7747` is replaced (2026-12-12)

`docs/collab/STATUS.md` §5.71–§5.75 numbers four increments after the seventh. They split in two:

- the app-side half of 8, 9 and 10 — the lease on the app sessions and the kittest panel
  (`8018bd3ee`), the two-client host run with the snapshot/caret fixes (`01da135c6`), and the
  retirement of the host-owned commit path (`c684d802e`, ADR WC-0011) — needs the in-tree
  `crates/collab-*` stack and the UI branch's transport. The shared-contract path replaces that
  stack, so those commits stay on `feature/realtime-collaboration` as the reference wiring; they
  are not copied onto the adapter-only line, and the panel is not written twice.
- the adapter half — lock-free `crdt.*` (`570892983`, the eighth increment in this document) and
  its review round (`781d6e47b`) — is carried onto `feat/collab-adapter-contract` by cherry-pick.
  After the two picks the document half (`ids`, `edit`, `session`, `relay`, `seam`) and every
  conformance case but the contract one are byte-identical to `#7747`'s head `781d6e47b`; the
  difference is exactly `contract.rs`, its dependency, its module registration and one case.

The `crdt.*` contract gap of the section above is closed here: `Body::Crdt` hands its payload to
`DocSession::submit_crdt` and returns the CRDT journal point, never the edit head; a viewer is
refused `ReadOnly`. The remaining gaps (no tail, no author, no commit/lease, separate presence,
opaque body, refusal mapping) are trait shapes and stay as listed.

**`#7747`: replaced, not rebuilt.** Rewriting its head would move `781d6e47b` and drop the 39
resolved review threads, while the document half is identical and that review still applies. The
successor is `#10743` (`feat/collab-adapter-contract-pr`): `#7747`'s head `781d6e47b` plus one
commit — `contract.rs`, `texts.rs`, `lib.rs`, the conformance cases, this document and the
`craft-live` pin in the crate manifest. Its diff touches no `.github` file, so the fork deploy key
pushes it; a branch cut from `origin/main` or from the truth line carries upstream workflow edits in
the push range and is refused (the project's STATUS log records the rule). When craft-libs#8139
lands, the pin moves to the merge commit in its own change.

## The ninth increment: the `crdt.*` journal through `craft_live::Texts` (2026-12-12)

The eighth increment left the merge to the shared layer; this one delivers it on the contract line
without touching the document half.

- **`TextStore` is the adapter's `Texts` replica.** `crates/collab-adapter/src/texts.rs` implements
  `craft_live::Texts` over the shared `RgaEngine`: `create`/`apply`/`state`/`text` per `TextId`,
  bound to one `DocumentId`. The state is the shared engine's opaque value; the adapter never looks
  inside it.
- **A journal entry is a `TextOp`, not opaque bytes.** `TextUpdate` is `(TextId, TextOp)` and
  `encode_text_update`/`decode_text_update` are its little-endian wire form. A malformed entry is a
  `TextUpdateError`, never a panic and never a guess, and `Body::Crdt` decodes before it sequences.
- **Repeat and order are safe by construction.** The engine's merge is commutative, and `TextStore`
  also records the operations it merged, so replaying a journal entry leaves the stored state
  byte-identical instead of appending a duplicate. `sync_texts` materialises a text a joiner has not
  seen and merges the relay's journal; a reconnect replays it without moving a state it already has.
- **The contract surface.** `ContractSession::submit_text` submits a `TextOp` as a lock-free
  `Body::Crdt`; `sync_texts` takes the journal; `create_text`/`text`/`text_state` read the local
  replica. `Body::Crdt` still sequences through `DocSession::submit_crdt` and never moves the edit
  head or an inverse; the seam's own `submit_crdt` stays opaque and unchanged.
- **The case.** `a_text_op_crosses_the_shared_contract_and_a_repeat_does_not_move_the_text` submits
  two inserts through two `ContractSession`s on one relay: the author's and the peer's `Texts`
  replicas both read `hi`, and replaying the journal backwards and twice leaves `text` and the
  stored `TextState` where they were. Unit cases cover the codec round-trip, a malformed entry and a
  store refusing another document.

The seventh- and eighth-increment gaps that are trait shapes (no tail, no author, no commit/lease,
separate presence, refusal names) are unchanged; this increment only makes the lock-free half's
payload and merge the shared layer's.


## The tenth increment: presence and roles in the window (2026-12-13)

The acceptance run proved the seam headless; this increment puts that seam in the application
window without changing the contract, the `craft-live` pin or the document half.

- **Presence is a position, not a string.** `seam::Peer` carries `Presence` (a block id with a
  caret/selection pair and an optional host-assigned colour), and `BlockId` is the id the edits
  already use. A peer's caret therefore stays on its paragraph when somebody above it inserts a
  block; the relay stores the value opaquely, as it stored the old string. `DocSession` gains
  `set_presence`, `set_caret(block, offset)` and `set_selection(anchor, focus)`; the relay,
  the conformance case and the acceptance presence step moved with it. `contract.rs` is untouched:
  the shared contract's presence trait does not exist yet, so the panel owns it.
- **The feature flag is a preference, off by default.** `Prefs::collab` (`collab.*` commands:
  `enable`, `disable`, `status`) records the switch and the server address; a single-user session
  makes no calls and draws no panel. A host (or a test) attaches a session through
  `wordcraft_ui_egui::collab::attach`, which seeds the replica from the document the window shows.
- **The window draws the seam.** A participants panel (status, role, a colour per peer, the lease,
  the owner's Commit button), remote carets and selections on the page, and the viewer's lock: a
  mutating command is refused in `WordApp::execute` before the engine runs it, while a viewer's
  presence, view and settings commands stay local. kittest covers the panel (names, roles, a
  disabled Commit with its reason, the keyboard path to Commit), remote caret placement and colour,
  the single-user default and the viewer/editor gate.
- **What is not in this increment.** Carrying a local engine command into an adapter `Edit`
  submission — and replacing the window's document with the room's — is the next increment. Until
  it lands an attached editor edits this replica's document; the panel says nothing it cannot
  prove.

Gate: `cargo xtask ci` on the build host; `.github` untouched.


## The eleventh increment: the window carries the room's document (2026-12-13)

The tenth increment proved presence; this one closes the document half in the window, still without
touching the contract, the `craft-live` pin or the adapter's edit primitives.

- **A command becomes an edit.** `crates/collab-adapter/src/diff.rs` compares the document before a
  local command with the document after it and reports the `Edit`s that reproduce the difference.
  The comparison is pointer-based — a command shares every `Arc<Block>` it does not change — so
  untouched blocks cost one pointer compare. Text becomes `InsertText`/`DeleteRange`, character and
  paragraph formatting becomes `SetFormat` (the exact run list, mark and props), a paragraph that
  appears or disappears becomes `InsertBlock`/`RemoveBlock` (anchored by id, minted from this
  replica's slice), and a changed table is replaced whole by `ReplaceTable`. The diff is refused
  `Unsupported` for a change no edit here names — a comment, a revision, a list, a style, an inline
  object, a section break — so a replica never quietly diverges.
- **The bridge.** `WordApp::execute_command` snapshots the document when a live room covers it and
  the command mutates it, runs the command as usual, then `collab::bridge_command` submits the
  diff's edits to the `DocSession` and replaces the window's document with the replica's. On a
  refused diff or submission the window is put back to the replica's document and the command is
  refused, so all-or-nothing holds.
- **The room replaces the document.** `collab::attach` shows the session's document after the join
  replays (a joiner sees the room's text), `collab::sync` copies the replica back after every
  delivery (a viewer sees a peer's typing without writing), and `collab::reconnect` replays only
  what a reconnected window missed and shows it. `Session::touch` invalidates the layout and the
  IME epoch, so the page redraws the room's text.
- **The cases.** `collab::tests` gains two window-level cases: two windows over one room — an
  editor's command reaches the viewer's document, the viewer's own edit is refused before the
  engine — and a window that drops its transport and rejoins replays exactly the edits it missed and
  stays current. The adapter's own cases prove each edit reproduces its document.
- **Not carried yet.** Undo and Redo in a live window would restore a whole earlier document and
  revert a peer's edits, so `collab::undo_refusal` refuses them in a room until the adapter's
  per-user inverses are wired into the window's history; single-user undo is untouched.

Gate: `cargo xtask ci` on the build host; `.github` untouched; the `craft-live` pin stays `bd573ed6`.
## The review round of `#10743`: seventeen findings closed (2026-12-13)

CodeRabbit's review of `#10743` left seventeen threads, seven of them major. Each is fixed or
answered on this line with a test that fails without the fix; the document half's scope model and
every inverse stay as they were.

- **The contract seam.** `advance_ms` takes one mutable borrow (it panicked on two); `sync_texts`
  merges every decodable entry and reports the ones it cannot decode through `text_errors` instead
  of failing the batch and stranding every entry after them; `join` compares normalized roles, so
  an `Owner` replica answers a `LiveRole::Edit` request as the documented mapping says.
- **The document half.** `RemoveBlock` reaches a cell's block list, so the inverse of an insertion
  there can be taken back again; `RemoveRow` repairs a vertical merge through `Table::delete_row`
  and returns the exact previous table when a flag changed; a column inserted into an empty grid
  is refused, because `RemoveColumn` has nothing to undo with; the list inverse drops only the
  entries the edit created, so a pre-existing abstract definition stays; resolving a tracked
  deletion that would orphan a content-control marker is refused, the pair checked over the union
  of the removed runs; comment anchors compare in document order, so a range that starts late in
  one paragraph and ends early in the next is accepted.
- **The id map.** `allocate_many` checks the slice before it spends an id, so a smaller retry still
  gets the id that was free; `shift_many_in` applies every applicable removal to a node, so a cell
  survives a column removal *and* a row removal in one batch.
- **The relay.** A refused join no longer moves the peer's membership to the session that was
  refused, so the original handle keeps its lease; a table replacement is stamped with the shape
  of every row and cell of the table, and a block-list edit inside a cell with its container, so a
  replacement built before a paragraph appeared in a cell is refused `Stale` and rebuilds.
- **The session.** `submit` returns the acknowledgment the relay gave the edit, not the version
  the replica later caught up to; remote comment and part insertions move the local id counters,
  so a removed comment's id is not handed out again after a replay or a reconnect.
- **The cases.** The revision case submits a generated inverse and covers a rejection; the text
  case delivers an insert before its predecessor to a fresh store and compares the reading.

## The twelfth increment: the window's Undo takes back only this peer's command (2026-12-13)

The eleventh increment put the room's document in the window; this one puts the adapter's
per-user inverses behind the window's Undo and Redo, so a live room edits per user end to end.

- **The own-command stack.** `Collab` keeps `undo` and `redo`: each entry is one command's
  inverses in the order the command applied them. `bridge_command` probes each edit on a copy
  (`Effect::inverse`) and records what landed, so every command the room accepted can be taken
  back from this window. A new own command clears redo; a reconnect keeps both stacks.
- **Undo, Redo, Undo Actions.** `collab::undo_redo` answers `edit.undo`, `edit.undoTo` and
  `edit.redo` before the engine when a room covers the document: it submits the stored group back
  in reverse (newest edit first) and records the inverses of that replay for the other stack.
  Only this peer's groups are stored, so a peer's text is never reverted. Without a session the
  engine's single-user stack answers unchanged.
- **The ribbon.** `collab::own_history_gate` reports Undo/Undo Actions/Redo from the peer's own
  history while a room covers the document, so a button follows the room and not the engine's
  separate stack. `edit.repeat` stays refused in a room: it re-runs a command inside the engine,
  where the bridge cannot see it.
- **The cases.** Two window cases on the in-process relay: alice undoes her paragraph after bob's
  edit, bob's line stays and both replicas converge, then redo lands; a reconnected alice still
  redoes the edit she took back and a viewer sees it. The single-user case also proves the
  engine's own Undo still runs with no room attached.

Gate: `cargo xtask ci` on the build host; `.github` untouched; the `craft-live` pin stays `bd573ed6`.

## The thirteenth increment: a typed run is one Undo step in a room (2026-12-13)

The twelfth increment made Undo per user; this one makes it step like single-user mode: a run of
keystrokes is one step, and a peer's edit, a caret move, another command or a pause ends it.

- **The run.** `Collab` now keeps undo and redo as `Step`s (inverses plus whether the step ends in
  open typing and when its newest command landed). `bridge_command` takes the engine's typing gate
  sampled before the command (`continues`): a `text.insert` that continues it appends its inverses
  to the newest step instead of pushing a new one, with the offsets resolved at their own edits as
  before. A command that is not typing, a caret move (the engine closes its group), a pause longer
  than `TYPING_PAUSE_MS` and a new command after an undo each start a new step.
- **A peer's edit ends it.** A delivery that `collab::sync` applies closes the run; a peer edit
  that arrives inside the same submission as a keystroke is caught by `DocSession::version()`
  moving further than the command's own edits, so that keystroke starts its own step even when no
  frame synced first. Only this peer's inverses are stored, so Undo still reverts nothing of a
  peer's.
- **Unchanged.** Single-user windows never take this path; with no room the engine's typing group
  and Undo answer as before. `edit.repeat` stays refused in a room.
- **The cases.** Five window cases on the in-process relay: a three-keystroke run is one Undo and
  one Redo, the peer's line stays and the room converges; a synced peer edit ends the run; a peer
  edit inside the same batch ends it; a pause ends it; a caret move ends it.

Gate: `cargo xtask ci` on the build host; `.github` untouched; the `craft-live` pin stays `bd573ed6`.

## The fourteenth increment: the TASK §1–8 acceptance audit (2026-12-13)

No code: `docs/collab/acceptance.md` traces every work section of `TASK.md` (§1–8) to the tests
that already guard it on truth (`53f906e09`), with the numbers of a fresh harness run in its
header, and names where a section is met only at the seam.

- **The audit.** §1 session model (lease, roles, presence) and §3 presence/UX are the window and
  acceptance cases; §2 sync is the conformance and big-document suites; §4 is the inverse stack and
  the window's step cases; §5 role refusals at the seam and at the backend; §6 the feature flag,
  the unmodelled OOXML part, the commit and the stale-etag copy; §8 is the suite counts.
- **The §7 boundary.** The socket server, JWT, journal, snapshots and limits live on the journal
  line (`apps/collab-server`, `crates/collab-*`), and the wire is `craft-libs#8139`/`#8201` (pin
  `83724dbd`). Truth's `MockRelay` implements the same seam, so nothing is presented as carried
  that is not.
- **The harness.** Host `agents`, head `53f906e09`: fmt clean, 108 unit + 32 conformance, four
  peers in the acceptance day, 219 pages in a room of three, 16 window cases.
- **Open.** `#10743`/`#7747`/`#10081` stay open and mergeable, so the "PR in `storytold/wordcraft`"
  criterion is in progress, not closed.

Gate: fmt and the acceptance harness on the build host; `.github` untouched; the `craft-live` pin
stays `83724dbd`.

## The fifteenth increment: TASK §7's server line reaches truth (2026-12-14)

The sync server lived only on the journal branch (`apps/collab-server`: seven files, 5851 lines
over 169 commits). Truth gains `crates/collab-server` as a fresh slice against the same
`craft-live` pin (`83724dbd`), built on the shared relay instead of a copy of the old wire types.

- **The room.** `src/lib.rs`: one `craft_live_relay::Relay` per document in a room map keyed by the
  document a ticket names; default bounds of 64 rooms and 64 peers; presence is latest-wins and
  never journalled; a command's scope must be held, a `view` is refused at submit.
- **The journal.** `src/store.rs` implements `craft_live_relay::Journal` as one append-only file
  per room: length, envelope, the first eight bytes of SHA-256. The relay appends before
  acknowledging; `Relay::with_journal` replays the same tail after a restart. A torn tail is
  truncated at open (it was never acknowledged); a whole record with a wrong checksum is refused.
- **The transport.** `src/frame.rs` is the server side of RFC 6455 — masked client frames,
  unmasked answers, a 1 MiB cap checked before allocation — plus the JSON frames: `Join` with the
  ticket in the first frame, `Acquire`/`Refresh`/`Release`, `Submit` with an opaque base64 body,
  `Presence`, `Ping`, `Leave`. `src/server.rs` answers `GET /healthz` and `GET /metrics` before any
  upgrade and serves one thread per socket.
- **The tickets.** `src/auth.rs` verifies HS256 against `COLLAB_JWT_SECRET` and requires the
  application (`wordcraft`) or the live audience, the document, a known role and an unexpired
  `exp`. Neither a token nor a payload reaches a log or an error.
- **The limits.** 1 MiB frame, 64 KiB head, 8 KiB ticket, 64 rooms and 64 peers by default
  (`COLLAB_MAX_ROOMS`/`COLLAB_MAX_PEERS`), and a 256-frame outbox per peer whose overflow drops a
  frame rather than stalling a submit.
- **What stays out.** The cabinet commit callback, the lease, model/docx snapshots and TLS
  termination stay on the journal line and the seam; ES256 stays there too. This slice carries the
  operating line TASK §7 names, not the old `apps/collab-server` tree.
- **The cases.** Six in `tests/it/main.rs`: health and metrics without a ticket; two peers see one
  ordered entry and a viewer is refused; a held scope refuses the second writer until it is
  released; an expired ticket is refused; a restart replays the journal and the sequence from
  disk; a torn tail is dropped while a corrupt record is refused.

Gate: `cargo xtask ci` 9/9 on host `agents` (7421 passed, 8 skipped); `.github` untouched; the
`craft-live` pin stays `83724dbd`.

**Next.** (1) Point the cabinet's client transport at the listener (ticket in the join frame,
resume by sequence) in its own increment. (2) Keep `#10743`/`#7747`/`#10081` mergeable. (3)
Re-pin `craft-live` only when a `#8139`/`#8201` merge moves the head.

## The sixteenth increment: the cabinet's link to the room (2026-12-14)

§5.110 put the listener on truth; the cabinet had no way to dial it. This increment adds the other
half as `crates/collab-client`, and takes the envelope out of the listener into
`crates/collab-wire` so the two halves cannot drift.

- **The envelope is one definition.** `frame.rs` and `auth.rs` moved from `collab-server` to
  `collab-wire` (L4): the JSON a client sends and a room answers, the RFC 6455 helpers the listener
  writes them with, and the HS256 ticket. `collab-server` re-exports both, so its tests and the
  listener keep one path; `collab-client` speaks exactly the same types. Neither crate copies a
  frame.
- **The link.** `src/link.rs`: a native dial of the listener's `/ws`, a masked client frame out (the
  upgrade key and the mask are `getrandom`), the room's unmasked frames in with a poll window, and
  a close frame that is also masked — the prefab `frame::write_frame` writes server frames and was
  wrong here, which the listener answered `invalid data`.
- **The ticket.** `src/endpoint.rs`: `Ticket { token, exp }` — the token is read once into the join
  frame and is absent from `Debug`; an endpoint whose `exp` has passed answers `Expired` without
  dialing, and `Endpoint::refresh` swaps the cabinet's next ticket in before a reconnect.
- **The join and the resume.** `Endpoint::join` sends `Resume::New` and takes the room's whole
  journal as the join tail; `Endpoint::resume_from(display, sequence)` sends `Resume::After` and
  takes only what the replica missed. A join tail is checked for contiguity and for ending at the
  room's sequence before any entry is applied (`Journal::settled`); a resume point the room cannot
  serve is `ClientError::Resync`, and the peer joins from the document.
- **The listener names that case.** `RoomError::Sequence { ahead, held }` and the refuse code
  `sequence_ahead` replace the catch-all `refused`/`storage` a join ahead of the room's counter used
  to get, so the client's fallback is a decision, not a guess. The server suite carries it.
- **Entries and the answer.** `Client::submit` sends an opaque `Body` and takes the room's own
  `Entry` as the acknowledgement (RFC-0020 guarantee 2), matching by the bytes it sent; a refusal
  arrives on the same socket. `receive(since)` and `drain(quiet)` read what the socket already
  holds; an entry ahead of the replica's sequence is `ClientError::Gap` and nothing is applied out
  of order.
- **The cases** (`crates/collab-server/tests/cabinet/main.rs`, four, each over a real socket and a
  real upgrade, with tickets signed by the listener's own signer): a late join reads the room's
  snapshot and presence reaches the first peer; a break replays only the missed tail after the
  ticket is refreshed; an expired ticket is refused before the socket and a point ahead of the room
  asks for the document; a viewer reads and its submit is `ReadOnly` while the room's sequence
  stays put.
- **A flake the gate found.** The scope-lock case let one connection's release and another's
  acquire race; alice's own post-release submit now proves the release landed. Three runs of the
  crate are green.

Gate: `cargo xtask ci` 9/9 on host `agents` (7442 run, 7441 passed, 7 skipped); `.github`
untouched; the `craft-live` pin stays `83724dbd`.

**Next.** (1) The transport under the adapter seam: an `impl seam::Session` needs the `Edit`↔`Body`
encoding, which is its own increment. (2) Presence publishing from the cabinet link, and TLS in
front of the listener. (3) Keep `#10743`/`#7747`/`#10081` mergeable; re-pin `craft-live` only when
a `#8139`/`#8201` merge moves the head.

## The seventeenth increment: the edit on the wire and the seam over the link (2026-12-14)

The listener and the cabinet's link existed; an application still could not use them, because the
document half writes against `seam::Session` and no `Body` carried an `Edit`. This increment adds
the encoding and the transport-backed session, and closes the loop with two clients on one room.

- **The encoding.** `crates/collab-adapter/src/encoding.rs`: a versioned JSON envelope
  (`{"v":1,"base":n,"edit":…}`). Every value an `Edit` carries already round-trips through serde
  (`Run`, `InlineObject`, `Block`, `Table`, `Comment`, `Revision`), so a second binary serializer
  would only be a second copy of the same model. A body of another envelope version is
  `EncodingError::Version`, refused rather than guessed by a peer build that does not know the form.
- **The scopes.** `Edit::scopes` already names the paragraph or the table shape two writes are
  ordered by; `wire_scopes` spells them for the room's lock table
  (`wordcraft:paragraph:<id>`, `wordcraft:shape:<id>`), and `body_scope` picks the one the command
  body carries. A structural edit has no scope and is id-addressed, so its body takes the room's
  `wordcraft:edit` mutex.
- **The session.** `crates/collab-cabinet` (L6) implements `seam::Session` over `collab-client`'s
  link. `join` dials with the ticket in the frame and maps `Resume::New`/`Resume::After` to the
  seam's `since`; a resume point the room cannot serve stays `Resync` and `DocSession::reconnect`
  falls back to the document. `receive` decodes the room's entries into `Delivery`s; `peers` maps
  the latest presence record per peer; `journal_id` names listener + document so a reconnect knows
  it is the same room.
- **The stale gate.** The listener sequences a command only while its scope is held, but it never
  applies the edit, so the adapter's per-scope rule is checked before submission: a drain learns
  the last sequence that wrote every scope, and an edit built before one of them is `Stale` with
  nothing sent. The submission then acquires its scopes, sends the body, and releases them; a lock
  lost to a concurrent writer is `Stale` too, because the retry belongs after a sync.
- **What the wire does not carry.** The room has no cabinet commit callback, no document lease and
  no recovery handback; `commit` answers `Unavailable` (an editor `ReadOnly`), `lease` is `None`,
  `recovered` is empty. The listener numbers a `crdt.*` body in the same journal as an edit, so a
  room that holds one is refused `Unsupported` instead of handing the adapter a gap; the shared
  `Texts` line stays on the in-process relay until the two journals are split on the wire.
- **The cases.** Four in `crates/collab-server/tests/cabinet/seam.rs`, each over a real socket and
  upgrade: two cabinet peers type, a late join reads the journal and an existing node keeps its id,
  a caret reaches the other panel; an edit built before a paragraph changed is refused `Stale` and
  the rebuilt one lands; a reconnect with a refreshed ticket replays only the missed tail; a viewer
  reads and is refused `ReadOnly`. The four earlier cabinet cases stay green beside them.
- **Layering.** `collab-cabinet` is L6 (`collab-adapter` and `collab-client` are L5), registered in
  the layering table; the server's test crate carries the two-client case as a dev-dependency.

Gate: `cargo xtask ci` 9/9 on host `agents` (7449 run, 7449 passed, 8 skipped; the first run
tripped the host's full disk in an unrelated UI test, cleaned and reran green); `.github`
untouched; the `craft-live` pin stays `83724dbd`.

**Next.** (1) Split the edit and `crdt.*` journals on the wire so a room can carry the shared
`Texts` line; the adapter then stops refusing a CRDT entry. (2) Presence publishing from the
window's link and TLS in front of the listener. (3) Keep `#10743`/`#7747`/`#10081` mergeable;
re-pin `craft-live` only when a `#8139`/`#8201` merge moves the head.

## The eighteenth increment: one room stream, two journals (2026-12-14)

The room carries the shared `Texts` line now. The listener numbers a command and a `crdt.*` body in
one sequence; the seam keeps an edit journal and a text journal with their own counters. This
increment derives both from the room's stream inside `crates/collab-cabinet`, so the adapter stops
refusing a room that holds a text update.

- **The split.** `CabinetSession` keeps `edit_wire` (edit version → room sequence) and
  `crdt_journal`/`crdt_wire` for the text line. A command is edit version *n*, a `crdt.*` body is
  text version *m*, each counted in the order the room sequenced it. Neither journal has a gap
  where the other body took its sequence, so `DocSession::apply` sees the contiguous edit journal
  it requires and the shared layer sees a text journal of its own.
- **The submission's version.** `submit` finds its own room sequence in the link's journal after
  the answer and reports the edit count at that point as `Accepted::version`; `submit_crdt` does
  the same on the text line. An entry a peer landed between the drain and the submission is
  numbered by its position, not guessed from the room's number.
- **The resume.** A resume by an adapter version joins from the room's whole journal, splits it,
  and hands over only the edits after that version: the room cannot be asked for a point in a
  numbering it does not keep. The join's text replay is the whole text journal, as the in-process
  relay hands it, because the shared layer merges it idempotently and any order is the same state.
- **What the wire still does not carry.** Commit, lease and recovery stay out. A `crdt.*` body of
  another kind is filed on the text line with its payload intact; decoding it is the shared
  layer's, and that is where a malformed entry is refused.
- **The cases.** `tests/cabinet/seam.rs` gains two two-client cases over the real listener: a
  command and a text update share the room's sequence but not a version line, a late join receives
  both replays and a text update ordered after an edit converges on both peers; presence is
  latest-wins across two windows and a departed peer leaves the panel. The stale case now joins
  after the edit and proves the rebuilt submission lands at version 2. The four earlier cases stay
  green beside them.

Gate: `cargo xtask ci` 9/9 on host `agents` (7451 run, 7451 passed, 8 skipped; a first run under
host load 30 failed only the layout megabyte-word timing test at 15.3 s against its bound, the
isolated rerun passed in 2.4 s and the full rerun was green); `.github` untouched; the
`craft-live` pin stays `83724dbd`.

**Next.** (1) TLS in front of the listener and a ticket refresh exercised from the window's link.
(2) Wire the window's `Texts` replica to `DocSession` so the cabinet room carries text operations,
not only the edit line. (3) Keep `#10743`/`#7747`/`#10081` mergeable; re-pin `craft-live` only when
a `#8139`/`#8201` merge moves the head.

## The nineteenth increment: TLS in front of the room, and the window's presence over it (2026-12-14)

The listener terminates TLS itself. `crates/collab-server/src/tls.rs` reads the certificate chain
and the PKCS#8 key a deployment names (`Config::tls`, `COLLAB_TLS_CERT`/`COLLAB_TLS_KEY`; one without
the other is a configuration error), builds a rustls server configuration with the `ring` provider
and wraps every accepted socket before a byte of HTTP is read. There is one port: `/healthz`,
`/metrics` and `/ws` answer over the same TLS layer, and a failed handshake closes the socket before
the join frame is parsed, so an unauthenticated peer never reaches a room. The connection handler
became one `Stream` — a plain socket or a rustls stream — with its own timeout accessor, so the head
reader, the upgrade and the WebSocket loop are the same code over both.

The cabinet's half, `crates/collab-client/src/tls.rs`, is what the window trusts: `Tls::trusting_pem`
builds a root store from the deployment's CA, `Endpoint::with_tls` attaches it and `Link::dial`
verifies the listener's certificate for the endpoint's own address (an IP SAN for a numeric host, a
DNS name otherwise). There is no fall-back: an endpoint with TLS that cannot verify its listener is a
`ClientError::Link`, and an endpoint without it stays plain, which is what a loopback room behind a
terminating proxy needs. PEM reading is shared in `wordcraft-collab-wire::pem`, so both halves parse
the same bytes.

The cases are in `crates/collab-server/tests/cabinet/tls.rs`, over a real socket and a real
handshake, with our own test certificate (a century long, `127.0.0.1` and `localhost` in its SANs):

- two windows converge through the same `DocSession` a window attaches: an edit crosses TLS into the
  journal, a late join reads the snapshot, and the other window's caret reaches the panel over the
  socket that carried the edit, both windows listed;
- a ticket the window holds expires, refuses to dial, and the refreshed ticket minus the expired one
  reconnects from the version the replica applied; the peer's next edit arrives after the reconnect;
- a plain dial does not reach a TLS room — no upgrade, no room opened — while the same ticket under
  the tested roots joins at sequence 0, so the refusal was TLS's, not the ticket's.

Gate: `cargo xtask ci` 9/9 on host `agents` (7469 run, 7469 passed, 8 skipped; the clippy, fmt and
wasm steps ran green on the way); `.github` untouched; the `craft-live` pin stays `83724dbd`.

**Next.** (1) Wire the window's `Texts` replica to `DocSession` so the cabinet room carries text
operations from the app, not only from tests. (2) Carry the cabinet's commit callback and the
document lease over the wire: the listener holds neither, so a room refuses `commit` as
`Unavailable` and reports no lease. (3) Keep `#10743`/`#7747`/`#10081` mergeable; re-pin
`craft-live` only when a `#8139`/`#8201` merge moves the head.

## The twentieth increment: the window's text operations on the room's text line (2026-12-14)

The room already carried the shared `Texts` line; this increment is the window's authoring half, so
the line has real operations from the app and not only from the tests.

- **The bridge.** `crates/collab-adapter/src/text_bridge.rs` seeds a `TextStore` from the document
  the window joins on — one text per paragraph, keyed by its stable block id (`block:<id>`) — and
  turns a local `Edit::InsertText`, `Edit::DeleteRange` or `Edit::InsertFragment` (and a new
  paragraph's text) into the `TextOp`s the room sequences. A byte offset is mapped against the
  command's pre-reading; when the bridge's own reading differs (a structural change it did not
  follow), the edit contributes nothing rather than moving a character to the wrong place. The
  document line stays authoritative.
- **Why the seed replica is the highest.** The reference engine orders siblings by `ElementId`
  (replica, then counter). A character authored on a real peer must sort after its anchor but before
  the seeded character that follows it, or an insert in the middle of the base text would land after
  the whole seeded run. The base is seeded on `ReplicaId(u64::MAX)`; authored ids use `replica + 1`,
  so a seed character and an authored character never share an id.
- **The window.** `ui-egui::collab::Collab` owns a `TextBridge`, seeds it at `attach`, publishes the
  characters of every successful structured edit on the text line, and merges the room's text replay
  on `sync` and `reconnect`. A text-line refusal never loses a document edit: the structured line is
  authoritative, and the next keystroke's pre-reading guard keeps the text line from corrupting.
- **The cases.** Two at the window (`collab::tests`): both windows seed the same base text, one
  window's typing reaches the other's text replica, and both read the same characters as the page;
  one at the cabinet (`tests/cabinet/seam.rs`) over the real listener: an edit and its text
  operations share the room, a late peer takes both lines, and the two text replicas converge. Seven
  unit cases cover the bridge: seed identity, a mid-text insert at its anchor, a delete, a fragment,
  a stale pre-reading refused, an out-of-order merge, and a remote delete of a seeded character.

Gate: `cargo xtask ci` 9/9 on host `agents` (7511 run, 7511 passed, 8 skipped, on the merge head
`50a3c4b2c`); `.github` untouched; the
`craft-live` pin stays `83724dbd`.

**Next.** (1) Carry the cabinet's commit callback and the document lease over the wire: the listener
holds neither, so a room refuses `commit` as `Unavailable` and reports no lease. (2) Make the text
line the only author of typed characters once every replica seeds and follows it, and carry a
structural change's text (a restored block, a comment marker) onto the line. (3) Keep
`#10743`/`#7747`/`#10081` mergeable; re-pin `craft-live` only when a `#8139`/`#8201` merge moves the
head.

## The twenty-first increment: the commit and the document lease on the wire (2026-12-14)

The seam had a commit and a lease; the listener had neither, so the cabinet's transport answered
`Unavailable` and named no lease. This increment carries both across the socket, and the text line
stays where the twentieth increment put it — the window's typing is still authored through the
`TextBridge`; a commit journals nothing.

- **The window builds the file.** The listener keeps no document model, so `DocSession::commit`
  builds the `.docx` from the replica that holds the lease and hands it to the seam's new
  `commit_file`; a backend that holds the document itself keeps the default, which ignores the
  bytes and builds its own. `CabinetSession` sends the bytes with the expected etag. A file larger
  than a frame can carry is refused `TooLarge` before it is written; a chunked or by-reference
  commit needs its own slice.
- **The cabinet's callback is a sink.** `collab-server::cabinet::CommitSink` is what the listener
  hands a file to; a deployment points it at the cabinet's callback, and a listener without one
  installs `RefusingSink`, which answers `unavailable` and stores nothing. `MemoryCabinet` is the
  file store the cases use: version, etag, bytes, a conflict when the expected etag moved.
- **The lease is per cabinet session.** A writer's join offers the lease (`Joined.lease`, broadcast
  as `Lease`); the first session takes it, a second waits and only its *commit* is refused `lease`
  — its writes are not gated, so a room stays multi-editor. The holder's last socket frees the
  lease on disconnect, and a window that reconnects takes it. A lease silent for `LEASE_TTL` (120 s,
  ADR WC-0008) is taken by the next commit.
- **The cases.** Two at the cabinet over the real listener: an owner commit crosses the socket into
  the file store (version, etag, the stored `.docx` carries the room's text), a second window of
  another cabinet session is refused `Lease` and overwrites nothing, and after the holder's window
  closes the waiting window commits and holds the lease, while a reconnecting window takes it back
  from the previous holder; a moved cabinet file is `Conflict` with the window's own `.docx` as the
  copy, the cabinet's bytes untouched and the etag the window holds unchanged. The seam case that
  asserted "the listener holds no cabinet lease" now asserts the first writer holds it and the
  second sees the session name.
- **Deliberately not here.** An HTTP callback client in the listener (the sink is injected; the
  deployment's transport is the next slice) and any change to the text line: the bridge remains the
  author of typed characters.

Gate: `cargo xtask ci` 9/9 on host `agents` (§5.118 records the run); `.github` untouched; the
`craft-live` pin stays `83724dbd`.

**Next.** (1) Make the text line the only author of typed characters and carry a structural
change's text onto it. (2) Point the listener's `CommitSink` at the cabinet's HTTP callback and
carry a large file by chunks or by reference. (3) Keep `#10743`/`#7747`/`#10081` mergeable; re-pin
`craft-live` only when a `#8139`/`#8201` merge moves the head.

## The twenty-second increment: the text line authors typed characters (2026-12-14)

A typed character had two authors: the structured `InsertText` on the document line and the
`TextOp` the bridge mirrored beside it. That cost concurrency — a second peer typing in the same
paragraph was refused `Stale` — and left structural text (a restored block, a comment marker) out
of the text line. This increment gives the characters one author, the text line, and projects its
reading back into the document.

- **Reconcile.** `TextBridge::reconcile(before, ids_before, after, ids_after)` diffs only the
  blocks a local command changed and returns the `TextOp`s that bring the text line to them:
  typed characters, a restored block's paragraphs, a comment marker's placeholders, a paragraph
  insertion, a removed block's tombstones. Scoping it to the command's own before/after means a
  peer's mirror is never authored a second time. Authored element counters start at `u64::MAX`
  and decrease, so a fresh character sorts before the earlier authored sibling at its anchor.
- **Window.** A diff made only of plain `InsertText`/`DeleteRange` (and the run patch the diff
  adds beside them) is text-line-only: the local replica advances with the same document
  primitives and the difference goes out as `TextOp`s, with no textual structured edit. A
  structural or formatting change stays on the structured line and its characters are carried
  onto the text line after it. The window's undo records the text inverse only for such a step.
- **Projection.** `TextBridge::project` applies the merged text reading to a replica's document
  (minimal delete/insert, insertion taking the formatting in effect at its offset). Only texts
  that received a merged update are dirty, so an in-flight structured edit is not undone, and a
  difference touching an object placeholder waits for the structured line. `sync` takes the
  structured tail before the text line.
- **Cases.** A window's typing leaves the structured version at zero while both windows converge;
  a typed change authors once on the text line and projects into a peer's document; a restored
  block and a comment marker are carried onto the line; two cabinets typing concurrently into one
  paragraph over the real listener converge on the text line (edit version 0, two text entries).

Gate: `cargo xtask ci` 9/9 on host `agents` (§5.119 records the run); `.github` untouched; the
`craft-live` pin stays `83724dbd`.

**Next.** (1) Point the listener's `CommitSink` at the cabinet's HTTP callback and carry a large
file by chunks or by reference. (2) Keep `#10743`/`#7747`/`#10081` mergeable; re-pin `craft-live`
only when a `#8139`/`#8201` merge moves the head.

## The twenty-third increment: the cabinet callback and a chunked commit (2026-12-14)

The listener's commit sink was an injected trait with only an in-memory case behind it, and a
`.docx` larger than one frame was refused `too_large` before it left the window. This increment
points the sink at the cabinet's HTTP endpoint and lets a larger file cross the room in chunks.

- **HTTP callback.** `HttpCabinetSink` is the listener's `CommitSink` over the cabinet's file-content
  endpoint: `PUT {base}/{document}/content` with the `.docx` body, the docx content type and
  `If-Match: {expected}` when the window holds an etag. `200`/`201` carries `{version, etag}`;
  `409` maps to `Conflict`, `401`/`403` to `Unauthorized`, `413` to `TooLarge`, a `5xx` or an
  unreachable callback to `Unavailable`, and other answers to `Refused`. `main` installs it from
  `COLLAB_CABINET_URL`; without the variable `RefusingSink` still refuses every commit.
- **Chunks.** `ClientMsg` gains `CommitBegin {expected, total}`, `CommitChunk {data}` and
  `CommitEnd`. The client keeps the single `Commit` frame up to `MAX_COMMIT_FILE` and switches to
  chunks for a larger file up to `MAX_COMMIT_TOTAL` (16 MiB), each chunk at most `MAX_COMMIT_CHUNK`
  raw bytes. The listener assembles on the connection: role and total are checked at begin, a
  chunk over the declared total drops the pending commit, a short assembly is refused `malformed`
  at end, and only a whole file reaches the room's lease-checked commit and the sink.
- **Cases.** A file larger than one frame commits in chunks into the store; the HTTP callback receives
  the room's `.docx` and the second commit's `If-Match` etag; `409`/`401`/`503` map to the cabinet's
  refusal codes with the window's copy on conflict.

Gate: `cargo xtask ci` 9/9 on host `agents` (§5.120 records the run); `.github` untouched; the
`craft-live` pin stays `83724dbd`.

**Next.** (1) Wire the deployment's `COLLAB_CABINET_URL` in the cabinet runbook, or carry a large
file by reference. (2) Keep `#10743`/`#7747`/`#10081` mergeable; re-pin `craft-live` only when a
`#8139`/`#8201` merge moves the head.

## The twenty-fourth increment: a large commit travels by reference (2026-12-15)

A `.docx` over `MAX_COMMIT_TOTAL` (16 MiB) was refused `too_large` even with chunks. The window
now stages the file with the cabinet and crosses the room with a reference and its length, with
no file bytes inlined.

- **Wire.** `ClientMsg::CommitRef { expected, reference, size }`: the reference is 1..=2048 visible
  ASCII bytes (`MAX_COMMIT_REFERENCE`), validated by both the client and the listener. The
  listener checks the role and document lease exactly like an inline commit and hands the
  reference to the sink; a viewer is `read_only`, another cabinet session is `lease`. An inline
  `Commit` over `MAX_COMMIT_TOTAL` still refuses `too_large` and now names the reference path.
- **Cabinet.** `CommitSink::commit_reference` defaults to `Unavailable`, so the in-memory store
  and a listener without a callback refuse explicitly and store nothing. `HttpCabinetSink` sends
  `PUT {base}/{document}/content` with an empty body, `If-Match` when an etag is held, and
  `X-Wordcraft-Reference` / `X-Wordcraft-Reference-Size`; the cabinet resolves the staged file and
  answers `{version, etag}`. `410`/`415` and `5xx`/unreachable map to `Unavailable`; the rest map
  as inline (`409` `Conflict`, `401`/`403` `Unauthorized`, `413` `TooLarge`).
- **Window.** `Client::commit_reference`, `seam::Session::commit_reference`,
  `CabinetSession::commit_reference` and `DocSession::commit_by_reference` carry the path. The
  window still builds its `.docx` so a `409` conflict returns it as the owner's copy and keeps the
  etag it holds.
- **Cases.** A file size over the total (20 MiB) commits by reference over the real listener into
  an HTTP callback with an empty body, the reference/size headers and no inline bytes; the inline
  path over the total still refuses `too_large`; a window's `commit_by_reference` succeeds and a
  `409` keeps its copy; a sink without reference support refuses `unavailable` and stores nothing;
  `410`/`503` map to `Unavailable` with the cabinet's reason.

Gate: `cargo xtask ci` 9/9 on host `agents` (§5.133 records the run); `.github` untouched; the
`craft-live` pin stays `83724dbd`.

## Cabinet deployment: the staging endpoint a reference names (2026-12-15)

`ClientMsg::CommitRef` crosses the room with `{expected, reference, size}`; the cabinet endpoint
behind `HttpCabinetSink` is the contract that makes it work.

- **Endpoint.** `PUT {base}/{document}/content`, with `{document}` percent-encoded. An inline
  commit sends the `.docx` body (`application/vnd.openxmlformats-officedocument.wordprocessingml.document`);
  a reference commit sends an **empty** body with `X-Wordcraft-Reference: {reference}` and
  `X-Wordcraft-Reference-Size: {size}`. The reference is 1..=2048 visible ASCII bytes
  (`MAX_COMMIT_REFERENCE`, bytes `0x21..=0x7e`), validated by the client, the listener and the
  sink. `If-Match: {expected}` is sent whenever the window holds an etag; without one the header is
  absent.
- **Answer.** `200`/`201` with JSON `{version, etag}`: the cabinet resolves the staged file and
  stores the room's `.docx` as the new version. `409` means the etag is stale; the window still
  builds its `.docx` and keeps it as its copy while keeping the etag it holds. `401`/`403` map to
  `Unauthorized`; `413` to `TooLarge`; `410`/`415`, any `5xx` or an unreachable callback to
  `Unavailable` (the cabinet's reason is carried, at most 240 characters); any other status to
  `Refused`. The same status map applies to inline and reference commits
  (`crates/collab-server/src/cabinet.rs`, `HttpCabinetSink::answer`).
- **Deployment.** `wordcraft-collab-server` installs `HttpCabinetSink` from `COLLAB_CABINET_URL`
  (`crates/collab-server/src/main.rs`); an empty or unset variable leaves `RefusingSink`, which
  refuses every commit `unavailable` and stores nothing, and a malformed URL exits with status 2.
  A cabinet deployment must therefore serve the `PUT .../content` endpoint above before the server
  can accept inline or reference commits.

**Next.** (1) Keep `#10743`/`#7747`/`#10081` mergeable; new `origin/main` drift keeps merge → gate →
fork push. (2) Re-pin `craft-live` only when a `#8139`/`#8201` merge moves the head (by 2026-12-19).
(3) Point the cabinet's runbook at `COLLAB_CABINET_URL` so the deployed listener dials its staging
endpoint instead of the refusing default.

## Cabinet deployment runbook (2026-12-17)

The operator steps that put a `wordcraft-collab-server` in front of a cabinet's staging endpoint.
The endpoint contract is the one above; this section is how a deployment is configured, checked
and diagnosed.

1. **Serve the staging endpoint.** Before starting the listener, the cabinet side must answer
   `PUT {base}/{document}/content` (`{document}` percent-encoded by the sink; `base` is the
   file-content root, e.g. `http://host:port/api/v1/files`). Inline commit: request body is the
   `.docx`, `Content-Type: application/vnd.openxmlformats-officedocument.wordprocessingml.document`.
   Reference commit: **empty** body with `X-Wordcraft-Reference` (1..=2048 visible ASCII bytes,
   `0x21..=0x7e`, `MAX_COMMIT_REFERENCE`) and `X-Wordcraft-Reference-Size` (`{size}` decimal).
   Both carry `If-Match: {expected}` when the window holds an etag and omit it when it does not;
   the cabinet must refuse a stale etag with `409` and store nothing.
2. **Configure the listener.** Environment read by `wordcraft-collab-server` (`Config::from_env`):
   `COLLAB_JWT_SECRET` (HS256, required, non-empty), `COLLAB_BIND` (default `127.0.0.1:8087`),
   `COLLAB_DATA_DIR` (default `collab-data`), `COLLAB_MAX_ROOMS`/`COLLAB_MAX_PEERS`, the TLS pair
   `COLLAB_TLS_CERT` + `COLLAB_TLS_KEY` (both or neither), and
   `COLLAB_CABINET_URL=http://host[:port]/path` — the callback root the cabinet endpoint in step 1
   is mounted under. The sink speaks plain `http://` only (no `https://`, no credentials in the
   URL); put TLS on the socket via the cert/key pair and terminate a proxy in front of the
   callback if the cabinet requires TLS. An unset or empty `COLLAB_CABINET_URL` keeps
   `RefusingSink`: every commit answers `unavailable` and nothing is stored. A malformed URL
   (non-`http://` scheme, no host, non-numeric port, unclosed IPv6 bracket) prints
   `wordcraft-collab-server: COLLAB_CABINET_URL: {message}` on stderr and exits with status **2**;
   the same exit 2 is used for a missing/empty secret, a one-sided TLS pair and a failed bind.
3. **Verify before inviting editors.** Start the process, check `GET /healthz` (`200` JSON:
   `status`, `rooms`, `peers`, `journalRecords`, `journalBytes`, `uptimeMs`) and `GET /metrics`
   (Prometheus text; no ticket, payload or actor name). Open a room, take the document lease and
   commit a small `.docx`: with `COLLAB_CABINET_URL` set the cabinet must receive the `PUT` and
   answer `200`/`201` with `{"version": N, "etag": "..."}`, and `409` with a stale `If-Match` must
   leave the cabinet's bytes untouched. Without the variable a commit must come back `unavailable`
   — that is the refusing default, not a fault.
4. **Response map** (`HttpCabinetSink::answer`; identical for inline and reference commits):

   | Status / outcome | Sink result | Wire code | Window behaviour |
   |---|---|---|---|
   | `200`/`201` with `{version, etag}` | `Committed` | accepted | adopts the etag |
   | `409` (stale `If-Match`) | `Conflict` | `conflict` | keeps its `.docx` copy and the etag it holds |
   | `401`/`403` | `Unauthorized` | `unauthorized` | retrying cannot help; check the proxy/cabinet auth |
   | `413` | `TooLarge` | `too_large` | commit refused as too large |
   | `410`/`415` | `Unavailable` | `unavailable` | reference/route gone or type unsupported; retry later |
   | `5xx`, unreachable, timeout (30 s) | `Unavailable` | `unavailable` | retry with the same expected etag |
   | any other status, unreadable `200` body, bad HTTP | `Refused` | `cabinet_refused` | check the endpoint |

   The cabinet's reason is trimmed and carried at most 240 characters; the sink never stores
   anything itself.
5. **Diagnose.** `409` loop → the cabinet is moving the file independently or the window's etag
   is stale. `401`/`403` → auth header/token missing on the callback. `410`/`415` → the staging
   reference expired or the cabinet does not accept references yet (a sink without reference
   support refuses `unavailable`). Connection refused or the 30 s timeout → `COLLAB_CABINET_URL`
   points at the wrong host/port or the cabinet is down; verify the base URL ends in the path that
   `{document}/content` is mounted under. Listener exits immediately → stderr names the variable
   (`COLLAB_JWT_SECRET`, `COLLAB_CABINET_URL`, TLS pair) and it is exit 2.

**Next.** Keep `#10743`/`#7747`/`#10081` mergeable; new `origin/main` drift keeps merge → gate →
fork push. Re-pin `craft-live` only when a `#8139`/`#8201` merge moves the head (by 2026-12-19).
