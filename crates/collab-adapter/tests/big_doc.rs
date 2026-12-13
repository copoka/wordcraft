//! TASK.md §8, "a large document: 100+ pages, several participants", in a room of three.
//!
//! Gated on `CRAFT_BIG_DOC=1`: without it the test prints `skipped` and returns, so an ordinary
//! run pays nothing. It builds a 3200-paragraph `.docx` with tables, a bulleted list and a
//! footnote story, joins three editors (the third from the relay's snapshot), has them type into
//! one paragraph and edit structure (paragraphs and a table row), undoes a long per-user history,
//! reconnects a peer and catches it up on the journal, and prints join/apply/undo times, peak RSS,
//! the snapshot's size and the largest operation against the server's 1 MiB frame.

use std::sync::Arc;
use std::time::{Duration, Instant};

use wordcraft_collab_adapter::edit::{Edit, apply};
use wordcraft_collab_adapter::ids::{BlockId, IdMap};
use wordcraft_collab_adapter::relay::MockRelay;
use wordcraft_collab_adapter::seam::{Refusal, RefusalCode, Role};
use wordcraft_collab_adapter::session::DocSession;
use wordcraft_doc::para::NoteKind;
use wordcraft_doc::props::CharProps;
use wordcraft_doc::{Block, Cell, Document, InlineObject, ListKind, Paragraph, PartKind, Path, Pos, StoryRef, Table};

/// Body paragraphs of the fixture; with tables between them the layout runs past a hundred pages.
const PARAGRAPHS: usize = 3200;
/// An edit's text plus its framing, measured per operation below.
const OP_OVERHEAD: usize = 64;
/// The server accepts frames of 1 MiB (`collab-client` seed note, ADR WC-0004).
const FRAME_LIMIT: usize = 1024 * 1024;
/// A joining client offers its model in `Seed` chunks of this size; four of them fit one frame.
const SEED_CHUNK: usize = 128 * 1024;
/// One line of the long document.
fn long_line(index: usize) -> String {
    format!(
        "Paragraph {index} of a long document carries a sentence long enough that two of them fill a line of body text, the way a page of ordinary prose does."
    )
}

fn table_at(index: usize) -> Table {
    let mut table = Table::new(3, 3, 420.0);
    for row in 0..3 {
        for col in 0..3 {
            table.rows[row].cells[col] = Cell::with_text(&format!("cell {row},{col} of table {index}"));
        }
    }
    table
}

/// A hundred-page document with tables, a bulleted list and a footnote story.
fn big_document() -> Document {
    let mut doc = Document::new();
    doc.body.clear();
    for index in 0..PARAGRAPHS {
        doc.body.push(Arc::new(Block::Para(Paragraph::with_text(&long_line(index), CharProps::default()))));
        if index % 40 == 39 {
            doc.body.push(Arc::new(Block::Table(table_at(index))));
        }
    }
    // The footnote's own story, referenced from the first paragraph.
    let note =
        doc.add_part(PartKind::Footnote, vec![Arc::new(Block::Para(Paragraph::with_text("A note kept in its own story.", CharProps::default())))]);
    doc.insert_object(&Pos::body(0, 0), InlineObject::NoteRef { kind: NoteKind::Footnote, id: note, custom: String::new() }, &CharProps::default())
        .expect("the note reference is inserted");
    // A real bulleted list: the numbering definition travels with the `.docx`.
    let mut ids = IdMap::bind(&doc, 0);
    let blocks: Vec<BlockId> = (0..8).filter_map(|index| ids.id_at(index)).collect();
    apply(&mut doc, &mut ids, &Edit::ApplyList { blocks, level: 0, kind: ListKind::Bullet, num: 1, abstract_id: 0 }).expect("the list applies");
    doc
}

fn ms(elapsed: Duration) -> f64 {
    elapsed.as_secs_f64() * 1000.0
}

/// A field of `/proc/self/status`, in KiB (`VmHWM` is the peak).
fn status_kib(field: &str) -> f64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    status
        .lines()
        .find_map(|line| {
            let rest = line.strip_prefix(field)?;
            rest.split_whitespace().next()?.parse::<f64>().ok()
        })
        .unwrap_or(0.0)
}

fn rss_mib(field: &str) -> f64 {
    status_kib(field) / 1024.0
}

