//! Collaboration UI and app wiring (Review › Collaborate).
//!
//! The document half of the live session is the adapter seam (`wordcraft-collab-adapter`): a
//! [`DocSession`] over an in-process [`Session`] transport, which the conformance and acceptance
//! runs already exercise headless. This module puts that proven seam into the window: the feature
//! flag (off by default, so a single-user session never opens a session and never draws the panel),
//! the participants panel with each peer's role and colour, remote carets and selections on the
//! page, the viewer's UI lock, and the owner's Commit button.
//!
//! What is wired here is the whole window half: the read/presence/role controls, and the document
//! itself. A command that changes the document runs on the window's copy and its effect is
//! submitted as the adapter's edits (`bridge_command`), while the result of every delivery is
//! copied back into the window (`sync`), so an attached editor's typing replicates and a viewer
//! reads a peer's text without being able to write. The seam remains the proven headless one; this
//! module only connects the engine's command surface to it.
//!
//! The panel is plain data ([`PanelView`]) drawn by [`panel_ui`], so kittest drives it without a
//! room; the carets are resolved to screen shapes by [`caret_shapes`] from a layout, so a test
//! checks where a peer's caret lands and that the local one is left to the local caret painter.

use std::collections::BTreeSet;

use craft::behavior::kurbo::Point;
use craft::pages::ui::PlacedPage;
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Stroke};
use serde_json::{Value, json};
use wordcraft_collab_adapter::edit::{Edit, apply};
use wordcraft_collab_adapter::seam::{CommitRefusal, Committed, Cursor, Lease, Peer, Presence, Refusal, Role, Session as Transport};
use wordcraft_collab_adapter::session::DocSession;
use wordcraft_collab_adapter::text_bridge::TextBridge;
use wordcraft_collab_adapter::{BlockId, DocumentId};
use wordcraft_doc::{Document, Path, Pos};
use wordcraft_layout::DocLayout;

use crate::WordApp;

/// Where a live session is in its lifetime.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// Joined and applying the relay's answers.
    Synchronized,
    /// The last sync was refused; the session is still attached.
    Failed(String),
}

impl Status {
    /// The line the panel shows.
    fn label(&self) -> &str {
        match self {
            Status::Synchronized => "synchronized",
            Status::Failed(_) => "error",
        }
    }
}

/// One row of the participants panel: who is here, in what role, in what colour.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PanelParticipant {
    pub name: String,
    pub role: String,
    pub color: Color32,
}

/// What the participants panel shows, gathered from the session.
///
/// Plain data, not a session: a room is not a fixture, so the panel is drawn from this and kittest
/// can drive it (roles, names, focus, the keyboard path to Commit) without a live session.
#[derive(Clone, Debug, Default)]
pub struct PanelView {
    pub status: String,
    pub role: String,
    /// The role may edit (owner or editor); a viewer's read-only status is the role's.
    pub can_write: bool,
    /// The role may publish the document (owner only).
    pub can_commit: bool,
    /// The button shows, disabled, with this reason when the role may not commit.
    pub commit_blocked: Option<String>,
    pub participants: Vec<PanelParticipant>,
    /// Whose cabinet session holds the document, and whether it is this handle's.
    pub lease: Option<Lease>,
    pub last_commit: Option<Committed>,
    pub error: Option<String>,
}

/// What a click or a key in the panel asks the app to do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PanelAction {
    pub commit: bool,
}

/// How long a typing run stays joinable without a keystroke: a pause ends it, so what the person
/// types after a break gets its own Undo step. Word's own pause is about this long.
const TYPING_PAUSE_MS: f64 = 1_500.0;

/// One step of this peer's own undo history.
struct Step {
    /// The edits that take the step back, in the order its commands applied them.
    inverses: Vec<Edit>,
    /// The step ends in typing a further keystroke may join: no caret move, other command, pause
    /// or peer edit has closed the run since.
    typing: bool,
    /// When the step's newest command landed, in the app's monotonic milliseconds.
    stamp_ms: f64,
}

/// The live session the window draws: a joined replica and the panel/presence around it.
pub struct Collab {
    document: u64,
    session: DocSession,
    /// This window's end of the lock-free text line: the paragraph characters as `TextOp`s, seeded
    /// from the document the window joined on and advanced by every local text edit.
    texts: TextBridge,
    status: Status,
    last_error: Option<String>,
    last_commit: Option<Committed>,
    /// When this replica last published its presence, in the app's monotonic milliseconds.
    last_presence_ms: f64,
    /// This peer's own commands, newest last: each step holds the edits that take one command — or
    /// a run of consecutive typing — back, in the order it applied them. A peer's edits never
    /// enter here.
    undo: Vec<Step>,
    /// Steps [`Collab::undo_own`] took back, newest last, ready for [`Collab::redo_own`].
    redo: Vec<Step>,
}

impl Collab {
    /// Join `document` (whose app id is `document_id`) at `role` on `transport`.
    ///
    /// The replica is seeded from the document the window holds, so the ids the app resolves for
    /// a peer's presence are the ids the session's edits use.
    pub fn attach(doc: Document, document_id: u64, peer: &str, role: Role, transport: Box<dyn Transport>) -> Result<Collab, Refusal> {
        // Seed the text line from the document the window joins on, before the session replays the
        // room's journal onto it. The base characters are numbered identically on every replica;
        // authored characters are minted on this replica's slice after the join.
        let base = doc.clone();
        let session = DocSession::attach(peer, role, doc, transport)?;
        let texts = TextBridge::seed(DocumentId::new(format!("wordcraft:{document_id}")), session.ids.replica(), &base);
        Ok(Collab {
            document: document_id,
            session,
            texts,
            status: Status::Synchronized,
            last_error: None,
            last_commit: None,
            last_presence_ms: 0.0,
            undo: Vec::new(),
            redo: Vec::new(),
        })
    }

    /// The app's document id this session was attached to.
    pub fn document(&self) -> u64 {
        self.document
    }

    /// The replica below the panel.
    pub fn session(&self) -> &DocSession {
        &self.session
    }

    /// This window's end of the lock-free text line.
    pub fn texts(&self) -> &TextBridge {
        &self.texts
    }

    /// The text this window's text replica reads for `block`, when it holds it.
    pub fn text_of(&self, block: BlockId) -> Option<String> {
        self.texts.text(block)
    }

    /// Take the room's text line into the replica and bring the document's paragraphs to it.
    ///
    /// A peer's typed characters arrive only as `TextOp`s; projecting the merged reading into the
    /// document is what puts them on this page. Returns how many paragraphs the projection changed.
    fn sync_texts(&mut self) -> Result<usize, String> {
        for delivery in self.session.sync_crdt().map_err(|refusal| refusal.to_string())? {
            if let Ok(update) = wordcraft_collab_adapter::decode_text_update(&delivery.update) {
                self.texts.merge(&update);
            }
        }
        self.texts.project(&mut self.session.doc, &mut self.session.ids).map_err(|error| error.to_string())
    }

    /// Send `update` to the room's text line, merging it locally already done by the bridge.
    fn publish_text(&mut self, updates: Vec<wordcraft_collab_adapter::TextUpdate>) -> Result<usize, String> {
        let mut sent = 0usize;
        for update in updates {
            self.session.submit_crdt(wordcraft_collab_adapter::encode_text_update(&update)).map_err(|refusal| refusal.to_string())?;
            sent = sent.saturating_add(1);
        }
        Ok(sent)
    }

    /// What the panel shows.
    pub fn panel_view(&self, pref_enabled: bool) -> PanelView {
        let role = self.session.role();
        let can_write = role.may_edit();
        let can_commit = role.may_commit();
        let participants = self
            .session
            .peers()
            .into_iter()
            .map(|peer| PanelParticipant { color: peer_color(&peer), name: peer.id.clone(), role: role_name(peer.role).to_owned() })
            .collect();
        PanelView {
            status: if pref_enabled { self.status.label().to_owned() } else { "disconnected".to_owned() },
            role: role_name(role).to_owned(),
            can_write,
            can_commit,
            commit_blocked: (!can_commit).then(|| commit_blocked(role).to_owned()),
            participants,
            lease: self.session.lease(),
            last_commit: self.last_commit.clone(),
            error: self.last_error.clone(),
        }
    }

