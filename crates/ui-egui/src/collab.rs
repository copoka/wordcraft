//! Collaboration UI and app wiring (Review › Collaborate).
//!
//! The heavy lifting is in `wordcraft-collab-app`; this module only connects a
//! session to it, turns user commands into operations, polls answers, draws the
//! participants panel and remote carets, and keeps the single-user path intact
//! when the feature is off.

use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Stroke};

use wordcraft_doc::{Document, Pos};
use wordcraft_engine::CommandSpec;
use wordcraft_layout::DocLayout;

use crate::WordApp;

/// Commands that are local to this window or the cabinet, never sent to a
/// room, even when the engine marks them as mutating.
const LOCAL_PREFIXES: &[&str] =
    &["file.", "ui.", "view.", "tools.", "collab.", "edit.undo", "edit.redo", "edit.repeat", "review.readAloud", "help.", "app."];

fn is_editing(app: &WordApp, id: &str) -> bool {
    if LOCAL_PREFIXES.iter().any(|prefix| id.starts_with(prefix)) {
        return false;
    }
    app.session.registry.get(id).is_some_and(|spec: &CommandSpec| spec.mutates)
}

/// Close a connection that belongs to a document the window no longer shows
/// (§5.26 finding 9). A socket joined a room with one document as its seed and
/// sends that document's operations; keeping it across a document switch would
/// carry the new document's edits into the old one's room. The web shell opens
/// a new connection when the host sends a `session` for the document it opens,
/// and the desktop reopens one with `collab.enable`.
///
/// What the closed connection never got confirmed goes with it, and the local
/// document keeps what was typed. Called before this frame polls or sends
/// anything, so no edit of the new document can reach the old room.
fn close_if_another_document(app: &mut WordApp) {
    let Some(collab) = app.collab.as_ref() else { return };
    if collab.carries(app.session.document_id()) {
        return;
    }
    app.collab = None;
    #[cfg(target_arch = "wasm32")]
    {
        app.host_session = None;
    }
    app.status("Left the collaboration session: the open document changed");
}

/// The document before a user command, when a room is live and the command is
/// one we replicate. `None` keeps the call cheap in single-user mode.
pub(crate) fn before_command(app: &WordApp, id: &str) -> Option<Document> {
    if app.collab.is_none() || !is_editing(app, id) {
        return None;
    }
    Some(app.session.doc.clone())
}

/// Send the difference a local command made.
pub(crate) fn after_command(app: &mut WordApp, before: &Document, id: &str, params: &serde_json::Value) {
    close_if_another_document(app);
    let result = {
        let Some(collab) = app.collab.as_mut() else { return };
        collab.after_command(before, &app.session, id, params)
    };
    if let Err(message) = result {
        app.status(message);
    }
}

/// The line the panel shows after a restored room took this session's
/// unconfirmed edits (ADR WC-0008): the head it answered with, how many edits
/// left the queue and their operation ids, so the author can see which work the
/// restore cost instead of finding the document silently different.
fn restore_line(head: u64, dropped: &[String]) -> String {
    let count = crate::i18n::tn(dropped.len() as u64, "{n} unconfirmed edit was dropped", "{n} unconfirmed edits were dropped");
    crate::i18n::fmt(
        tl!("The room was restored to version {version}; {count}: {ids}"),
        &[("version", &head.to_string()), ("count", &count), ("ids", &dropped.join(", "))],
    )
}

/// Why editing pauses right now, in words the writer can act on.
pub(crate) fn pause_message(status: &crate::collab_session::Status) -> &'static str {
    match status {
        // The edit is in this window and not in the room (finding 8): saying
        // "reconnecting" would hide a state a resync has to repair.
        crate::collab_session::Status::Diverged => "An edit did not reach the room; editing pauses until the session is synchronized",
        _ => "Collaboration is reconnecting; editing resumes when it is synchronized",
    }
}

