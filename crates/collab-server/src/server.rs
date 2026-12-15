//! The listening half: one thread per socket, a plain `GET` for the operating surface, and an
//! RFC 6455 upgrade for a room. A connection authenticates in its first frame and never before.

use std::io::{self, BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, sync_channel};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use craft_live::{JoinRequest, Role, Scope, SessionId};

use crate::frame::{self, ClientMsg, PeerView, ServerMsg};
use crate::tls::Stream;
use crate::{AppState, Room, RoomError};

/// The longest request head accepted before an answer.
const MAX_HEAD: usize = 64 * 1024;
/// The longest ticket a join frame may carry.
const MAX_TOKEN: usize = 8 * 1024;
/// The read timeout of an idle socket: the loop also drains the peer's outbox each pass.
const POLL: Duration = Duration::from_millis(250);
/// The handshake's own timeout; a client that stalls before its join is closed.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);

/// Accept sockets until [`AppState::shutdown`] is called. A shutdown wakes the blocking accept by
/// the caller's own probe connection.
///
/// When the configuration names a certificate and a key the accepted socket is wrapped in TLS
/// before it is handled, on the same port as the operating endpoints; a failed handshake closes the
/// socket there and never reaches a frame.
pub fn serve(state: Arc<AppState>, listener: TcpListener) -> io::Result<()> {
    let tls = state.config().tls.as_ref().map(crate::tls::server_config).transpose()?;
    loop {
        if state.stopped() {
            return Ok(());
        }
        match listener.accept() {
            Ok((socket, _)) => {
                if state.stopped() {
                    return Ok(());
                }
                let connection = Arc::clone(&state);
                let counters = &state.counters;
                counters.total.fetch_add(1, Ordering::Relaxed);
                let tls = tls.clone();
                let spawned = std::thread::Builder::new().name("collab-connection".into()).spawn(move || {
                    let accepted = match &tls {
                        Some(config) => crate::tls::accept(socket, config),
                        None => Ok(Stream::Plain(socket)),
                    };
                    match accepted {
                        Ok(stream) => handle(stream, connection),
                        Err(error) => {
                            connection.counters.refused.fetch_add(1, Ordering::Relaxed);
                            eprintln!("wordcraft-collab-server: the handshake was refused: {error}");
                        }
                    }
                });
                if spawned.is_err() {
                    counters.refused.fetch_add(1, Ordering::Relaxed);
                }
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        }
    }
}

struct ActiveGuard(Arc<AppState>);

impl Drop for ActiveGuard {
    fn drop(&mut self) {
        self.0.counters.active.fetch_sub(1, Ordering::Relaxed);
    }
}

fn handle(stream: Stream, state: Arc<AppState>) {
    state.counters.active.fetch_add(1, Ordering::Relaxed);
    let _guard = ActiveGuard(Arc::clone(&state));
    if let Err(error) = serve_connection(stream, &state)
        && error.kind() != io::ErrorKind::UnexpectedEof
        && error.kind() != io::ErrorKind::ConnectionReset
    {
        eprintln!("wordcraft-collab-server: connection closed: {error}");
    }
}

fn serve_connection(stream: Stream, state: &Arc<AppState>) -> io::Result<()> {
    stream.timeouts(Some(HANDSHAKE_TIMEOUT), Some(HANDSHAKE_TIMEOUT))?;
    let mut reader = BufReader::new(stream);
    let Some(request) = read_head(&mut reader)? else {
        return Ok(());
    };
    match (request.method.as_str(), request.target.as_str()) {
        ("GET", "/healthz") => answer(reader.get_mut(), "200 OK", "application/json", &state.health_json()),
        ("GET", "/metrics") => answer(reader.get_mut(), "200 OK", "text/plain; version=0.0.4", &state.metrics_text()),
        ("GET", "/ws") => {
            let Some(key) = request.header("sec-websocket-key") else {
                return answer(reader.get_mut(), "400 Bad Request", "text/plain", "a WebSocket upgrade needs Sec-WebSocket-Key\n");
            };
            if request.header("upgrade").is_none_or(|value| !value.eq_ignore_ascii_case("websocket")) {
                return answer(reader.get_mut(), "400 Bad Request", "text/plain", "the request is not a WebSocket upgrade\n");
            }
            reader.get_mut().write_all(frame::upgrade_response(key).as_bytes())?;
            state.counters.upgrades.fetch_add(1, Ordering::Relaxed);
            reader.get_mut().timeouts(Some(POLL), Some(POLL))?;
            ws_loop(&mut reader, state)
        }
        _ => answer(reader.get_mut(), "404 Not Found", "text/plain", "not found\n"),
    }
}

struct RequestHead {
    method: String,
    target: String,
    headers: Vec<(String, String)>,
}

impl RequestHead {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str())
    }
}