    /// Publish this replica's caret and selection, at most every 100 ms.
    fn publish_presence(&mut self, selection: &wordcraft_engine::Selection, now_ms: f64) {
        if now_ms - self.last_presence_ms < 100.0 {
            return;
        }
        let Some(focus) = cursor_of(&self.session, &selection.focus) else { return };
        let presence = if selection.is_collapsed() {
            Presence::caret(focus.block, focus.offset)
        } else {
            let anchor = cursor_of(&self.session, &selection.anchor).unwrap_or(focus);
            Presence::selection(anchor, focus)
        };
        let presence = presence.with_color(hex_of(&palette(color_index(self.session.peer()))));
        if self.session.set_presence(presence).is_ok() {
            self.last_presence_ms = now_ms;
        }
    }

    /// A remote peer's text position in this replica's document, when the node is here yet.
    fn position(&self, cursor: Cursor) -> Option<Pos> {
        let story = self.session.ids.story(cursor.block)?;
        let path = self.session.ids.path(cursor.block)?;
        Some(Pos::new(story, Path(path.to_vec()), cursor.offset))
    }

    /// The commit request the owner's button asks for.
    fn commit(&mut self) {
        match self.session.commit() {
            Ok(committed) => {
                self.last_error = None;
                self.last_commit = Some(committed);
            }
            Err(refusal) => self.last_error = Some(commit_refusal(&refusal)),
        }
    }

    /// Whether this peer's own history has a command to take back.
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Whether this peer's own history has an undone command to replay.
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Whether a keystroke now continues the newest step's typing run. A peer's edit, a caret
    /// move, another command and a pause all close the run, so the keystroke starts its own step.
    fn typing_continues(&self, now_ms: f64) -> bool {
        self.redo.is_empty() && self.undo.last().is_some_and(|step| step.typing && now_ms - step.stamp_ms <= TYPING_PAUSE_MS)
    }

    /// Close the open typing run: the next keystroke starts its own Undo step.
    fn close_typing(&mut self) {
        if let Some(step) = self.undo.last_mut() {
            step.typing = false;
        }
    }

    /// Record one command's inverses as this peer's newest undo step; a new command drops redo.
    ///
    /// `typing` says the command was `text.insert`; `join` that it continues the run the previous
    /// keystroke left open. A joined command is appended to the same step, so one Undo takes a
    /// typed word back the way the single-user engine's typing group does. A peer's edit never
    /// joins: it arrives as a delivery, not as this peer's command.
    fn record_own(&mut self, inverses: Vec<Edit>, typing: bool, join: bool, now_ms: f64) {
        if inverses.is_empty() {
            return;
        }
        if join
            && self.redo.is_empty()
            && let Some(step) = self.undo.last_mut()
        {
            step.inverses.extend(inverses);
            step.stamp_ms = now_ms;
            step.typing = typing;
            return;
        }
        self.undo.push(Step { inverses, typing, stamp_ms: now_ms });
        self.redo.clear();
    }

    /// Submit a recorded step back, in reverse, and return the step that replays it.
    ///
    /// A step holds the inverses of its commands in the order they applied them, so taking it
    /// back applies them newest first. The returned step holds their inverses in that application
    /// order: the other stack replays them the same way. A replay is never joinable typing.
    fn take_back(&mut self, step: Step) -> Result<Step, String> {
        let mut replay = Vec::with_capacity(step.inverses.len());
        for edit in step.inverses.into_iter().rev() {
            let before = self.session.doc.clone();
            let ids_before = self.session.ids.clone();
            let mut after = before.clone();
            let mut ids_after = ids_before.clone();
            let effect = apply(&mut after, &mut ids_after, &edit).map_err(|error| error.to_string())?;
            let inverse = effect.inverse;
            if is_text_line_edit(&edit) {
                // A typed change is authored on the text line only; the local replica advances
                // with the same primitives and the paragraph difference goes out as `TextOp`s.
                self.session.doc = after.clone();
                self.session.ids = ids_after.clone();
            } else {
                self.session.submit(edit).map_err(|refusal| refusal.to_string())?;
            }
            let updates = self.texts.reconcile(&before, &ids_before, &after, &ids_after);
            self.publish_text(updates)?;
            replay.push(inverse);
        }
        Ok(Step { inverses: replay, typing: false, stamp_ms: craft::platform::clock::monotonic_ms() })
    }

    /// Take back this peer's newest `count` steps; a peer's edits are never part of them.
    fn undo_own(&mut self, count: usize) -> Result<usize, String> {
        let mut done = 0;
        while done < count {
            let Some(step) = self.undo.pop() else { break };
            let replay = self.take_back(step)?;
            self.redo.push(replay);
            done += 1;
        }
        Ok(done)
    }

    /// Replay this peer's newest undone `count` steps into the room.
    fn redo_own(&mut self, count: usize) -> Result<usize, String> {
        let mut done = 0;
        while done < count {
            let Some(step) = self.redo.pop() else { break };
            let replay = self.take_back(step)?;
            self.undo.push(replay);
            done += 1;
        }
        Ok(done)
    }
}

/// Attach a live session to the window. The host (or a test) hands the transport; the window seeds
/// it from the document it shows and then shows the room's document, which carries whatever the
/// join replayed. Returns the refusal in words when the join fails.
pub fn attach(app: &mut WordApp, peer: &str, role: Role, transport: Box<dyn Transport>) -> Result<(), String> {
    let document = app.session.document_id();
    let session = Collab::attach(app.session.doc.clone(), document, peer, role, transport).map_err(|refusal| refusal.to_string())?;
    // The room's document is the one the session applied its join to: replacing the window's copy
    // with it is what makes a joiner see the room's text without re-seeding a second replica.
    app.session.doc = session.session.doc.clone();
    app.session.touch();
    app.collab = Some(session);
    app.session.prefs.collab.enabled = true;
    app.status(crate::i18n::fmt(tl!("Joined the collaboration session as {role}"), &[("role", role_name(role))]));
    Ok(())
}

/// Take the deliveries the relay sequenced since the last frame and show their result in the window.
///
/// Returns how many operations were applied. The window's document is the replica's document: the
/// session applies every edit through the document primitives, so copying the replica back is what
/// puts a peer's typing on this page. Nothing is sent.
pub fn sync(app: &mut WordApp) -> usize {
    let Some(collab) = app.collab.as_mut() else { return 0 };
    if collab.document != app.session.document_id() {
        return 0;
    }
    let mut changed = 0usize;
    match collab.session.sync() {
        Ok(0) => {}
        Ok(count) => {
            collab.close_typing();
            changed = changed.saturating_add(count);
            collab.status = Status::Synchronized;
        }
        Err(refusal) => {
            collab.status = Status::Failed(refusal.to_string());
        }
    }
    // A structured edit carries its text itself and projects the same reading onto the text line;
    // only the text line's *new* characters (a peer's typing) move the page here.
    match collab.sync_texts() {
        Ok(projected) if projected > 0 => {
            changed = changed.saturating_add(projected);
            // A peer's text ends this peer's typing run the way another person's keystroke does.
            collab.close_typing();
        }
        Ok(_) => {}
        Err(_) => {}
    }
    if changed > 0 {
        app.session.doc = collab.session.doc.clone();
        app.session.touch();
    }
    changed
}

/// Rejoin the room through a new transport, replaying only what this replica missed, and show the
/// result. Returns the refusal in words when the rejoin fails.
pub fn reconnect(app: &mut WordApp, transport: Box<dyn Transport>) -> Result<(), String> {
    let Some(collab) = app.collab.as_mut() else { return Err("no live session".into()) };
    collab.session.reconnect(transport).map_err(|refusal| refusal.to_string())?;
    // The rejoin's text replay is the whole journal; merging it is idempotent and keeps the text
    // replica current while the structured line replays only what this window missed.
    let _ = collab.sync_texts();
    // The rejoin may have replayed a peer's edits: a keystroke after it starts a fresh step.
    collab.close_typing();
    collab.status = Status::Synchronized;
    app.session.doc = collab.session.doc.clone();
    app.session.touch();
    Ok(())
}