/// Why the Commit button is disabled right now.
fn commit_blocked_message(status: &crate::collab_session::Status) -> &'static str {
    match status {
        crate::collab_session::Status::Diverged => {
            "An edit did not reach the room: the file would be built without it. Committing resumes after the resync"
        }
        _ => "Committing resumes when the session is synchronized",
    }
}

/// Refuse a document edit on a read-only session before the engine runs it.
pub(crate) fn viewer_refusal(app: &WordApp, id: &str) -> Option<String> {
    let collab = app.collab.as_ref()?;
    // A connection that belongs to another document says nothing about this
    // one's edits (§5.26 finding 9); `tick` closes it.
    if !collab.carries(app.session.document_id()) {
        return None;
    }
    if !is_editing(app, id) {
        return None;
    }
    if *collab.status() != crate::collab_session::Status::InSync {
        return Some(pause_message(collab.status()).into());
    }
    if collab.role().can_write() {
        return None;
    }
    Some("This session is read-only".into())
}

/// Connect using the address the `collab.enable` command stored. The token is
/// read from the environment, never from preferences or the document.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn connect(app: &mut WordApp) {
    let server = app.session.prefs.collab.server.clone();
    let Ok(token) = std::env::var("WORDCRAFT_COLLAB_TOKEN") else {
        app.status("Collaboration needs WORDCRAFT_COLLAB_TOKEN");
        return;
    };
    let client_id = crate::collab_session::session_client_id("ui", app.session.document_id());
    match crate::collab_session::Collab::connect(&server, &token, &app.session.author, &client_id, &app.session.doc, app.session.document_id()) {
        Ok(collab) => app.collab = Some(collab),
        Err(message) => app.status(message),
    }
}

/// On the web the host page (the cabinet) opens the session: there is no
/// server address or token to read locally, and no network call without
/// `wordcraft:session`.
#[cfg(target_arch = "wasm32")]
pub(crate) fn connect(app: &mut WordApp) {
    app.status("Collaboration is opened by the page that hosts WordCraft");
}

pub(crate) fn disconnect(app: &mut WordApp) {
    app.collab = None;
}

/// Drop a collab command prefix from the wire (the session settings are local).
pub(crate) fn is_settings(id: &str) -> bool {
    id.starts_with("collab.")
}

/// Whether a settings command has to open a collaboration session. Only
/// `collab.enable` does, and only when no session is live or it was pointed at
/// another server: every other `collab.*` command — `collab.status` is a pure
/// query — must keep the session, its client id and the operations the room has
/// not answered yet. Reconnecting there dropped that queue and left the local
/// document without edits the room never received.
pub(crate) fn reconnect_wanted(id: &str, has_session: bool, server_before: &str, server_after: &str) -> bool {
    id == "collab.enable" && (!has_session || server_before != server_after)
}

/// Poll the transport, apply answers and publish this window's caret. Called
/// once per frame before layout, so a remote edit is laid out in this frame.
pub(crate) fn tick(app: &mut WordApp, ctx: &egui::Context) {
    close_if_another_document(app);
    let copy = {
        let Some(collab) = app.collab.as_mut() else { return };
        let changed = collab.poll(&mut app.session);
        if changed {
            app.session.relayout();
        }
        #[cfg(not(target_arch = "wasm32"))]
        collab.publish_presence(&app.session, std::time::Instant::now());
        #[cfg(target_arch = "wasm32")]
        collab.publish_presence_now(&app.session);
        if changed {
            ctx.request_repaint();
        } else {
            // Answers arrive on the transport thread; keep the window listening
            // without redrawing at full speed.
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        collab.take_copy()
    };
    // The room built the file but the cabinet refused the commit (409): the
    // owner saves it as a copy, never writing the cabinet (TASK.md §6).
    if let Some(copy) = copy {
        app.save_room_copy(copy);
    }
}

/// One row of the participants panel: who is here and in what role.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PanelParticipant {
    pub name: String,
    pub role: String,
    pub color: Option<String>,
}