fn read_head(reader: &mut impl BufRead) -> io::Result<Option<RequestHead>> {
    let mut line = String::new();
    if reader.read_line(&mut line)? == 0 {
        return Ok(None);
    }
    let mut parts = line.split_whitespace();
    let (Some(method), Some(target)) = (parts.next(), parts.next()) else {
        return Ok(None);
    };
    let mut head = RequestHead { method: method.to_owned(), target: target.to_owned(), headers: Vec::new() };
    let mut total = line.len();
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            return Ok(None);
        }
        total += line.len();
        if total > MAX_HEAD {
            return Ok(None);
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            return Ok(Some(head));
        }
        if let Some((name, value)) = trimmed.split_once(':') {
            head.headers.push((name.trim().to_ascii_lowercase(), value.trim().to_owned()));
        }
    }
}

fn answer(stream: &mut impl Write, status: &str, content_type: &str, body: &str) -> io::Result<()> {
    let head = format!("HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
    stream.write_all(head.as_bytes())?;
    stream.write_all(body.as_bytes())
}

/// One joined connection.
struct Connection {
    room: Arc<Room>,
    session: SessionId,
    peer: PeerView,
    role: Role,
    /// The cabinet session the ticket names: the lease is granted and checked by it.
    cabinet: String,
    /// A chunked commit that began on this connection and has not ended yet.
    commit: Option<PendingCommit>,
    rx: Receiver<ServerMsg>,
}

/// A chunked commit being assembled for one connection. It never crosses to another connection and
/// is dropped with it; the cabinet's sink sees the bytes only at `CommitEnd`, all at once.
struct PendingCommit {
    expected: Option<String>,
    total: usize,
    bytes: Vec<u8>,
}

fn ws_loop(reader: &mut BufReader<Stream>, state: &Arc<AppState>) -> io::Result<()> {
    let mut connection = match authenticate(reader, state)? {
        Some(connection) => connection,
        None => return Ok(()),
    };
    let result = pump(reader, state, &mut connection);
    connection.room.leave(&connection.session);
    result
}

/// The first frame must be a join. A refusal is written and the socket closed; a `None` answer
/// means the socket is already gone.
fn authenticate(reader: &mut BufReader<Stream>, state: &Arc<AppState>) -> io::Result<Option<Connection>> {
    let Some((opcode, payload)) = frame::read_frame(reader, frame::MAX_FRAME)? else {
        return Ok(None);
    };
    state.counters.frames_in.fetch_add(1, Ordering::Relaxed);
    state.counters.bytes_in.fetch_add(payload.len() as u64, Ordering::Relaxed);
    if opcode == frame::CLOSE {
        return Ok(None);
    }
    if opcode == frame::PING {
        write_message(reader.get_mut(), &ServerMsg::Pong, state)?;
        return Ok(None);
    }
    let message = match frame::decode(&payload) {
        Ok(message) => message,
        Err(error) => {
            state.counters.auth_failures.fetch_add(1, Ordering::Relaxed);
            refuse(reader.get_mut(), "malformed", &error.to_string(), state)?;
            return Ok(None);
        }
    };
    let ClientMsg::Join { token, display, resume } = message else {
        state.counters.auth_failures.fetch_add(1, Ordering::Relaxed);
        refuse(reader.get_mut(), "auth_required", "the first frame must be a join", state)?;
        return Ok(None);
    };
    if token.len() > MAX_TOKEN {
        state.counters.auth_failures.fetch_add(1, Ordering::Relaxed);
        refuse(reader.get_mut(), "token_too_large", "the ticket is larger than the limit", state)?;
        return Ok(None);
    }
    let Some(document) = crate::auth::document_of(&token) else {
        state.counters.auth_failures.fetch_add(1, Ordering::Relaxed);
        refuse(reader.get_mut(), "auth_failed", "the ticket does not name a document", state)?;
        return Ok(None);
    };
    let room = match state.room(&document) {
        Ok(Some(room)) => room,
        Ok(None) => {
            state.counters.refused.fetch_add(1, Ordering::Relaxed);
            refuse(reader.get_mut(), "too_many_rooms", "the listener serves as many rooms as it may", state)?;
            return Ok(None);
        }
        Err(error) => {
            state.counters.refused.fetch_add(1, Ordering::Relaxed);
            refuse(reader.get_mut(), "storage", &error.to_string(), state)?;
            return Ok(None);
        }
    };
    let claims = match crate::auth::verify(&token, &state.config().jwt_secret, now_secs(), &document) {
        Ok(claims) => claims,
        Err(error) => {
            state.counters.auth_failures.fetch_add(1, Ordering::Relaxed);
            refuse(reader.get_mut(), error.code, error.message, state)?;
            return Ok(None);
        }
    };
    let display = display.trim();
    if display.is_empty() || display.len() > 120 {
        refuse(reader.get_mut(), "display", "a display name is one to 120 characters", state)?;
        return Ok(None);
    }
    let (tx, rx): (SyncSender<ServerMsg>, Receiver<ServerMsg>) = sync_channel(crate::PEER_QUEUE);
    let request = JoinRequest { display: display.to_owned(), role: claims.role, resume: resume.to_join() };
    let (joined, presence) = match room.join(&request, &claims.sid, tx) {
        Ok(joined) => joined,
        Err(RoomError::TooManyPeers) => {
            state.counters.refused.fetch_add(1, Ordering::Relaxed);
            refuse(reader.get_mut(), "room_full", "the room holds as many peers as it may", state)?;
            return Ok(None);
        }
        // A resume point this room cannot serve is not an authentication failure: the client starts
        // from the document and joins fresh.
        Err(error @ RoomError::Sequence { .. }) => {
            state.counters.refused.fetch_add(1, Ordering::Relaxed);
            refuse(reader.get_mut(), "sequence_ahead", &error.to_string(), state)?;
            return Ok(None);
        }
        Err(error @ RoomError::Storage(_)) => {
            state.counters.refused.fetch_add(1, Ordering::Relaxed);
            refuse(reader.get_mut(), "storage", &error.to_string(), state)?;
            return Ok(None);
        }
        Err(error) => {
            refuse(reader.get_mut(), "refused", &error.to_string(), state)?;
            return Ok(None);
        }
    };
    let peer = frame::peer_view(&joined.peer);
    let lease = room.lease_session();
    write_message(reader.get_mut(), &frame::joined_view(&joined, &claims.sid, lease.as_deref(), presence), state)?;
    Ok(Some(Connection { room, session: joined.session, peer, role: claims.role, cabinet: claims.sid, commit: None, rx }))
}

/// The socket after the join: client frames in, the room's outbox and answered requests out.
fn pump(reader: &mut BufReader<Stream>, state: &Arc<AppState>, connection: &mut Connection) -> io::Result<()> {
    loop {
        drain(reader, state, connection)?;
        let Some((opcode, payload)) = frame::read_frame(reader, frame::MAX_FRAME)? else {
            continue;
        };
        match opcode {
            frame::CLOSE => return Ok(()),
            frame::PING => write_message(reader.get_mut(), &ServerMsg::Pong, state)?,
            frame::TEXT => {
                state.counters.frames_in.fetch_add(1, Ordering::Relaxed);
                state.counters.bytes_in.fetch_add(payload.len() as u64, Ordering::Relaxed);
                if !dispatch(reader, state, connection, &payload)? {
                    return Ok(());
                }
            }
            _ => {}
        }
    }
}

fn drain(reader: &mut BufReader<Stream>, state: &Arc<AppState>, connection: &mut Connection) -> io::Result<()> {
    loop {
        match connection.rx.try_recv() {
            Ok(message) => write_message(reader.get_mut(), &message, state)?,
            Err(TryRecvError::Empty | TryRecvError::Disconnected) => return Ok(()),
        }
    }
}

/// `false` ends the connection.
fn dispatch(reader: &mut BufReader<Stream>, state: &Arc<AppState>, connection: &mut Connection, payload: &[u8]) -> io::Result<bool> {
    let message = match frame::decode(payload) {
        Ok(message) => message,
        Err(error) => {
            refuse(reader.get_mut(), "malformed", &error.to_string(), state)?;
            return Ok(false);
        }
    };
    // A commit is a request the connection answers with its own `Committed` frame, not a signal
    // the room fans out; it is handled before the result-shaped dispatch below. A file that fits
    // one frame is the single `Commit`; a larger file is assembled from begin/chunk/end frames
    // on this connection and reaches the cabinet only when the last chunk matches the total.
    match &message {
        ClientMsg::Commit { expected, file } => {
            if connection.commit.is_some() {
                refuse(reader.get_mut(), "malformed", "a commit is already in progress on this connection", state)?;
                return Ok(true);
            }
            let Some(file) = base64_decode(file) else {
                refuse(reader.get_mut(), "malformed", "the commit's file is not base64", state)?;
                return Ok(true);
            };
            if file.len() > frame::MAX_COMMIT_FILE {
                refuse(reader.get_mut(), "too_large", "the room's commit frame carries a file this size", state)?;
                return Ok(true);
            }
            return finish_commit(reader, state, connection, expected.as_deref(), &file);
        }
        ClientMsg::CommitBegin { expected, total } => {
            if connection.commit.is_some() {
                refuse(reader.get_mut(), "malformed", "a commit is already in progress on this connection", state)?;
                return Ok(true);
            }
            if *total > frame::MAX_COMMIT_TOTAL {
                refuse(
                    reader.get_mut(),
                    "too_large",
                    &format!("the commit is {total} bytes and a chunked commit carries at most {}", frame::MAX_COMMIT_TOTAL),
                    state,
                )?;
                return Ok(true);
            }
            if connection.role == Role::View {
                refuse(reader.get_mut(), "read_only", "a viewer does not commit", state)?;
                return Ok(true);
            }
            connection.commit = Some(PendingCommit { expected: expected.clone(), total: *total, bytes: Vec::new() });
            return Ok(true);
        }
        ClientMsg::CommitChunk { data } => {
            let Some(pending) = connection.commit.as_mut() else {
                refuse(reader.get_mut(), "malformed", "a commit chunk arrived before the commit began", state)?;
                return Ok(true);
            };
            let Some(chunk) = base64_decode(data) else {
                connection.commit = None;
                refuse(reader.get_mut(), "malformed", "a commit chunk is not base64", state)?;
                return Ok(true);
            };
            if pending.bytes.len().saturating_add(chunk.len()) > pending.total {
                connection.commit = None;
                refuse(reader.get_mut(), "too_large", "the commit carries more bytes than it declared", state)?;
                return Ok(true);
            }
            pending.bytes.extend_from_slice(&chunk);
            return Ok(true);
        }
        ClientMsg::CommitEnd => {
            let Some(pending) = connection.commit.take() else {
                refuse(reader.get_mut(), "malformed", "a commit end arrived before the commit began", state)?;
                return Ok(true);
            };
            if pending.bytes.len() != pending.total {
                let detail = format!("the commit carried {} of {} declared bytes", pending.bytes.len(), pending.total);
                refuse(reader.get_mut(), "malformed", &detail, state)?;
                return Ok(true);
            }
            return finish_commit(reader, state, connection, pending.expected.as_deref(), &pending.bytes);
        }
        ClientMsg::CommitRef { expected, reference, size } => {
            if connection.commit.is_some() {
                refuse(reader.get_mut(), "malformed", "a commit is already in progress on this connection", state)?;
                return Ok(true);
            }
            if reference.is_empty() || reference.len() > frame::MAX_COMMIT_REFERENCE || reference.bytes().any(|byte| !(0x21..=0x7e).contains(&byte)) {
                refuse(
                    reader.get_mut(),
                    "malformed",
                    &format!("the commit reference must be 1..={} visible ASCII bytes", frame::MAX_COMMIT_REFERENCE),
                    state,
                )?;
                return Ok(true);
            }
            return finish_commit_reference(reader, state, connection, expected.as_deref(), reference, *size);
        }
        _ => {}
    }
    let result = match message {
        ClientMsg::Join { .. } => Err(("already_joined".to_owned(), "this connection already joined".to_owned())),
        ClientMsg::Acquire { scope, ttl_ms } => connection.room.acquire(&connection.session, &Scope::new(scope), ttl_ms).map_err(session_error),
        ClientMsg::Refresh { scope, ttl_ms } => connection.room.refresh(&connection.session, &Scope::new(scope), ttl_ms).map_err(session_error),
        ClientMsg::Release { scope } => connection.room.release(&connection.session, &Scope::new(scope)).map_err(session_error),
        ClientMsg::Submit { body } => body.to_body().map_err(|error| ("malformed".to_owned(), error.to_string())).and_then(|body| {
            connection.room.submit(&connection.session, body).map(|_| ()).map_err(|error| {
                state.counters.submit_failures.fetch_add(1, Ordering::Relaxed);
                session_error(error)
            })
        }),
        // Handled above, before the connection-level answer.
        ClientMsg::Commit { .. }
        | ClientMsg::CommitBegin { .. }
        | ClientMsg::CommitChunk { .. }
        | ClientMsg::CommitEnd
        | ClientMsg::CommitRef { .. } => Ok(()),
        ClientMsg::Presence { kind, payload } => {
            base64_decode(&payload).ok_or_else(|| ("malformed".to_owned(), "the presence payload is not base64".to_owned())).and_then(|payload| {
                let peer = &connection.peer;
                let role = frame::role_name(connection.role);
                connection
                    .room
                    .publish(&connection.session, &peer.id, &peer.display, role, &kind, payload)
                    .map_err(|error| ("refused".to_owned(), error))
            })
        }
        ClientMsg::Leave => return Ok(false),
        ClientMsg::Ping => {
            write_message(reader.get_mut(), &ServerMsg::Pong, state)?;
            Ok(())
        }
    };
    match result {
        Ok(()) => Ok(true),
        Err((code, detail)) => {
            refuse(reader.get_mut(), &code, &detail, state)?;
            Ok(code != "malformed")
        }
    }
}

/// Hand the assembled file to the room's commit, which checks the lease and calls the cabinet's
/// sink; the connection answers its own `Committed` or refusal frame.
fn finish_commit(
    reader: &mut BufReader<Stream>,
    state: &Arc<AppState>,
    connection: &Connection,
    expected: Option<&str>,
    file: &[u8],
) -> io::Result<bool> {
    if connection.role == Role::View {
        refuse(reader.get_mut(), "read_only", "a viewer does not commit", state)?;
        return Ok(true);
    }
    match connection.room.commit(&connection.cabinet, expected, file, state.sink()) {
        Ok(committed) => {
            let answer = ServerMsg::Committed { version: committed.version, etag: committed.etag };
            write_message(reader.get_mut(), &answer, state).map(|()| true)
        }
        Err((code, detail)) => {
            refuse(reader.get_mut(), &code, &detail, state)?;
            Ok(true)
        }
    }
}

/// Hand a by-reference commit to the room's lease-checked commit and the cabinet's sink; no file
/// bytes are assembled or stored here. The connection answers `Committed` or the sink's refusal.
fn finish_commit_reference(
    reader: &mut BufReader<Stream>,
    state: &Arc<AppState>,
    connection: &Connection,
    expected: Option<&str>,
    reference: &str,
    size: usize,
) -> io::Result<bool> {
    if connection.role == Role::View {
        refuse(reader.get_mut(), "read_only", "a viewer does not commit", state)?;
        return Ok(true);
    }
    match connection.room.commit_reference(&connection.cabinet, expected, reference, size, state.sink()) {
        Ok(committed) => {
            let answer = ServerMsg::Committed { version: committed.version, etag: committed.etag };
            write_message(reader.get_mut(), &answer, state).map(|()| true)
        }
        Err((code, detail)) => {
            refuse(reader.get_mut(), &code, &detail, state)?;
            Ok(true)
        }
    }
}

fn session_error(error: craft_live::SessionError) -> (String, String) {
    let code = match error {
        craft_live::SessionError::ReadOnly => "read_only",
        craft_live::SessionError::LockRequired(_) | craft_live::SessionError::Locked { .. } => "locked",
        craft_live::SessionError::UnknownSession => "unknown_session",
        craft_live::SessionError::Absent => "absent",
        _ => "refused",
    };
    (code.to_owned(), error.to_string())
}

fn refuse(stream: &mut impl Write, code: &str, detail: &str, state: &Arc<AppState>) -> io::Result<()> {
    write_message(stream, &ServerMsg::Refused { code: code.to_owned(), detail: detail.to_owned() }, state)
}

fn write_message(stream: &mut impl Write, message: &ServerMsg, state: &Arc<AppState>) -> io::Result<()> {
    let payload = frame::encode(message)?;
    frame::write_frame(stream, frame::TEXT, &payload)?;
    state.counters.frames_out.fetch_add(1, Ordering::Relaxed);
    Ok(())
}

fn base64_decode(payload: &str) -> Option<Vec<u8>> {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.decode(payload).ok()
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_secs()).unwrap_or(0)
}