/// Commands the engine keeps in its open typing group; a run of them is one Undo step in a room
/// as it is in single-user mode.
fn is_typing_command(id: &str) -> bool {
    id == "text.insert"
}

/// Carry the effect of a local command into the room.
///
/// The window already ran the command on its document; this compares the document it started from
/// with the one it has now and submits the difference to the replica. On success the window shows
/// the replica's document, which is the same text with the session's identities. When the
/// difference cannot be carried (a comment, a revision, a list) the window is put back to the
/// replica's document and the command is refused, so two replicas never quietly diverge.
///
/// `continues_run` is the engine's own typing gate sampled before the command: when it was open
/// and the command is `text.insert`, the keystroke joins the previous one's step, so one Undo
/// takes a typed word back — the single-user engine's typing group, mirrored in the room. A
/// keystroke that arrived in the same relay batch as a peer's edit starts a fresh step instead.
pub fn bridge_command(app: &mut WordApp, before: &Document, id: &str, continues_run: bool) -> Result<(), String> {
    let Some(collab) = app.collab.as_mut() else { return Ok(()) };
    if collab.document != app.session.document_id() {
        return Ok(());
    }
    if !collab.session.role().may_edit() {
        app.session.doc = collab.session.doc.clone();
        return Err(tl!("This session is read-only").to_owned());
    }
    let typing = is_typing_command(id);
    let now_ms = craft::platform::clock::monotonic_ms();
    let version_before = collab.session.version();
    let join = typing && continues_run && collab.typing_continues(now_ms);
    let ids_before = collab.session.ids.clone();
    let edits = match wordcraft_collab_adapter::diff::diff(before, &app.session.doc, &mut collab.session.ids) {
        Ok(edits) => edits,
        Err(error) => {
            app.session.doc = collab.session.doc.clone();
            return Err(crate::i18n::fmt(
                tl!("The live session cannot carry this edit ({reason}); nothing was changed"),
                &[("reason", &error.to_string())],
            ));
        }
    };
    // A typed change is authored on the text line only: the local replica takes the command's
    // result and the paragraph difference goes out as `TextOp`s, with no second textual structured
    // edit. A structural or formatting change travels on the structured line, and its characters
    // are carried onto the text line afterwards.
    let text_line_only = is_text_line_diff(&edits);
    let submitted = if text_line_only { 0 } else { edits.len() as u64 };
    let mut inverses = Vec::new();
    let mut after = before.clone();
    let mut ids_after = ids_before.clone();
    for edit in &edits {
        let effect = match apply(&mut after, &mut ids_after, edit) {
            Ok(effect) => effect,
            Err(error) => {
                collab.record_own(inverses, typing, join, now_ms);
                app.session.doc = collab.session.doc.clone();
                return Err(crate::i18n::fmt(
                    tl!("The live session cannot carry this edit ({reason}); nothing was changed"),
                    &[("reason", &error.to_string())],
                ));
            }
        };
        let inverse = effect.inverse;
        if !text_line_only && let Err(refusal) = collab.session.submit(edit.clone()) {
            collab.record_own(inverses, typing, join, now_ms);
            app.session.doc = collab.session.doc.clone();
            return Err(crate::i18n::fmt(tl!("The live session refused this edit ({reason})"), &[("reason", &refusal.to_string())]));
        }
        // A text-line-only command's run patch is the diff's companion to the typed characters;
        // its inverse would be a structured edit over text the structured line never received, so
        // the step keeps only the text edit's inverse.
        if !(text_line_only && matches!(edit, Edit::SetFormat { .. })) {
            inverses.push(inverse);
        }
    }
    if text_line_only {
        collab.session.doc = after.clone();
        collab.session.ids = ids_after.clone();
    }
    // Carry this command's character change onto the lock-free text line and into the room. A
    // refusal here does not lose a document edit the structured line already sequenced.
    let updates = collab.texts.reconcile(before, &ids_before, &after, &ids_after);
    let _ = collab.publish_text(updates);
    // Take the room's structured tail first, then its text line: a peer's typing arrives only
    // there, and a projection change means somebody else wrote in between, so this keystroke
    // starts a step of its own.
    let _ = collab.session.sync();
    let projected = collab.sync_texts().unwrap_or(0);
    let peer_edit = collab.session.version() > version_before.saturating_add(submitted) || projected > 0;
    collab.record_own(inverses, typing, join && !peer_edit, now_ms);
    app.session.doc = collab.session.doc.clone();
    app.session.touch();
    Ok(())
}

/// Leave the session; the document keeps what it has and the window returns to single-user mode.
pub fn detach(app: &mut WordApp) {
    if app.collab.take().is_some() {
        app.status(tl!("Left the collaboration session"));
    }
    app.session.prefs.collab.enabled = false;
}

/// Whether a room lives in this window right now and covers the document it shows.
pub fn is_live(app: &WordApp) -> bool {
    app.collab.as_ref().is_some_and(|collab| collab.document == app.session.document_id())
}

/// Whether `edit` authors only characters in a paragraph, so the text line is its only author.
fn is_text_line_edit(edit: &Edit) -> bool {
    match edit {
        Edit::InsertText { text, .. } => !text.contains('\u{FFFC}'),
        Edit::DeleteRange { .. } => true,
        _ => false,
    }
}

/// Whether the whole diff of a command is plain paragraph text: typing or deleting characters,
/// possibly with the run patch the diff adds beside them. Such a command goes to the text line
/// only; a structural, object-carrying or formatting-only command stays on the structured line.
fn is_text_line_diff(edits: &[Edit]) -> bool {
    let mut blocks: BTreeSet<BlockId> = BTreeSet::new();
    for edit in edits {
        match edit {
            Edit::InsertText { block, text, .. } if !text.contains('\u{FFFC}') => {
                blocks.insert(*block);
            }
            Edit::DeleteRange { block, .. } => {
                blocks.insert(*block);
            }
            Edit::SetFormat { .. } => {}
            _ => return false,
        }
    }
    !blocks.is_empty()
        && edits.iter().all(|edit| match edit {
            Edit::SetFormat { block, .. } => blocks.contains(block),
            _ => true,
        })
}

/// Commands that belong to this window or the cabinet, never to a room.
const LOCAL_PREFIXES: &[&str] =
    &["file.", "ui.", "view.", "tools.", "collab.", "edit.undo", "edit.redo", "edit.repeat", "review.readAloud", "help.", "app."];

/// Whether `id` changes the document and therefore must be refused to a viewer.
fn is_editing(app: &WordApp, id: &str) -> bool {
    if LOCAL_PREFIXES.iter().any(|prefix| id.starts_with(prefix)) {
        return false;
    }
    app.session.registry.get(id).is_some_and(|spec| spec.mutates)
}

/// Whether a command's effect must travel to the room: a live session covers the shown document
/// and the command changes the document.
pub fn bridgeable(app: &WordApp, id: &str) -> bool {
    is_live(app) && is_editing(app, id)
}

/// Refuse a document edit on a read-only session before the engine runs it.
pub fn viewer_refusal(app: &WordApp, id: &str) -> Option<String> {
    let collab = app.collab.as_ref()?;
    if collab.document != app.session.document_id() || !is_editing(app, id) {
        return None;
    }
    if collab.session.role().may_edit() {
        return None;
    }
    Some(tl!("This session is read-only").to_owned())
}

/// Refuse Repeat in a live room: it re-runs a command inside the engine, where the room's bridge
/// cannot see it, so it would change the window without reaching the replica. Undo and Redo are
/// answered from this peer's own inverses instead ([`undo_redo`]).
pub fn repeat_refusal(app: &WordApp, id: &str) -> Option<String> {
    let collab = app.collab.as_ref()?;
    if collab.document != app.session.document_id() {
        return None;
    }
    (id == "edit.repeat").then(|| tl!("Repeat is not carried into a live session yet").to_owned())
}