/// What the participants panel shows, gathered from the session.
///
/// Plain data, not a session: the socket is not a fixture, so the panel is drawn from this and
/// kittest can drive it (roles, names, focus, the keyboard path to Commit) without a live room.
#[derive(Clone, Debug, Default)]
pub(crate) struct PanelView {
    pub status: &'static str,
    pub role: &'static str,
    pub can_commit: bool,
    /// The role may edit (owner or editor); a viewer's read-only status is not the lease's fault.
    pub can_write: bool,
    /// Why Commit is disabled while the role could commit (the session is paused).
    pub commit_blocked: Option<&'static str>,
    pub participants: Vec<PanelParticipant>,
    /// A restored room's head and the operations it dropped (ADR WC-0008).
    pub restored: Option<(u64, Vec<String>)>,
    pub error: Option<String>,
    pub conflict: bool,
    pub can_save_copy: bool,
    pub last_commit: Option<crate::collab_session::Commit>,
    /// Whose cabinet session holds the document's write lease (ADR WC-0008).
    pub lease: Option<crate::collab_session::Lease>,
}

/// What a click or a key in the panel asks the app to do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct PanelAction {
    pub commit: bool,
    pub save_copy: bool,
}

/// Gather the panel's data from the session.
fn panel_view(collab: &crate::collab_session::Collab) -> PanelView {
    let status = match collab.status() {
        crate::collab_session::Status::Connecting => "connecting…",
        crate::collab_session::Status::InSync => "synchronized",
        crate::collab_session::Status::Resyncing => "synchronizing…",
        crate::collab_session::Status::Diverged => "out of sync — an edit did not reach the room",
        crate::collab_session::Status::Offline => "offline, reconnecting",
        crate::collab_session::Status::Failed(_) => "error",
    };
    let role = collab.role();
    let can_commit = collab.can_commit();
    // A refused commit (409) keeps its reason in `conflict`; the error line shows it and the owner
    // gets the copy action (TASK.md §6).
    let conflict = collab.conflict().map(str::to_string);
    PanelView {
        status,
        role: role.as_str(),
        can_commit,
        can_write: role.can_write(),
        commit_blocked: (!can_commit && role.can_commit()).then(|| commit_blocked_message(collab.status())),
        participants: collab
            .participants()
            .iter()
            .map(|participant| PanelParticipant {
                name: participant.client_id.clone(),
                role: participant.role.clone(),
                color: participant.color.clone(),
            })
            .collect(),
        // A restored room cleared this session's queue: the notice outlives the snapshot that
        // moves the status back (ADR WC-0008).
        restored: collab.restore().map(|restore| {
            let dropped: Vec<String> = restore.dropped().iter().map(ToString::to_string).collect();
            (restore.head(), dropped)
        }),
        error: conflict.clone().or_else(|| collab.last_error().map(str::to_string)),
        conflict: conflict.is_some(),
        can_save_copy: collab.role().can_commit(),
        last_commit: collab.last_commit().cloned(),
        lease: collab.lease(),
    }
}

/// The participants panel's window: status, role, who is here and whose session holds the lease.
fn panel_window(ctx: &egui::Context, view: &PanelView) -> PanelAction {
    let mut action = PanelAction::default();
    egui::Window::new("Collaboration").anchor(Align2::RIGHT_BOTTOM, egui::vec2(-12.0, -12.0)).resizable(false).collapsible(true).show(ctx, |ui| {
        action = panel_ui(ui, view);
    });
    action
}

