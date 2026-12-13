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

use craft::behavior::kurbo::Point;
use craft::pages::ui::PlacedPage;
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Stroke};
use wordcraft_collab_adapter::seam::{CommitRefusal, Committed, Cursor, Lease, Peer, Presence, Refusal, Role, Session as Transport};
use wordcraft_collab_adapter::session::DocSession;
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

/// The live session the window draws: a joined replica and the panel/presence around it.
pub struct Collab {
    document: u64,
    session: DocSession,
    status: Status,
    last_error: Option<String>,
    last_commit: Option<Committed>,
    /// When this replica last published its presence, in the app's monotonic milliseconds.
    last_presence_ms: f64,
}

impl Collab {
    /// Join `document` (whose app id is `document_id`) at `role` on `transport`.
    ///
    /// The replica is seeded from the document the window holds, so the ids the app resolves for
    /// a peer's presence are the ids the session's edits use.
    pub fn attach(doc: Document, document_id: u64, peer: &str, role: Role, transport: Box<dyn Transport>) -> Result<Collab, Refusal> {
        let session = DocSession::attach(peer, role, doc, transport)?;
        Ok(Collab { document: document_id, session, status: Status::Synchronized, last_error: None, last_commit: None, last_presence_ms: 0.0 })
    }

    /// The app's document id this session was attached to.
    pub fn document(&self) -> u64 {
        self.document
    }

    /// The replica below the panel.
    pub fn session(&self) -> &DocSession {
        &self.session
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
    match collab.session.sync() {
        Ok(0) => 0,
        Ok(changed) => {
            collab.status = Status::Synchronized;
            app.session.doc = collab.session.doc.clone();
            app.session.touch();
            changed
        }
        Err(refusal) => {
            collab.status = Status::Failed(refusal.to_string());
            0
        }
    }
}

/// Rejoin the room through a new transport, replaying only what this replica missed, and show the
/// result. Returns the refusal in words when the rejoin fails.
pub fn reconnect(app: &mut WordApp, transport: Box<dyn Transport>) -> Result<(), String> {
    let Some(collab) = app.collab.as_mut() else { return Err("no live session".into()) };
    collab.session.reconnect(transport).map_err(|refusal| refusal.to_string())?;
    collab.status = Status::Synchronized;
    app.session.doc = collab.session.doc.clone();
    app.session.touch();
    Ok(())
}

/// Carry the effect of a local command into the room.
///
/// The window already ran the command on its document; this compares the document it started from
/// with the one it has now and submits the difference to the replica. On success the window shows
/// the replica's document, which is the same text with the session's identities. When the
/// difference cannot be carried (a comment, a revision, a list) the window is put back to the
/// replica's document and the command is refused, so two replicas never quietly diverge.
pub fn bridge_command(app: &mut WordApp, before: &Document, _id: &str) -> Result<(), String> {
    let Some(collab) = app.collab.as_mut() else { return Ok(()) };
    if collab.document != app.session.document_id() {
        return Ok(());
    }
    if !collab.session.role().may_edit() {
        app.session.doc = collab.session.doc.clone();
        return Err(tl!("This session is read-only").to_owned());
    }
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
    for edit in edits {
        if let Err(refusal) = collab.session.submit(edit) {
            app.session.doc = collab.session.doc.clone();
            return Err(crate::i18n::fmt(tl!("The live session refused this edit ({reason})"), &[("reason", &refusal.to_string())]));
        }
    }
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

/// Refuse a command this window cannot carry into a room yet: undo and redo restore a whole earlier
/// document, which would also revert a peer's edits. They stay local to a single-user window; in a
/// live room they are refused instead of silently diverging from the replica.
pub fn undo_refusal(app: &WordApp, id: &str) -> Option<String> {
    let collab = app.collab.as_ref()?;
    if collab.document != app.session.document_id() {
        return None;
    }
    matches!(id, "edit.undo" | "edit.undoTo" | "edit.redo" | "edit.repeat")
        .then(|| tl!("Undo and Redo are not carried into a live session yet: they would revert a peer's edits").to_owned())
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
    use wordcraft_engine::Session;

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
}