/// Answer Undo, Redo and Undo Actions from this peer's own inverses in a live room.
///
/// Returns `None` when no live session covers the shown document (the engine's single-user stack
/// answers, unchanged) or `id` is not an undo command. Otherwise the newest recorded group is
/// submitted back, so a peer's edits in the room stay; the window then shows the replica's result.
pub fn undo_redo(app: &mut WordApp, id: &str, params: &Value) -> Option<Result<Value, String>> {
    let collab = app.collab.as_mut()?;
    if collab.document != app.session.document_id() {
        return None;
    }
    let count = match id {
        "edit.undo" | "edit.redo" => 1,
        "edit.undoTo" => {
            let Some(n) = wordcraft_engine::p::u64(params, "count") else {
                return Some(Err(tl!("`count` (whole number, 1 or more) is required").to_owned()));
            };
            if n == 0 {
                return Some(Err(tl!("`count` must be 1 or more").to_owned()));
            }
            usize::try_from(n).unwrap_or(usize::MAX)
        }
        _ => return None,
    };
    let redoing = id == "edit.redo";
    let result = if redoing { collab.redo_own(count) } else { collab.undo_own(count) };
    let outcome = match result {
        Ok(0) => Err({
            let nothing = if redoing { tl!("there is nothing to redo") } else { tl!("there is nothing to undo") };
            nothing.to_owned()
        }),
        Ok(done) => {
            let depth = if redoing { collab.undo.len() } else { collab.redo.len() };
            Ok(if redoing { json!({"redone": done, "depth": depth}) } else { json!({"undone": done, "depth": depth}) })
        }
        Err(error) => {
            collab.status = Status::Failed(error.clone());
            collab.last_error = Some(error.clone());
            Err(crate::i18n::fmt(tl!("The live session cannot carry this edit ({reason})"), &[("reason", &error)]))
        }
    };
    app.session.doc = collab.session.doc.clone();
    app.session.touch();
    if outcome.is_ok() {
        collab.status = Status::Synchronized;
        collab.last_error = None;
    }
    Some(outcome)
}

/// The ribbon's enabled state for Undo/Redo in a live room: this peer's own history, not the
/// engine's single-user stack. `None` when no live session covers the shown document.
pub fn own_history_gate(app: &WordApp, id: &str) -> Option<bool> {
    let collab = app.collab.as_ref()?;
    if collab.document != app.session.document_id() {
        return None;
    }
    match id {
        "edit.undo" | "edit.undoTo" => Some(collab.can_undo()),
        "edit.redo" => Some(collab.can_redo()),
        _ => None,
    }
}

/// Poll the session once per frame, show what it applied and publish this window's presence.
pub fn tick(app: &mut WordApp, ctx: &egui::Context) {
    if sync(app) > 0 {
        ctx.request_repaint();
    }
    let Some(collab) = app.collab.as_mut() else { return };
    if collab.document != app.session.document_id() {
        return;
    }
    let now = craft::platform::clock::monotonic_ms();
    collab.publish_presence(&app.session.sel, now);
    // Answers arrive on the transport's thread; listen without redrawing at full speed.
    ctx.request_repaint_after(std::time::Duration::from_millis(100));
}

/// The panel's window, when the feature is on or a session is attached.
pub fn panel(app: &mut WordApp, ctx: &egui::Context) {
    if let Some(collab) = app.collab.as_ref()
        && collab.document != app.session.document_id()
    {
        // The session belongs to another window's document; this window draws its own state.
        return;
    }
    let enabled = app.session.prefs.collab.enabled;
    if app.collab.is_none() && !enabled {
        return;
    }
    let view = match app.collab.as_ref() {
        Some(collab) => collab.panel_view(enabled),
        None => PanelView {
            status: "not connected".to_owned(),
            role: String::new(),
            commit_blocked: Some("The session is not connected to a room".to_owned()),
            ..PanelView::default()
        },
    };
    let action = panel_window(ctx, &view);
    if action.commit
        && let Some(collab) = app.collab.as_mut()
    {
        collab.commit();
    }
}

fn panel_window(ctx: &egui::Context, view: &PanelView) -> PanelAction {
    let mut action = PanelAction::default();
    egui::Window::new(tl!("Collaboration")).anchor(Align2::RIGHT_BOTTOM, egui::vec2(-12.0, -12.0)).resizable(false).collapsible(true).show(
        ctx,
        |ui| {
            action = panel_ui(ui, view);
        },
    );
    action
}

/// Draw the panel's contents; separated from the window so a test can render it with kittest and
/// read the action a click or an Enter on the focused button produced.
pub fn panel_ui(ui: &mut egui::Ui, view: &PanelView) -> PanelAction {
    let mut action = PanelAction::default();
    ui.horizontal(|ui| {
        ui.label(tl!(view.status.as_str()));
        if !view.role.is_empty() {
            ui.separator();
            ui.label(tl!(view.role.as_str()));
        }
        if view.can_commit && ui.button(tl!("Commit")).clicked() {
            action.commit = true;
        }
        if let Some(reason) = &view.commit_blocked {
            ui.add_enabled(false, egui::Button::new(tl!("Commit"))).on_hover_text(tl!(reason.as_str()));
        }
    });
    ui.separator();
    for participant in &view.participants {
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, egui::CornerRadius::same(2), participant.color);
            ui.label(format!("{} · {}", participant.name, tl!(participant.role.as_str())));
        });
    }
    if let Some(error) = &view.error {
        ui.separator();
        ui.colored_label(ui.visuals().error_fg_color, error);
    }
    if let Some(commit) = &view.last_commit {
        ui.separator();
        ui.label(crate::i18n::fmt(tl!("Committed version {version}"), &[("version", &commit.version.to_string())]));
        ui.label(format!("etag {}", commit.etag));
    }
    if let Some(lease) = &view.lease {
        ui.separator();
        if lease.held {
            ui.label(crate::i18n::fmt(tl!("session {session}"), &[("session", &lease.session)]));
        } else if view.can_write {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                crate::i18n::fmt(
                    tl!("Another cabinet session holds this document; writing resumes when it has been silent (session {session})"),
                    &[("session", &lease.session)],
                ),
            );
        } else {
            ui.label(crate::i18n::fmt(tl!("session {session} · read-only"), &[("session", &lease.session)]));
        }
    }
    action
}

/// A remote caret resolved on this replica: whose it is, its colour, and the document positions
/// this replica can draw it at. Resolving the session's block ids to paths is [`Collab::position`]'s
/// job; the drawing below works from these marks, so it can be tested without a session.
#[derive(Clone, Debug)]
pub struct CaretMark {
    pub client: String,
    pub color: Color32,
    pub selection: Option<(Pos, Pos)>,
    pub cursor: Option<Pos>,
}

/// A painted remote caret: its bar on the page, where its name sits and its selection's boxes.
#[derive(Clone, Debug)]
pub struct CaretShape {
    pub client: String,
    pub color: Color32,
    pub bar: Option<(Pos2, Pos2)>,
    pub name_at: Option<Pos2>,
    pub selection: Vec<Rect>,
}

/// Resolve every other peer's presence to this replica's positions. The local caret is left out:
/// the window's own caret painter draws it.
fn caret_marks(collab: &Collab) -> Vec<CaretMark> {
    let own = collab.session.peer().to_owned();
    let mut marks = Vec::new();
    for peer in collab.session.peers() {
        if peer.id == own {
            continue;
        }
        let Peer { id, presence, .. } = peer;
        let cursor = presence.caret.and_then(|cursor| collab.position(cursor));
        let selection = presence.selection.and_then(|(anchor, focus)| Some((collab.position(anchor)?, collab.position(focus)?)));
        let color = presence.color.as_deref().and_then(parse_color).unwrap_or_else(|| palette(color_index(&id)));
        if cursor.is_some() || selection.is_some() {
            marks.push(CaretMark { client: id, color, selection, cursor });
        }
    }
    marks
}