/// Draw the panel's contents; separated from the window so a test can render it with kittest and
/// read the action a click or an Enter on the focused button produced.
fn panel_ui(ui: &mut egui::Ui, view: &PanelView) -> PanelAction {
    let mut action = PanelAction::default();
    ui.horizontal(|ui| {
        ui.label(view.status);
        ui.separator();
        ui.label(view.role);
        if view.can_commit && ui.button("Commit").clicked() {
            action.commit = true;
        }
        // The owner keeps a Commit button while the session is paused, so the reason a commit is
        // refused is visible where the action is (finding 8) instead of the button silently
        // disappearing.
        if let Some(reason) = view.commit_blocked {
            ui.add_enabled(false, egui::Button::new("Commit")).on_hover_text(reason);
        }
    });
    if let Some((head, dropped)) = &view.restored {
        ui.separator();
        ui.colored_label(ui.visuals().warn_fg_color, restore_line(*head, dropped));
    }
    ui.separator();
    for (index, participant) in view.participants.iter().enumerate() {
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, egui::CornerRadius::same(2), participant_color(participant.color.as_deref(), index));
            ui.label(format!("{} · {}", participant.name, participant.role));
        });
    }
    if let Some(error) = &view.error {
        ui.separator();
        ui.colored_label(ui.visuals().error_fg_color, error);
    }
    if view.conflict && view.can_save_copy && ui.button(tl!("Save a copy…")).clicked() {
        action.save_copy = true;
    }
    if let Some(commit) = &view.last_commit {
        ui.separator();
        ui.label(format!("committed v{} · {}", commit.version, &commit.sha256[..commit.sha256.len().min(12)]));
        if let Some(cabinet) = &commit.cabinet {
            ui.label(format!("cabinet version {} · etag {}", cabinet.version, cabinet.etag));
        }
        for warning in &commit.warnings {
            ui.colored_label(ui.visuals().warn_fg_color, warning);
        }
    }
    if let Some(lease) = &view.lease {
        ui.separator();
        if lease.held {
            ui.label(format!("session {}", lease.session));
        } else if view.can_write {
            // The adapter's `Session::lease()` names the holder; the panel says why writing is
            // paused instead of leaving a refused edit unexplained (ADR WC-0008).
            ui.colored_label(
                ui.visuals().warn_fg_color,
                format!("Another cabinet session holds this document; writing resumes when it has been silent (session {})", lease.session),
            );
        } else {
            // A viewer never had the write lease to lose.
            ui.label(format!("session {} · read-only", lease.session));
        }
    }
    action
}

/// The participants panel: status, role and who is here.
pub(crate) fn panel(app: &mut WordApp, ctx: &egui::Context) {
    let Some(collab) = app.collab.as_ref() else { return };
    let view = panel_view(collab);
    let action = panel_window(ctx, &view);
    if action.commit {
        request_commit(app);
    }
    if action.save_copy
        && let Some(collab) = app.collab.as_mut()
    {
        collab.request_copy();
        app.status(tl!("Preparing a copy of the room's file…"));
    }
}

impl WordApp {
    /// The name "Save a copy" suggests: the document's save name with `(copy)`
    /// before its extension.
    pub(crate) fn room_copy_name(&self) -> String {
        let name = self.default_save_name();
        match name.rsplit_once('.') {
            Some((stem, ext)) if !stem.is_empty() => format!("{stem} (copy).{ext}"),
            _ => format!("{name} (copy)"),
        }
    }

    /// Save the file the room built for a commit the cabinet refused with
    /// `409` (TASK.md §6). The cabinet is not written and the document is not
    /// marked saved: this is only a copy of the owner's work.
    pub(crate) fn save_room_copy(&mut self, copy: crate::collab_session::CommitCopy) {
        let name = self.room_copy_name();
        #[cfg(not(target_arch = "wasm32"))]
        {
            let request = crate::file_dialogs::FileDialogRequest::Save { name: name.clone(), dir: None };
            let _ = self.ask_file(request, crate::file_dialogs::AfterPick::SaveCopy { name, bytes: copy.bytes });
        }
        #[cfg(target_arch = "wasm32")]
        {
            match self.services.download.as_ref() {
                Some(download) => match download(&name, &copy.bytes) {
                    Ok(()) => self.status(crate::i18n::fmt(tl!("Saved a copy as {name}"), &[("name", &name)])),
                    Err(error) => {
                        self.status(crate::i18n::fmt(tl!("Couldn't save a copy as {name}: {error}"), &[("name", &name), ("error", &error)]))
                    }
                },
                None => self.status(tl!("This page can't download a copy of the file")),
            }
        }
    }
}