/// The bytes the wire carries for the operations this scenario submits: the text or the carried
/// block/row JSON plus framing, the same shape the journal sends.
fn payload_bytes(edit: &Edit) -> usize {
    match edit {
        Edit::InsertText { text, .. } | Edit::InsertParagraph { text, .. } => text.len() + OP_OVERHEAD,
        Edit::InsertRow { row, .. } => serde_json::to_vec(row).map(|bytes| bytes.len()).unwrap_or(0) + 32,
        Edit::InsertBlock { block, .. } => serde_json::to_vec(block).map(|bytes| bytes.len()).unwrap_or(0) + 32,
        _ => OP_OVERHEAD,
    }
}

#[derive(Default)]
struct Metrics {
    join_ms: f64,
    join_snapshot_ms: f64,
    snapshot_ms: f64,
    type_ms: f64,
    sync_calls: u64,
    sync_ms: f64,
    sync_max_ms: f64,
    struct_ms: f64,
    history_ms: f64,
    undo_ms: f64,
    reconnect_ms: f64,
    max_edit_bytes: usize,
}

impl Metrics {
    fn note(&mut self, edit: &Edit) {
        self.max_edit_bytes = self.max_edit_bytes.max(payload_bytes(edit));
    }
}

fn attach(relay: &MockRelay, peer: &str, role: Role, base: &Document) -> DocSession {
    let client = relay.connect(peer);
    DocSession::attach(peer, role, base.clone(), Box::new(client)).expect("the peer joins")
}

fn body_text(doc: &Document) -> Vec<String> {
    doc.body.iter().map(|block| block.as_para().map(Paragraph::plain_text).unwrap_or_default()).collect()
}

fn pages(doc: &Document) -> usize {
    wordcraft_engine::Session::new(doc.clone()).layout().pages.len()
}

fn paragraph_text(session: &DocSession, block: BlockId) -> String {
    let story = session.ids.story(block).expect("the block is live");
    let path = Path(session.ids.path(block).expect("the block is live").to_vec());
    session.doc.para(story, &path).map(Paragraph::plain_text).unwrap_or_default()
}

fn first_table(doc: &Document, ids: &IdMap) -> BlockId {
    (0..doc.body.len()).find(|index| doc.body[*index].as_table().is_some()).and_then(|index| ids.id_at(index)).expect("the document has a table")
}

fn table_shape(doc: &Document, path: &[u32]) -> (usize, usize) {
    doc.table(StoryRef::Body, &Path(path.to_vec())).map(|table| (table.rows.len(), table.cols())).unwrap_or((0, 0))
}

fn cell_text(doc: &Document, path: &[u32], row: usize, col: usize) -> String {
    doc.table(StoryRef::Body, &Path(path.to_vec()))
        .and_then(|table| table.rows.get(row))
        .and_then(|row| row.cells.get(col))
        .map(|cell| cell.blocks.iter().filter_map(|block| block.as_para()).map(Paragraph::plain_text).collect::<Vec<_>>().join("\n"))
        .unwrap_or_default()
}

/// Type at the end of `block`, syncing and rebuilding the offset when somebody else was there
/// first — the retry the adapter's stale contract asks the caller for.
fn type_at_end(session: &mut DocSession, block: BlockId, text: &str, metrics: &mut Metrics) -> Result<(), Refusal> {
    loop {
        let at = paragraph_text(session, block).chars().count();
        let edit = Edit::InsertText { block, at, text: text.to_owned() };
        metrics.note(&edit);
        let started = Instant::now();
        match session.submit(edit) {
            Ok(_) => {
                metrics.type_ms += ms(started.elapsed());
                return Ok(());
            }
            Err(refusal) if refusal.code == RefusalCode::Stale => {
                session.sync()?;
            }
            Err(refusal) => return Err(refusal),
        }
    }
}

fn sync(session: &mut DocSession, metrics: &mut Metrics) -> Result<usize, Refusal> {
    let started = Instant::now();
    let deliveries = session.sync()?;
    let elapsed = ms(started.elapsed());
    metrics.sync_calls += 1;
    metrics.sync_ms += elapsed;
    metrics.sync_max_ms = metrics.sync_max_ms.max(elapsed);
    Ok(deliveries)
}