/// Place the marks on the pages: a caret's bar, its name's position and its selection's boxes.
///
/// Pure geometry (no painter), so a test checks where a peer's caret lands on screen.
pub fn caret_shapes(layout: &DocLayout, pages: &[PlacedPage], doc: &Document, marks: &[CaretMark]) -> Vec<CaretShape> {
    let mut shapes = Vec::new();
    for mark in marks {
        let mut selection = Vec::new();
        if let Some((anchor, focus)) = &mark.selection {
            let (a, b) = if anchor <= focus { (anchor, focus) } else { (focus, anchor) };
            for (page, rect) in layout.selection_rects(doc, a, b, 0) {
                if let Some(placed) = pages.iter().find(|placed| placed.page == page) {
                    let scale = placed.scale as f32;
                    selection.push(Rect::from_min_size(
                        placed.to_screen(Point::new(f64::from(rect.x), f64::from(rect.y))),
                        egui::vec2(rect.w * scale, rect.h * scale),
                    ));
                }
            }
        }
        let Some(pos) = &mark.cursor else {
            if !selection.is_empty() {
                // A selection without a caret still shows where the peer is.
                shapes.push(CaretShape { client: mark.client.clone(), color: mark.color, bar: None, name_at: None, selection });
            }
            continue;
        };
        let Some((top, bottom)) = caret_at(layout, pages, pos) else { continue };
        shapes.push(CaretShape {
            client: mark.client.clone(),
            color: mark.color,
            bar: Some((top, bottom)),
            name_at: Some(Pos2::new(top.x + 2.0, top.y - 2.0)),
            selection,
        });
    }
    shapes
}

/// Remote carets and selections, drawn over the pages next to the local caret.
pub fn draw_carets(app: &WordApp, ui: &egui::Ui, layout: &DocLayout, pages: &[PlacedPage]) {
    let Some(collab) = app.collab.as_ref() else { return };
    if collab.document != app.session.document_id() {
        return;
    }
    let painter: &Painter = ui.painter();
    for shape in caret_shapes(layout, pages, &app.session.doc, &caret_marks(collab)) {
        for rect in &shape.selection {
            painter.rect_filled(*rect, 0.0, shape.color.gamma_multiply(0.22));
        }
        if let (Some((top, bottom)), Some(name_at)) = (shape.bar, shape.name_at) {
            painter.line_segment([top, bottom], Stroke::new(1.5, shape.color));
            painter.text(name_at, Align2::LEFT_BOTTOM, &shape.client, FontId::proportional(10.0), shape.color);
        }
    }
}

fn caret_at(layout: &DocLayout, pages: &[PlacedPage], pos: &Pos) -> Option<(Pos2, Pos2)> {
    let caret = layout.caret_on(pos, 0)?;
    let placed = pages.iter().find(|placed| placed.page == caret.page)?;
    let x = placed.rect.min.x + caret.x * placed.scale as f32;
    let y0 = placed.rect.min.y + caret.top * placed.scale as f32;
    Some((Pos2::new(x, y0), Pos2::new(x, y0 + caret.height * placed.scale as f32)))
}

/// The session position of a text point, when the block is in the session's id map.
fn cursor_of(session: &DocSession, pos: &Pos) -> Option<Cursor> {
    session.ids.id_for_story(pos.story, &pos.path.0).map(|block| Cursor { block, offset: pos.off })
}

/// A peer's colour: the host's when it assigned one, otherwise a stable palette entry.
fn peer_color(peer: &Peer) -> Color32 {
    peer.presence.color.as_deref().and_then(parse_color).unwrap_or_else(|| palette(color_index(&peer.id)))
}

fn role_name(role: Role) -> &'static str {
    match role {
        Role::Owner => "owner",
        Role::Editor => "editor",
        Role::Viewer => "viewer",
    }
}

fn commit_blocked(role: Role) -> &'static str {
    if role.may_edit() { "Only the owner can commit this document" } else { "This session is read-only" }
}

fn commit_refusal(refusal: &CommitRefusal) -> String {
    refusal.to_string()
}

fn color_index(id: &str) -> usize {
    // A stable small hash: two windows of one session agree on a peer's fallback colour.
    id.bytes().fold(0usize, |hash, byte| hash.wrapping_mul(31).wrapping_add(usize::from(byte)))
}

fn palette(index: usize) -> Color32 {
    const PALETTE: [Color32; 6] = [
        Color32::from_rgb(0x1f, 0x77, 0xb4),
        Color32::from_rgb(0xd6, 0x27, 0x28),
        Color32::from_rgb(0x2c, 0xa0, 0x2c),
        Color32::from_rgb(0xff, 0x7f, 0x0e),
        Color32::from_rgb(0x94, 0x67, 0xbd),
        Color32::from_rgb(0x17, 0xbe, 0xcf),
    ];
    PALETTE[index % PALETTE.len()]
}

fn parse_color(hex: &str) -> Option<Color32> {
    let value = u32::from_str_radix(hex.trim_start_matches('#'), 16).ok()?;
    Some(Color32::from_rgb((value >> 16) as u8, (value >> 8) as u8, value as u8))
}