/// Why a commit from this session is refused, in words that name the real
/// restriction: an `editor` writes but cannot commit, so "read-only" would
/// contradict the editing the same panel allows (CodeRabbit 4533747533).
fn commit_refusal_message(can_commit: bool, can_write: bool, status: &crate::collab_session::Status) -> &'static str {
    if can_commit {
        commit_blocked_message(status)
    } else if can_write {
        "Only the owner can commit this document"
    } else {
        "This session is read-only"
    }
}

/// Commit: the room builds the file, and the server publishes it to the cabinet
/// when it is configured with the commit callback (M87); the answer — the
/// cabinet's version and etag — shows in the panel. The app never asks the host
/// page to store a commit: `wordcraft:commit` is retired (ADR WC-0011). A host
/// session always carries a room to commit through, and the cabinet's production
/// commit is that server callback.
pub(crate) fn request_commit(app: &mut WordApp) {
    // A commit on a session outside `InSync` would build the room's version,
    // which may not hold the newest local edit (finding 8). Say so instead of
    // doing nothing.
    let blocked = app
        .collab
        .as_ref()
        .filter(|collab| !collab.can_commit())
        .map(|collab| commit_refusal_message(collab.role().can_commit(), collab.role().can_write(), collab.status()));
    if let Some(message) = blocked {
        app.status(message.to_string());
        return;
    }
    // No live session means no Commit button and no room to build the file:
    // nothing here reaches the host page (ADR WC-0011).
    if let Some(collab) = app.collab.as_mut() {
        collab.commit();
    }
}

/// A remote caret resolved on this replica: whose it is, its colour, and the document positions
/// this replica can draw it at. Resolving the session's node ids to positions is the connection's
/// job; the drawing below works from these marks, so it can be tested without a room.
#[derive(Clone, Debug)]
pub(crate) struct CaretMark {
    pub client: String,
    pub color: Color32,
    pub selection: Option<(Pos, Pos)>,
    pub cursor: Option<Pos>,
}

/// A painted remote caret: its bar on the page, where its name sits and its selection's boxes.
#[derive(Clone, Debug)]
pub(crate) struct CaretShape {
    pub client: String,
    pub color: Color32,
    pub bar: Option<(Pos2, Pos2)>,
    pub name_at: Option<Pos2>,
    pub selection: Vec<egui::Rect>,
}

/// Resolve every other peer's presence to positions of the document this replica holds. The
/// session's own caret is left out: it is the local one.
fn caret_marks(collab: &crate::collab_session::Collab) -> Vec<CaretMark> {
    let own = collab.client_id();
    let mut marks = Vec::new();
    for (index, participant) in collab.participants().iter().enumerate() {
        if participant.client_id == own {
            continue;
        }
        let selection =
            participant.selection.as_ref().and_then(|(anchor, focus)| Some((collab.cursor_position(anchor)?, collab.cursor_position(focus)?)));
        let cursor = participant.cursor.as_ref().and_then(|cursor| collab.cursor_position(cursor));
        marks.push(CaretMark {
            client: participant.client_id.clone(),
            color: participant_color(participant.color.as_deref(), index),
            selection,
            cursor,
        });
    }
    marks
}