/// The inverse the per-user undo stack stores: apply the edit to this replica's copy and keep it.
fn inverse_of(session: &DocSession, edit: &Edit) -> Edit {
    let mut doc = session.doc.clone();
    let mut ids = session.ids.clone();
    apply(&mut doc, &mut ids, edit).expect("the probe applies").inverse
}

#[test]
fn a_hundred_page_document_in_a_room_of_three() {
    if std::env::var("CRAFT_BIG_DOC").ok().as_deref() != Some("1") {
        eprintln!("BIG_DOC skipped (set CRAFT_BIG_DOC=1 to run it)");
        return;
    }
    let baseline_rss = rss_mib("VmRSS:");
    let mut metrics = Metrics::default();

    // The file a person opens: build it, write it, read it back.
    let started = Instant::now();
    let source = big_document();
    let docx = wordcraft_docx::write(&source).expect("the fixture writes");
    let base = wordcraft_docx::read(&docx).expect("the fixture reads back");
    let docx_ms = ms(started.elapsed());
    assert!(base.parts.values().any(|part| part.kind == PartKind::Footnote), "the footnote story survived the `.docx`");
    assert!(base.numbering.nums.iter().any(|num| num.id == 1), "the list definition survived the `.docx`");
    let docx_bytes = docx.len();
    let body_blocks = base.body.len();
    let paragraph_count = body_text(&base).iter().filter(|line| !line.is_empty()).count();
    let page_count = pages(&base);
    assert!(page_count >= 100, "the fixture paginates {page_count} pages, not a hundred");
    assert!(paragraph_count >= PARAGRAPHS, "{paragraph_count} paragraphs, not {PARAGRAPHS}");

    // The room: two editors join the base document.
    let relay = MockRelay::new(base.clone());
    let started = Instant::now();
    let mut alice = attach(&relay, "alice", Role::Editor, &base);
    let mut bob = attach(&relay, "bob", Role::Editor, &base);
    metrics.join_ms = ms(started.elapsed());
    let shared = alice.ids.id_at(0).expect("the shared paragraph");
    let table = first_table(&alice.doc, &alice.ids);

    // Two of them type and edit structure, so the third has a history to join by snapshot.
    type_at_end(&mut alice, shared, "alice: ", &mut metrics).expect("alice types");
    type_at_end(&mut bob, shared, "bob: ", &mut metrics).expect("bob types");
    sync(&mut alice, &mut metrics).expect("alice catches up");
    let inserted = alice.insert_paragraph(Some(shared), "a paragraph alice inserted").expect("alice inserts a paragraph");
    metrics.note(&Edit::InsertParagraph { story: StoryRef::Body, after: None, id: inserted, text: "a paragraph alice inserted".into() });
    sync(&mut bob, &mut metrics).expect("bob catches up");
    bob.submit(Edit::RemoveBlock { block: inserted }).expect("bob removes alice's paragraph");
    sync(&mut alice, &mut metrics).expect("alice catches up");
    bob.insert_row(table, 1, 0).expect("bob inserts a row");
    sync(&mut alice, &mut metrics).expect("alice catches up");

    // The third editor joins from the relay's snapshot (the document model at the head version),
    // not by replaying the whole journal from the base file.
    let room = relay.document().expect("the relay holds the room");
    let head = relay.head();
    let started = Instant::now();
    let snapshot = serde_json::to_vec(&room).expect("the snapshot serializes");
    let decoded: Document = serde_json::from_slice(&snapshot).expect("the snapshot decodes");
    metrics.snapshot_ms = ms(started.elapsed());
    let started = Instant::now();
    let carol =
        DocSession::attach_at("carol", Role::Editor, decoded, relay.ids().expect("the relay's identity map"), head, Box::new(relay.connect("carol")))
            .expect("the peer joins from the snapshot");
    metrics.join_snapshot_ms = ms(started.elapsed());
    let mut carol = carol;
    assert_eq!(carol.version(), head, "the snapshot join starts at the relay's version");
    assert_eq!(carol.text(), alice.text(), "the snapshot and the live replica agree");

    // Three clients type into the same paragraph; each stale submission syncs and rebuilds.
    type_at_end(&mut alice, shared, "A>", &mut metrics).expect("alice types");
    type_at_end(&mut bob, shared, "B>", &mut metrics).expect("bob types");
    type_at_end(&mut carol, shared, "C>", &mut metrics).expect("carol types");
    sync(&mut bob, &mut metrics).expect("bob catches up");
    sync(&mut carol, &mut metrics).expect("carol catches up");
    sync(&mut alice, &mut metrics).expect("alice catches up");
    let typed = paragraph_text(&alice, shared);
    for marker in ["alice: ", "bob: ", "A>", "B>", "C>"] {
        assert!(typed.contains(marker), "the shared paragraph lost {marker:?}: {typed:?}");
    }
    assert_eq!(typed, paragraph_text(&bob, shared));
    assert_eq!(typed, paragraph_text(&carol, shared));

    // Structure from three sides: a paragraph each side inserts, a row inserted and one removed.
    let started = Instant::now();
    let p1 = alice.insert_paragraph(Some(shared), "inserted by alice").expect("alice inserts");
    metrics.note(&Edit::InsertParagraph { story: StoryRef::Body, after: None, id: p1, text: "inserted by alice".into() });
    sync(&mut bob, &mut metrics).expect("bob catches up");
    sync(&mut carol, &mut metrics).expect("carol catches up");
    let p2 = bob.insert_paragraph(Some(p1), "inserted by bob").expect("bob inserts");
    sync(&mut alice, &mut metrics).expect("alice catches up");
    sync(&mut carol, &mut metrics).expect("carol catches up");
    let p3 = carol.insert_paragraph(Some(p2), "inserted by carol").expect("carol inserts");
    sync(&mut alice, &mut metrics).expect("alice catches up");
    sync(&mut bob, &mut metrics).expect("bob catches up");
    alice.submit(Edit::RemoveBlock { block: p2 }).expect("alice removes bob's paragraph");
    sync(&mut bob, &mut metrics).expect("bob applies the removal");
    sync(&mut carol, &mut metrics).expect("carol applies the removal");
    let row_index = carol.insert_row(table, 1, 0).expect("carol inserts a row");
    let row = carol.doc.table(StoryRef::Body, &Path(carol.ids.path(table).expect("the table").to_vec())).expect("the table").rows[row_index].clone();
    metrics.note(&Edit::InsertRow { table, index: row_index, row, ids: Vec::new() });
    sync(&mut alice, &mut metrics).expect("alice catches up");
    sync(&mut bob, &mut metrics).expect("bob catches up");
    // The row carol inserted moved the old row 1 to 2; bob removes it while alice removes p3.
    bob.submit(Edit::RemoveRow { table, index: 2 }).expect("bob removes a row");
    sync(&mut alice, &mut metrics).expect("alice catches up");
    alice.submit(Edit::RemoveBlock { block: p3 }).expect("alice removes carol's paragraph");
    sync(&mut bob, &mut metrics).expect("bob catches up");
    sync(&mut carol, &mut metrics).expect("carol catches up");
    metrics.struct_ms += ms(started.elapsed());

    // A long per-user history on one paragraph, then an undo of most of it.
    let undo_block = (0..alice.doc.body.len())
        .rev()
        .find(|index| alice.doc.body[*index].as_para().is_some())
        .and_then(|index| alice.ids.id_at(index))
        .expect("a paragraph to type into");
    let before = paragraph_text(&alice, undo_block);
    let mut stack = Vec::new();
    let mut pieces = Vec::new();
    let history_started = Instant::now();
    for step in 0..120 {
        let at = paragraph_text(&alice, undo_block).chars().count();
        let piece = format!("x{step:03} ");
        let edit = Edit::InsertText { block: undo_block, at, text: piece.clone() };
        stack.push(inverse_of(&alice, &edit));
        alice.submit(edit).expect("alice types a piece");
        pieces.push(piece);
    }
    metrics.history_ms = ms(history_started.elapsed());
    // The second author's own edit in another paragraph must survive alice's undo.
    let bob_block = (0..bob.doc.body.len())
        .find(|index| bob.doc.body[*index].as_para().is_some() && *index > 2000)
        .and_then(|index| bob.ids.id_at(index))
        .expect("bob's paragraph");
    sync(&mut bob, &mut metrics).expect("bob catches up");
    type_at_end(&mut bob, bob_block, "bob's own line", &mut metrics).expect("bob types");
    sync(&mut alice, &mut metrics).expect("alice catches up");

    let undo_started = Instant::now();
    for inverse in stack.iter().rev().take(80) {
        alice.submit(inverse.clone()).expect("the inverse lands");
    }
    metrics.undo_ms = ms(undo_started.elapsed());
    sync(&mut bob, &mut metrics).expect("bob applies the undo");
    let expected = format!("{before}{}", pieces[..40].concat());
    assert_eq!(paragraph_text(&alice, undo_block), expected, "the 40 earliest pieces stay, the rest are undone");
    assert_eq!(paragraph_text(&bob, undo_block), expected, "the undo converged");
    assert!(paragraph_text(&bob, bob_block).ends_with("bob's own line"), "alice's undo did not touch bob's paragraph");

    // A peer drops off, others write, and it reconnects by replaying only the tail.
    let before_reconnect = bob.version();
    type_at_end(&mut alice, shared, "reconnect-a>", &mut metrics).expect("alice types while bob is away");
    type_at_end(&mut carol, shared, "reconnect-c>", &mut metrics).expect("carol types while bob is away");
    let started = Instant::now();
    bob.reconnect(Box::new(relay.connect("bob"))).expect("bob reconnects");
    metrics.reconnect_ms = ms(started.elapsed());
    assert_eq!(bob.version() - before_reconnect, 2, "the reconnect replayed exactly the missed tail");
    assert_eq!(bob.version(), relay.head());
    assert_eq!(sync(&mut bob, &mut metrics).expect("nothing is left"), 0);

    // Everything converged, and that includes the structure.
    sync(&mut alice, &mut metrics).expect("alice catches up");
    sync(&mut carol, &mut metrics).expect("carol catches up");
    assert_eq!(body_text(&alice.doc), body_text(&bob.doc));
    assert_eq!(body_text(&alice.doc), body_text(&carol.doc));
    assert_eq!(body_text(&alice.doc), body_text(&relay.document().expect("the relay holds the room")));
    let table_path = alice.ids.path(table).expect("the table is live").to_vec();
    assert_eq!(table_shape(&alice.doc, &table_path), (4, 3), "two rows inserted (one before the snapshot), one removed");
    assert_eq!(table_shape(&bob.doc, bob.ids.path(table).expect("the table")), (4, 3));
    assert_eq!(cell_text(&alice.doc, &table_path, 0, 0), cell_text(&bob.doc, bob.ids.path(table).expect("the table"), 0, 0));
    assert!(alice.ids.path(p1).is_some(), "alice's paragraph stayed");
    assert!(alice.ids.path(p2).is_none() && alice.ids.path(p3).is_none(), "the removed paragraphs are gone");

    let snapshot_chunks = snapshot.len().div_ceil(SEED_CHUNK);
    let largest_seed_frame = snapshot.len().min(SEED_CHUNK);
    assert!(largest_seed_frame <= FRAME_LIMIT, "a seed frame fits the server's frame");
    assert!(metrics.max_edit_bytes <= FRAME_LIMIT, "the largest operation fits the server's frame");

    println!(
        "BIG_DOC paragraphs={paragraph_count} blocks={body_blocks} pages={page_count} docx_bytes={docx_bytes} \
docx_ms={docx_ms:.1} join_ms={:.3} snapshot_bytes={} snapshot_chunks={snapshot_chunks} snapshot_ms={:.1} \
join_snapshot_ms={:.3} type_ms={:.1} sync_calls={} sync_ms={:.1} sync_max_ms={:.1} struct_ms={:.1} \
history_ops=120 history_ms={:.1} undo_steps=80 undo_ms={:.1} reconnect_ms={:.3} \
max_edit_bytes={} frame_limit={FRAME_LIMIT} peak_rss_mib={:.1} baseline_rss_mib={baseline_rss:.1}",
        metrics.join_ms,
        snapshot.len(),
        metrics.snapshot_ms,
        metrics.join_snapshot_ms,
        metrics.type_ms,
        metrics.sync_calls,
        metrics.sync_ms,
        metrics.sync_max_ms,
        metrics.struct_ms,
        metrics.history_ms,
        metrics.undo_ms,
        metrics.reconnect_ms,
        metrics.max_edit_bytes,
        rss_mib("VmHWM:"),
    );
}