fn hex_of(color: &Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b())
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::{NodeT, Queryable};

    use wordcraft_collab_adapter::relay::MockRelay;
    use wordcraft_doc::StoryRef;
    use wordcraft_engine::{Selection, Session};

    fn owner_view() -> PanelView {
        PanelView {
            status: "synchronized".into(),
            role: "owner".into(),
            can_write: true,
            can_commit: true,
            participants: vec![
                PanelParticipant { name: "alice".into(), role: "owner".into(), color: palette(0) },
                PanelParticipant { name: "bob".into(), role: "editor".into(), color: palette(1) },
            ],
            lease: Some(Lease { session: "session-7".into(), held: true }),
            ..PanelView::default()
        }
    }

    fn panel_harness(view: PanelView) -> (egui_kittest::Harness<'static, PanelView>, std::rc::Rc<std::cell::RefCell<PanelAction>>) {
        let action = std::rc::Rc::new(std::cell::RefCell::new(PanelAction::default()));
        let seen = action.clone();
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(420.0, 320.0)).build_ui_state(
            move |ui, view: &mut PanelView| {
                let next = panel_ui(ui, view);
                let mut seen_action = seen.borrow_mut();
                seen_action.commit |= next.commit;
            },
            view,
        );
        h.run_steps(3);
        (h, action)
    }

    /// The panel names every peer with its role, and the owner reaches Commit with the keyboard.
    #[test]
    fn the_panel_names_the_peers_and_the_owner_commits_from_the_keyboard() {
        let (mut h, action) = panel_harness(owner_view());
        assert!(h.query_by_label("alice · owner").is_some(), "the owner's name and role are shown");
        assert!(h.query_by_label("bob · editor").is_some(), "an editor's name and role are shown");
        assert!(h.query_by_label("session session-7").is_some(), "the cabinet session the lease names is shown");

        h.get_by_label("Commit").focus();
        h.run_steps(1);
        h.key_press(egui::Key::Enter);
        h.run_steps(2);
        assert!(action.borrow().commit, "Enter on the focused Commit asks the session to commit");
    }

    /// An editor may write but not commit: the button is there, disabled, and names the role.
    #[test]
    fn an_editors_commit_is_disabled_and_names_the_restriction() {
        let view = PanelView {
            role: "editor".into(),
            can_commit: false,
            commit_blocked: Some("Only the owner can commit this document".into()),
            ..owner_view()
        };
        let (mut h, action) = panel_harness(view);
        let commit = h.get_by_label("Commit");
        assert!(commit.accesskit_node().is_disabled(), "an editor's Commit is disabled");
        commit.focus();
        h.run_steps(1);
        h.key_press(egui::Key::Enter);
        h.run_steps(2);
        assert!(!action.borrow().commit, "a disabled Commit is not activated by the keyboard");
    }

    /// A viewer never had the write lease to lose: the panel names the role, not another session.
    #[test]
    fn a_viewers_panel_is_read_only() {
        let view = PanelView {
            role: "viewer".into(),
            can_write: false,
            can_commit: false,
            commit_blocked: Some("This session is read-only".into()),
            lease: Some(Lease { session: "session-9".into(), held: false }),
            ..owner_view()
        };
        let (h, _) = panel_harness(view);
        assert!(h.query_by_label("session session-9 · read-only").is_some(), "the role, not the lease, is the reason");
    }

    /// A remote caret lands where its position is on the page, carries the peer's colour and name,
    /// a selection marks the range, and the pages' screen rectangles move it with the page.
    #[test]
    fn remote_carets_are_placed_named_and_moved_with_the_page() {
        let mut app = WordApp::new(Session::new(Document::from_text("Hello world")), crate::Services::default());
        let layout = app.session.layout();
        let page = layout.pages.first().expect("a page");
        let pages = vec![PlacedPage::new(0, Rect::from_min_size(Pos2::ZERO, egui::vec2(page.w, page.h)), 1.0, (0.0, page.h))];
        let alice = palette(0);
        let bob = palette(1);
        let marks = vec![
            CaretMark { client: "alice".into(), color: alice, selection: None, cursor: Some(Pos::body(0, 3)) },
            CaretMark { client: "bob".into(), color: bob, selection: Some((Pos::body(0, 0), Pos::body(0, 5))), cursor: Some(Pos::body(0, 5)) },
        ];
        let shapes = caret_shapes(&layout, &pages, &app.session.doc, &marks);
        assert_eq!(shapes.len(), 2, "both peers are drawn");
        assert_eq!(shapes[0].client, "alice");
        assert_eq!(shapes[0].color, alice);
        let (top, bottom) = shapes[0].bar.expect("a caret bar");
        assert!(bottom.y > top.y, "the bar has the line's height");
        assert_eq!(shapes[0].name_at.expect("a name position").x, top.x + 2.0, "the name sits beside its caret");
        assert!(shapes[1].selection.iter().any(|rect| rect.width() > 0.0), "bob's selection is marked");

        let lowered = vec![PlacedPage::new(0, pages[0].rect.translate(egui::vec2(0.0, 100.0)), 1.0, pages[0].band)];
        let moved = caret_shapes(&layout, &lowered, &app.session.doc, &marks);
        assert_eq!(moved[0].bar.expect("a caret bar").0.y, top.y + 100.0, "the caret follows the page on screen");
    }

    /// Single-user mode is the default: no session, no panel, and a document edit just runs.
    #[test]
    fn the_feature_is_off_by_default_and_a_single_user_session_is_untouched() {
        let mut app = WordApp::new(Session::new(Document::from_text("Hello")), crate::Services::default());
        assert!(!app.session.prefs.collab.enabled, "collaboration is off by default");
        assert!(app.collab.is_none(), "no room is opened");
        assert!(viewer_refusal(&app, "text.insert").is_none(), "a single-user document edits normally");
        app.run("text.insert", serde_json::json!({"text": "!"})).expect("typing works in single-user mode");
        app.run("edit.undo", serde_json::json!({})).expect("single-user undo still runs on the engine's stack");
        assert_eq!(app.session.doc.plain_text(StoryRef::Body), "Hello", "the engine took the single-user edit back");
    }

    /// A viewer is locked in the UI: a mutating command is refused before the engine sees it, and
    /// the document does not move. The same command for an editor runs.
    #[test]
    fn a_viewer_is_refused_by_the_ui_and_an_editor_is_not() {
        let mut app = WordApp::new(Session::new(Document::from_text("Hello")), crate::Services::default());
        let relay = MockRelay::new(app.session.doc.clone());
        attach(&mut app, "victor", Role::Viewer, Box::new(relay.connect("victor"))).expect("the viewer joins");
        let before = app.session.doc.plain_text(StoryRef::Body);
        let refused = app.run("text.insert", serde_json::json!({"text": "x"})).expect_err("a viewer does not write");
        assert!(refused.contains("read-only"), "{refused}");
        assert_eq!(app.session.doc.plain_text(StoryRef::Body), before, "nothing was edited");

        let mut editor = WordApp::new(Session::new(Document::from_text("Hello")), crate::Services::default());
        let relay = MockRelay::new(editor.session.doc.clone());
        attach(&mut editor, "alice", Role::Editor, Box::new(relay.connect("alice"))).expect("the editor joins");
        editor.run("text.insert", serde_json::json!({"text": "!"})).expect("an editor writes");
        assert_eq!(editor.session.doc.plain_text(StoryRef::Body), "!Hello");
    }

    /// The session's presence round-trips through the page: a peer's caret and colour become a
    /// mark this replica can place, and the local peer is left out.
    #[test]
    fn a_peers_presence_reaches_the_caret_marks() {
        let mut app = WordApp::new(Session::new(Document::from_text("Hello world")), crate::Services::default());
        let relay = MockRelay::new(app.session.doc.clone());
        let mut alice = DocSession::attach("alice", Role::Editor, app.session.doc.clone(), Box::new(relay.connect("alice"))).expect("alice joins");
        let bob = Collab::attach(app.session.doc.clone(), app.session.document_id(), "bob", Role::Editor, Box::new(relay.connect("bob")))
            .expect("bob joins");
        let block = alice.ids.id_for(&[0]).expect("the paragraph has an id");
        alice
            .set_presence(Presence::selection(Cursor { block, offset: 0 }, Cursor { block, offset: 5 }).with_color("#2ca02c"))
            .expect("alice publishes");
        let marks = caret_marks(&bob);
        assert_eq!(marks.len(), 1, "bob sees alice, not himself");
        assert_eq!(marks[0].client, "alice");
        assert_eq!(marks[0].color, Color32::from_rgb(0x2c, 0xa0, 0x2c));
        assert!(marks[0].cursor.is_some(), "the focus is this replica's position");
        assert!(marks[0].selection.is_some(), "the selection is this replica's range");
        app.collab = Some(bob);
        assert!(is_live(&app), "the session covers the document the window shows");
        let attached = app.collab.as_ref().expect("attached");
        assert!(cursor_of(attached.session(), &Pos::body(0, 0)).is_some(), "the app's positions become session ids");
    }

    /// Two windows over one room: an editor's command becomes an edit the viewer's window shows,
    /// and the viewer's own edit is refused before the engine writes.
    #[test]
    fn two_windows_one_document_an_edit_crosses_and_a_viewer_reads_it() {
        let doc = Document::from_text("Hello");
        let relay = MockRelay::new(doc.clone());
        let mut alice = WordApp::new(Session::new(doc.clone()), crate::Services::default());
        let mut victor = WordApp::new(Session::new(doc.clone()), crate::Services::default());
        attach(&mut alice, "alice", Role::Editor, Box::new(relay.connect("alice"))).expect("the editor joins");
        attach(&mut victor, "victor", Role::Viewer, Box::new(relay.connect("victor"))).expect("the viewer joins");

        alice.run("text.insert", serde_json::json!({"text": "Hi "})).expect("the editor types");
        assert_eq!(alice.session.doc.plain_text(StoryRef::Body), "Hi Hello", "the editor's own command lands in the room");

        assert!(sync(&mut victor) > 0, "the viewer's frame takes the delivery");
        assert_eq!(victor.session.doc.plain_text(StoryRef::Body), "Hi Hello", "the viewer sees the editor's text");

        let before = victor.session.doc.plain_text(StoryRef::Body);
        let refused = victor.run("text.insert", serde_json::json!({"text": "x"})).expect_err("a viewer does not write");
        assert!(refused.contains("read-only"), "{refused}");
        assert_eq!(victor.session.doc.plain_text(StoryRef::Body), before, "nothing was edited");
    }

    /// A window that drops its transport and rejoins replays exactly what it missed and shows it.
    #[test]
    fn a_reconnected_window_replays_the_edits_it_missed() {
        let doc = Document::from_text("Hello");
        let relay = MockRelay::new(doc.clone());
        let mut alice = WordApp::new(Session::new(doc.clone()), crate::Services::default());
        let mut bob = WordApp::new(Session::new(doc.clone()), crate::Services::default());
        attach(&mut alice, "alice", Role::Editor, Box::new(relay.connect("alice"))).expect("alice joins");
        attach(&mut bob, "bob", Role::Editor, Box::new(relay.connect("bob"))).expect("bob joins");

        alice.run("text.insert", serde_json::json!({"text": "A"})).expect("alice types");
        // Bob drops the room before taking the edit and rejoins through a fresh handle.
        reconnect(&mut bob, Box::new(relay.connect("bob"))).expect("bob rejoins");
        assert_eq!(bob.session.doc.plain_text(StoryRef::Body), "AHello", "the rejoin replays the edit bob missed");

        alice.run("text.insert", serde_json::json!({"text": "B"})).expect("alice types again");
        assert!(sync(&mut bob) > 0, "bob takes the next delivery");
        assert_eq!(bob.session.doc.plain_text(StoryRef::Body), alice.session.doc.plain_text(StoryRef::Body), "and stays current");
    }

    /// A live room's Undo takes back only this peer's own command: bob's text stays and the room
    /// converges on the result; Redo replays alice's own edit.
    #[test]
    fn a_rooms_undo_takes_back_only_this_peers_command() {
        let doc = Document::from_text("Alice's paragraph\nBob's paragraph");
        let relay = MockRelay::new(doc.clone());
        let mut alice = WordApp::new(Session::new(doc.clone()), crate::Services::default());
        let mut bob = WordApp::new(Session::new(doc.clone()), crate::Services::default());
        attach(&mut alice, "alice", Role::Editor, Box::new(relay.connect("alice"))).expect("alice joins");
        attach(&mut bob, "bob", Role::Editor, Box::new(relay.connect("bob"))).expect("bob joins");
        bob.session.sel = Selection::caret(Pos::body(1, 0));

        alice.run("text.insert", serde_json::json!({"text": "A"})).expect("alice types in her paragraph");
        sync(&mut bob);
        bob.run("text.insert", serde_json::json!({"text": "B"})).expect("bob types in his own paragraph");
        sync(&mut alice);
        assert_eq!(alice.session.doc.plain_text(StoryRef::Body), "AAlice's paragraph\nBBob's paragraph", "both edits are in the room");

        alice.run("edit.undo", serde_json::json!({})).expect("alice takes her own edit back");
        assert_eq!(alice.session.doc.plain_text(StoryRef::Body), "Alice's paragraph\nBBob's paragraph", "bob's text stays");
        sync(&mut bob);
        assert_eq!(
            bob.session.doc.plain_text(StoryRef::Body),
            "Alice's paragraph\nBBob's paragraph",
            "the room converged and bob's edit is not undone"
        );

        alice.run("edit.redo", serde_json::json!({})).expect("alice replays her edit");
        assert_eq!(alice.session.doc.plain_text(StoryRef::Body), "AAlice's paragraph\nBBob's paragraph", "the redo lands");
        sync(&mut bob);
        assert_eq!(bob.session.doc.plain_text(StoryRef::Body), "AAlice's paragraph\nBBob's paragraph", "the room converged on the redo");
    }

    /// A window that rejoins still replays its own undone command: the per-user stack survives a
    /// reconnect, and a viewer sees the redo.
    #[test]
    fn a_reconnected_window_can_still_redo_its_own_edit() {
        let doc = Document::from_text("Hello");
        let relay = MockRelay::new(doc.clone());
        let mut alice = WordApp::new(Session::new(doc.clone()), crate::Services::default());
        let mut bob = WordApp::new(Session::new(doc.clone()), crate::Services::default());
        attach(&mut alice, "alice", Role::Editor, Box::new(relay.connect("alice"))).expect("alice joins");
        attach(&mut bob, "bob", Role::Viewer, Box::new(relay.connect("bob"))).expect("the viewer joins");

        alice.run("text.insert", serde_json::json!({"text": "A"})).expect("alice types");
        sync(&mut bob);
        alice.run("edit.undo", serde_json::json!({})).expect("alice takes it back");
        sync(&mut bob);
        assert_eq!(bob.session.doc.plain_text(StoryRef::Body), "Hello", "the viewer sees the undo");

        reconnect(&mut alice, Box::new(relay.connect("alice"))).expect("alice rejoins");
        alice.run("edit.redo", serde_json::json!({})).expect("redo survives the reconnect");
        assert_eq!(alice.session.doc.plain_text(StoryRef::Body), "AHello", "the redo lands after the rejoin");
        sync(&mut bob);
        assert_eq!(bob.session.doc.plain_text(StoryRef::Body), "AHello", "the room converged on the redo");
    }

    /// A run of keystrokes is one Undo step in a room, as it is in single-user mode: one Undo
    /// takes the whole typed run back, the peer's line stays, the room converges, and Redo puts
    /// the run back.
    #[test]
    fn a_typing_run_is_one_undo_step_and_leaves_a_peer_alone() {
        let doc = Document::from_text("Alice's paragraph\nBob's paragraph");
        let relay = MockRelay::new(doc.clone());
        let mut alice = WordApp::new(Session::new(doc.clone()), crate::Services::default());
        let mut bob = WordApp::new(Session::new(doc.clone()), crate::Services::default());
        attach(&mut alice, "alice", Role::Editor, Box::new(relay.connect("alice"))).expect("alice joins");
        attach(&mut bob, "bob", Role::Editor, Box::new(relay.connect("bob"))).expect("bob joins");
        bob.session.sel = Selection::caret(Pos::body(1, 0));

        for ch in ["A", "l", "i"] {
            alice.run("text.insert", serde_json::json!({"text": ch})).expect("alice types");
        }
        assert_eq!(alice.session.doc.plain_text(StoryRef::Body), "AliAlice's paragraph\nBob's paragraph", "the keystrokes are in the room");
        bob.run("text.insert", serde_json::json!({"text": "B"})).expect("bob types in his own paragraph");
        sync(&mut alice);

        alice.run("edit.undo", serde_json::json!({})).expect("one Undo takes the typed run back");
        assert_eq!(
            alice.session.doc.plain_text(StoryRef::Body),
            "Alice's paragraph\nBBob's paragraph",
            "the whole run is one step and bob's text stays"
        );
        assert!(alice.run("edit.undo", serde_json::json!({})).is_err(), "there is nothing before the run");
        sync(&mut bob);
        assert_eq!(bob.session.doc.plain_text(StoryRef::Body), "Alice's paragraph\nBBob's paragraph", "the room converged on the undo");

        alice.run("edit.redo", serde_json::json!({})).expect("the run is replayed as one step");
        sync(&mut bob);
        assert_eq!(bob.session.doc.plain_text(StoryRef::Body), "AliAlice's paragraph\nBBob's paragraph", "the room converged on the redo");
    }

    /// A keystroke after a synced peer edit starts its own Undo step: the run the person typed
    /// before the peer wrote stays a step of its own.
    #[test]
    fn a_synced_peer_edit_ends_the_typing_run() {
        let doc = Document::from_text("Alice's paragraph\nBob's paragraph");
        let relay = MockRelay::new(doc.clone());
        let mut alice = WordApp::new(Session::new(doc.clone()), crate::Services::default());
        let mut bob = WordApp::new(Session::new(doc.clone()), crate::Services::default());
        attach(&mut alice, "alice", Role::Editor, Box::new(relay.connect("alice"))).expect("alice joins");
        attach(&mut bob, "bob", Role::Editor, Box::new(relay.connect("bob"))).expect("bob joins");
        bob.session.sel = Selection::caret(Pos::body(1, 0));

        for ch in ["A", "l"] {
            alice.run("text.insert", serde_json::json!({"text": ch})).expect("alice types");
        }
        bob.run("text.insert", serde_json::json!({"text": "B"})).expect("bob writes between her keystrokes");
        assert!(sync(&mut alice) > 0, "her frame takes bob's edit");

        alice.run("text.insert", serde_json::json!({"text": "i"})).expect("alice types after the peer's edit");
        alice.run("edit.undo", serde_json::json!({})).expect("the keystroke after the peer's edit is its own step");
        assert_eq!(alice.session.doc.plain_text(StoryRef::Body), "AlAlice's paragraph\nBBob's paragraph", "only the new keystroke went back");
        alice.run("edit.undo", serde_json::json!({})).expect("the earlier run is its own step");
        assert_eq!(alice.session.doc.plain_text(StoryRef::Body), "Alice's paragraph\nBBob's paragraph", "then the run goes back, bob's line stays");
        sync(&mut bob);
        assert_eq!(bob.session.doc.plain_text(StoryRef::Body), "Alice's paragraph\nBBob's paragraph", "the room converged");
    }

    /// A peer edit that arrives in the same relay batch as a keystroke also ends the run: the
    /// submission is one sequence number further than the command's own edits.
    #[test]
    fn a_peer_edit_in_the_same_batch_ends_the_typing_run() {
        let doc = Document::from_text("Alice's paragraph\nBob's paragraph");
        let relay = MockRelay::new(doc.clone());
        let mut alice = WordApp::new(Session::new(doc.clone()), crate::Services::default());
        let mut bob = WordApp::new(Session::new(doc.clone()), crate::Services::default());
        attach(&mut alice, "alice", Role::Editor, Box::new(relay.connect("alice"))).expect("alice joins");
        attach(&mut bob, "bob", Role::Editor, Box::new(relay.connect("bob"))).expect("bob joins");
        bob.session.sel = Selection::caret(Pos::body(1, 0));

        for ch in ["A", "l"] {
            alice.run("text.insert", serde_json::json!({"text": ch})).expect("alice types");
        }
        bob.run("text.insert", serde_json::json!({"text": "B"})).expect("bob writes between her keystrokes");
        // No frame of alice's syncs bob's edit first: her next submit applies both deliveries.
        alice.run("text.insert", serde_json::json!({"text": "i"})).expect("alice types without syncing bob first");

        alice.run("edit.undo", serde_json::json!({})).expect("the keystroke is its own step");
        assert_eq!(alice.session.doc.plain_text(StoryRef::Body), "AlAlice's paragraph\nBBob's paragraph", "only the new keystroke went back");
        alice.run("edit.undo", serde_json::json!({})).expect("the run before bob's edit is its own step");
        assert_eq!(alice.session.doc.plain_text(StoryRef::Body), "Alice's paragraph\nBBob's paragraph", "then the run goes back, bob's line stays");
        sync(&mut bob);
        assert_eq!(bob.session.doc.plain_text(StoryRef::Body), "Alice's paragraph\nBBob's paragraph", "the room converged");
    }

    /// A pause ends the run: after it, the next keystroke is a new Undo step (Word's own pause).
    #[test]
    fn a_pause_ends_the_typing_run() {
        let doc = Document::from_text("Alice's paragraph");
        let relay = MockRelay::new(doc.clone());
        let mut alice = WordApp::new(Session::new(doc.clone()), crate::Services::default());
        attach(&mut alice, "alice", Role::Editor, Box::new(relay.connect("alice"))).expect("alice joins");

        for ch in ["A", "l"] {
            alice.run("text.insert", serde_json::json!({"text": ch})).expect("alice types");
        }
        // A pause: the open step is older than the run's window, as it would be after a while.
        let step = alice.collab.as_mut().and_then(|collab| collab.undo.last_mut()).expect("the run left a step");
        step.stamp_ms -= TYPING_PAUSE_MS * 2.0;

        alice.run("text.insert", serde_json::json!({"text": "i"})).expect("alice types after the pause");
        alice.run("edit.undo", serde_json::json!({})).expect("the keystroke after the pause is its own step");
        assert_eq!(alice.session.doc.plain_text(StoryRef::Body), "AlAlice's paragraph", "only the keystroke after the pause went back");
        alice.run("edit.undo", serde_json::json!({})).expect("the run before the pause is its own step");
        assert_eq!(alice.session.doc.plain_text(StoryRef::Body), "Alice's paragraph", "then the run goes back");
    }

    /// A caret move ends the run: the engine's typing gate closes, and the room's next keystroke is
    /// a new Undo step.
    #[test]
    fn a_caret_move_ends_the_typing_run() {
        let doc = Document::from_text("Alice's paragraph");
        let relay = MockRelay::new(doc.clone());
        let mut alice = WordApp::new(Session::new(doc.clone()), crate::Services::default());
        attach(&mut alice, "alice", Role::Editor, Box::new(relay.connect("alice"))).expect("alice joins");

        for ch in ["A", "l"] {
            alice.run("text.insert", serde_json::json!({"text": ch})).expect("alice types");
        }
        alice.run("caret.end", serde_json::json!({})).expect("alice moves the caret away");
        alice.run("text.insert", serde_json::json!({"text": "i"})).expect("alice types elsewhere");

        alice.run("edit.undo", serde_json::json!({})).expect("the keystroke after the move is its own step");
        assert_eq!(alice.session.doc.plain_text(StoryRef::Body), "AlAlice's paragraph", "only the new keystroke went back");
        alice.run("edit.undo", serde_json::json!({})).expect("the run before the move is its own step");
        assert_eq!(alice.session.doc.plain_text(StoryRef::Body), "Alice's paragraph", "then the run goes back");
    }

    /// A window's typing reaches the room's lock-free text line, not only its structured one: the
    /// text replica is seeded from the document and advances with every local character, so two
    /// windows read the same characters on the text line as on the page.
    #[test]
    fn a_windows_typing_crosses_the_text_line_and_both_replicas_converge() {
        let doc = Document::from_text("Hello\nworld");
        let relay = MockRelay::new(doc.clone());
        let mut alice = WordApp::new(Session::new(doc.clone()), crate::Services::default());
        let mut bob = WordApp::new(Session::new(doc.clone()), crate::Services::default());
        attach(&mut alice, "alice", Role::Editor, Box::new(relay.connect("alice"))).expect("alice joins");
        attach(&mut bob, "bob", Role::Editor, Box::new(relay.connect("bob"))).expect("bob joins");

        let block = alice.collab.as_ref().and_then(|collab| collab.session().ids.id_at(0)).expect("the first paragraph");
        assert_eq!(alice.collab.as_ref().and_then(|collab| collab.text_of(block)).as_deref(), Some("Hello"), "the base text is seeded");
        assert_eq!(bob.collab.as_ref().and_then(|collab| collab.text_of(block)).as_deref(), Some("Hello"), "both windows seed the same text");

        alice.run("text.insert", serde_json::json!({"text": "Hi "})).expect("alice types at the start");
        assert_eq!(alice.session.doc.plain_text(StoryRef::Body), "Hi Hello\nworld", "the document shows the typed text");
        assert_eq!(alice.collab.as_ref().map(|collab| collab.session().version()), Some(0), "a typed character is authored on the text line only");
        assert_eq!(
            alice.collab.as_ref().and_then(|collab| collab.text_of(block)).as_deref(),
            Some("Hi Hello"),
            "the text line carried the characters"
        );

        assert!(sync(&mut bob) > 0, "bob's frame takes the delivery");
        assert_eq!(bob.session.doc.plain_text(StoryRef::Body), "Hi Hello\nworld");
        assert_eq!(
            bob.collab.as_ref().and_then(|collab| collab.text_of(block)).as_deref(),
            Some("Hi Hello"),
            "bob's text replica read the same characters"
        );

        let len = bob.session.doc.para(StoryRef::Body, &Path(vec![0])).map_or(0, |para| para.len());
        bob.session.sel = Selection::caret(Pos::body(0, len));
        bob.run("text.insert", serde_json::json!({"text": "!"})).expect("bob types at the end");
        assert_eq!(bob.session.doc.plain_text(StoryRef::Body), "Hi Hello!\nworld");

        assert!(sync(&mut alice) > 0, "alice takes bob's delivery");
        assert_eq!(alice.session.doc.plain_text(StoryRef::Body), "Hi Hello!\nworld");
        assert_eq!(
            alice.collab.as_ref().and_then(|collab| collab.text_of(block)),
            bob.collab.as_ref().and_then(|collab| collab.text_of(block)),
            "the two text replicas read the same text"
        );
        assert_eq!(alice.collab.as_ref().and_then(|collab| collab.text_of(block)).as_deref(), Some("Hi Hello!"));
    }
}