/// Place the marks on the pages: a caret's bar, its name's position and its selection's boxes.
/// `rects` are the pages' screen rectangles, the same ones the page content is painted with.
/// Pure geometry (no painter), so a test can check where a peer's caret lands and that the own
/// one is not drawn.
fn caret_shapes(layout: &DocLayout, rects: &[Rect], scale: f32, doc: &Document, marks: &[CaretMark]) -> Vec<CaretShape> {
    let mut shapes = Vec::new();
    for mark in marks {
        let mut selection = Vec::new();
        if let Some((anchor, focus)) = &mark.selection {
            let (a, b) = if anchor <= focus { (anchor, focus) } else { (focus, anchor) };
            for (page, rect) in layout.selection_rects(doc, a, b, 0) {
                if let Some(screen) = rects.get(page)
                    && let Some(page_layout) = layout.pages.get(page)
                {
                    let scale = crate::canvas::page_screen_scale(*screen, page_layout, scale);
                    selection.push(egui::Rect::from_min_size(
                        Pos2::new(screen.min.x + rect.x * scale, screen.min.y + rect.y * scale),
                        egui::vec2(rect.w * scale, rect.h * scale),
                    ));
                }
            }
        }
        let Some(pos) = &mark.cursor else {
            if !selection.is_empty() {
                // A selection without a cursor still shows where the peer is.
                shapes.push(CaretShape { client: mark.client.clone(), color: mark.color, bar: None, name_at: None, selection });
            }
            continue;
        };
        let Some((top, bottom)) = caret_at(layout, rects, scale, pos) else { continue };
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

/// Remote carets, drawn over the pages next to the local caret. `rects` and `scale` are the
/// screen geometry the page content was just painted with: a page rect from the canvas's content
/// space would put the caret above the page (the canvas origin is not in it).
pub(crate) fn draw_carets(app: &WordApp, painter: &Painter, layout: &DocLayout, rects: &[Rect], scale: f32) {
    let Some(collab) = app.collab.as_ref() else { return };
    for shape in caret_shapes(layout, rects, scale, &app.session.doc, &caret_marks(collab)) {
        for rect in &shape.selection {
            painter.rect_filled(*rect, 0.0, shape.color.gamma_multiply(0.22));
        }
        if let (Some((top, bottom)), Some(name_at)) = (shape.bar, shape.name_at) {
            painter.line_segment([top, bottom], Stroke::new(1.5, shape.color));
            painter.text(name_at, Align2::LEFT_BOTTOM, &shape.client, FontId::proportional(10.0), shape.color);
        }
    }
}

fn caret_at(layout: &DocLayout, rects: &[Rect], scale: f32, pos: &Pos) -> Option<(Pos2, Pos2)> {
    let caret = layout.caret_on(pos, 0)?;
    let rect = rects.get(caret.page)?;
    let page = layout.pages.get(caret.page)?;
    let scale = crate::canvas::page_screen_scale(*rect, page, scale);
    let x = rect.min.x + caret.x * scale;
    let y0 = rect.min.y + caret.top * scale;
    Some((Pos2::new(x, y0), Pos2::new(x, y0 + caret.height * scale)))
}

fn participant_color(color: Option<&str>, index: usize) -> Color32 {
    if let Some(hex) = color
        && let Ok(value) = u32::from_str_radix(hex.trim_start_matches('#'), 6)
    {
        return Color32::from_rgb((value >> 16) as u8, (value >> 8) as u8, value as u8);
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    use egui_kittest::kittest::{NodeT, Queryable};

    /// A harness over the panel's window, with the action its last frame produced.
    fn panel_harness(view: PanelView) -> (egui_kittest::Harness<'static, PanelView>, Rc<RefCell<PanelAction>>) {
        let action = Rc::new(RefCell::new(PanelAction::default()));
        let seen = action.clone();
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(420.0, 320.0)).build_ui_state(
            move |ui, view: &mut PanelView| {
                // The panel answers per frame; a key or a click lasts one frame, so keep what it
                // asked for instead of overwriting it with the next, quiet one.
                let next = panel_window(ui.ctx(), view);
                let mut seen_action = seen.borrow_mut();
                seen_action.commit |= next.commit;
                seen_action.save_copy |= next.save_copy;
            },
            view,
        );
        h.run_steps(3);
        (h, action)
    }

    fn owner_view() -> PanelView {
        PanelView {
            status: "synchronized",
            role: "owner",
            can_commit: true,
            can_write: true,
            participants: vec![
                PanelParticipant { name: "alice".into(), role: "owner".into(), color: None },
                PanelParticipant { name: "bob".into(), role: "editor".into(), color: Some("#1f77b4".into()) },
            ],
            lease: Some(crate::collab_session::Lease { session: "session-7".into(), held: true }),
            ..PanelView::default()
        }
    }

    /// The panel names every peer with its role, shows whose cabinet session holds the document,
    /// and the owner can reach Commit with the keyboard: focus the button, press Enter.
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

    /// An editor may write but not commit: the button is there, disabled, names the restriction,
    /// and the keyboard path does nothing.
    #[test]
    fn an_editors_commit_is_disabled_and_names_the_restriction() {
        let view = PanelView { role: "editor", can_commit: false, commit_blocked: Some("Only the owner can commit this document"), ..owner_view() };
        let (mut h, action) = panel_harness(view);
        let commit = h.get_by_label("Commit");
        assert!(commit.accesskit_node().is_disabled(), "an editor's Commit is disabled");
        commit.focus();
        h.run_steps(1);
        h.key_press(egui::Key::Enter);
        h.run_steps(2);
        assert!(!action.borrow().commit, "a disabled Commit is not activated by the keyboard");
    }

    /// When another cabinet session holds the document, the panel says so — the app-side version
    /// of the adapter's `Session::lease()` — instead of leaving a refused write unexplained.
    #[test]
    fn a_lease_held_by_another_session_is_named() {
        let view = PanelView { lease: Some(crate::collab_session::Lease { session: "session-9".into(), held: false }), ..owner_view() };
        let (h, _) = panel_harness(view);
        let line = "Another cabinet session holds this document; writing resumes when it has been silent (session session-9)";
        assert!(h.query_by_label(line).is_some(), "the holder is named: {line}");

        // A viewer could not write with or without the lease: the panel does not blame another
        // session for a restriction that is the role's.
        let viewer = PanelView { role: "viewer", can_write: false, ..owner_view() };
        let view = PanelView { lease: Some(crate::collab_session::Lease { session: "session-9".into(), held: false }), ..viewer };
        let (h, _) = panel_harness(view);
        assert!(h.query_by_label("session session-9 · read-only").is_some(), "a viewer's role, not the lease, is the reason");
    }

    /// A stale commit's copy action belongs to the owner: it is drawn only for it.
    #[test]
    fn the_copy_action_is_the_owners() {
        let view = PanelView { conflict: true, can_save_copy: true, error: Some("cabinet: stale etag".into()), ..owner_view() };
        let (mut h, action) = panel_harness(view);
        assert!(h.query_by_label("cabinet: stale etag").is_some(), "the refusal's reason shows");
        h.get_by_label("Save a copy…").focus();
        h.run_steps(1);
        h.key_press(egui::Key::Enter);
        h.run_steps(2);
        assert!(action.borrow().save_copy, "the owner can save the room's file as a copy");

        let viewer = PanelView { conflict: true, can_save_copy: false, ..owner_view() };
        let (h, _) = panel_harness(viewer);
        assert!(h.query_by_label("Save a copy…").is_none(), "a viewer gets no copy action");
    }

    /// A remote caret lands where its position is on the page, carries the peer's colour and
    /// name, and a selection marks the range; the local caret is not in the list.
    #[test]
    fn remote_carets_are_placed_and_named() {
        let mut app = WordApp::new(wordcraft_engine::Session::new(Document::from_text("Hello world")), crate::Services::default());
        let layout = app.session.layout();
        let rects = vec![egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(612.0, 792.0))];
        let alice = Color32::from_rgb(0x1f, 0x77, 0xb4);
        let bob = Color32::from_rgb(0xd6, 0x27, 0x28);
        let marks = vec![
            CaretMark { client: "alice".into(), color: alice, selection: None, cursor: Some(Pos::body(0, 3)) },
            CaretMark { client: "bob".into(), color: bob, selection: Some((Pos::body(0, 0), Pos::body(0, 5))), cursor: Some(Pos::body(0, 5)) },
        ];
        let shapes = caret_shapes(&layout, &rects, 1.0, &app.session.doc, &marks);
        assert_eq!(shapes.len(), 2, "both peers are drawn");
        assert_eq!(shapes[0].client, "alice");
        assert_eq!(shapes[0].color, alice);
        let (top, bottom) = shapes[0].bar.expect("a caret bar");
        assert!(bottom.y > top.y, "the bar has the line's height");
        assert_eq!(shapes[0].name_at.expect("a name position").x, top.x + 2.0, "the name sits beside its caret");
        assert!(shapes[1].selection.iter().any(|rect| rect.width() > 0.0), "bob's selection is marked");

        // The pages' screen rectangles carry the canvas origin (§5.72): a page painted lower
        // puts the peer's caret lower too, instead of above the page.
        let lowered = vec![rects[0].translate(egui::vec2(0.0, 100.0))];
        let moved = caret_shapes(&layout, &lowered, 1.0, &app.session.doc, &marks);
        assert_eq!(moved[0].bar.expect("a caret bar").0.y, top.y + 100.0, "the caret follows the page on screen");

        let empty = caret_shapes(&layout, &rects, 1.0, &app.session.doc, &[]);
        assert!(empty.is_empty(), "no peers, no carets");
    }

    /// Commit is the room's job. Without a live session there is no room to
    /// build the file and the panel asks the host page for nothing:
    /// `wordcraft:commit` is retired (ADR WC-0011), so no "Committing…" line
    /// appears and the status is left as it was.
    #[test]
    fn a_commit_without_a_live_session_asks_the_host_for_nothing() {
        let mut app = WordApp::new(wordcraft_engine::Session::new(Document::from_text("Hello")), crate::Services::default());
        assert!(app.collab.is_none(), "single-user mode has no session");
        request_commit(&mut app);
        assert!(app.status_msg.is_none(), "the host was asked nothing: {:?}", app.status_msg);
    }

    /// A restore's line carries what the author needs to judge the loss: the
    /// room's head, the count and the ids of the dropped operations, with the
    /// count worded once or many (ADR WC-0008).
    #[test]
    fn a_restore_line_names_the_head_the_count_and_the_operations() {
        let line = restore_line(3, &["c1:1".to_string(), "c1:2".to_string()]);
        assert!(line.contains("version 3"), "{line}");
        assert!(line.contains("2 unconfirmed edits were dropped"), "{line}");
        assert!(line.contains("c1:1, c1:2"), "{line}");

        let one = restore_line(7, &["c2:4".to_string()]);
        assert!(one.contains("1 unconfirmed edit was dropped"), "{one}");
    }

    /// A settings command reconnects only when it can change the session:
    /// `collab.status` used to replace the session (new client id, dropped
    /// unconfirmed queue) on every poll, and a query must not do that.
    #[test]
    fn only_enabling_or_moving_the_server_reopens_the_session() {
        assert!(reconnect_wanted("collab.enable", false, "ws://a", "ws://a"), "no session yet: open one");
        assert!(reconnect_wanted("collab.enable", true, "ws://a", "ws://b"), "another server: replace the session");
        assert!(!reconnect_wanted("collab.enable", true, "ws://a", "ws://a"), "the session already talks to that server");
        assert!(!reconnect_wanted("collab.status", false, "ws://a", "ws://a"), "a query keeps the session it asks about");
        assert!(!reconnect_wanted("collab.status", true, "ws://a", "ws://b"), "a query does not connect either");
    }

    /// An `editor` writes but cannot commit: the refusal must name the real
    /// restriction instead of calling the session read-only (CodeRabbit
    /// 4533747533).
    #[test]
    fn a_commit_refusal_names_the_role_that_is_missing() {
        let synced = crate::collab_session::Status::InSync;
        assert_eq!(
            commit_refusal_message(false, true, &synced),
            "Only the owner can commit this document",
            "an editor may edit, so only the commit is missing"
        );
        assert_eq!(commit_refusal_message(false, false, &synced), "This session is read-only", "a viewer cannot write either");
        assert_eq!(
            commit_refusal_message(true, true, &crate::collab_session::Status::Diverged),
            commit_blocked_message(&crate::collab_session::Status::Diverged),
            "the owner's refusal is about the session, not the role"
        );
    }
}
