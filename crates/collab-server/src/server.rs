//! The listening half: one thread per socket, a plain `GET` for the operating surface, and an
//! RFC 6455 upgrade for a room. A connection authenticates in its first frame and never before.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, sync_channel};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use craft_live::{JoinRequest, Role, Scope, SessionId};

use crate::frame::{self, ClientMsg, PeerView, ServerMsg};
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
pub fn serve(state: Arc<AppState>, listener: TcpListener) -> io::Result<()> {
    loop {
        if state.stopped() {
            return Ok(());
        }
        match listener.accept() {
            Ok((stream, _)) => {
                if state.stopped() {
                    return Ok(());
                }
                let connection = Arc::clone(&state);
                let counters = &state.counters;
                counters.total.fetch_add(1, Ordering::Relaxed);
                if std::thread::Builder::new().name("collab-connection".into()).spawn(move || handle(stream, connection)).is_err() {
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

fn handle(stream: TcpStream, state: Arc<AppState>) {
    state.counters.active.fetch_add(1, Ordering::Relaxed);
    let _guard = ActiveGuard(Arc::clone(&state));
    if let Err(error) = serve_connection(stream, &state)
        && error.kind() != io::ErrorKind::UnexpectedEof
        && error.kind() != io::ErrorKind::ConnectionReset
    {
        eprintln!("wordcraft-collab-server: connection closed: {error}");
    }
}

fn serve_connection(mut stream: TcpStream, state: &Arc<AppState>) -> io::Result<()> {
    stream.set_read_timeout(Some(HANDSHAKE_TIMEOUT))?;
    stream.set_write_timeout(Some(HANDSHAKE_TIMEOUT))?;
    let reader_stream = stream.try_clone()?;
    let mut reader = BufReader::new(reader_stream);
    let Some(request) = read_head(&mut reader)? else {
        return Ok(());
    };
    match (request.method.as_str(), request.target.as_str()) {
        ("GET", "/healthz") => answer(&mut stream, "200 OK", "application/json", &state.health_json()),
        ("GET", "/metrics") => answer(&mut stream, "200 OK", "text/plain; version=0.0.4", &state.metrics_text()),
        ("GET", "/ws") => {
            let Some(key) = request.header("sec-websocket-key") else {
                return answer(&mut stream, "400 Bad Request", "text/plain", "a WebSocket upgrade needs Sec-WebSocket-Key\n");
            };
            if request.header("upgrade").is_none_or(|value| !value.eq_ignore_ascii_case("websocket")) {
                return answer(&mut stream, "400 Bad Request", "text/plain", "the request is not a WebSocket upgrade\n");
            }
            stream.write_all(frame::upgrade_response(key).as_bytes())?;
            state.counters.upgrades.fetch_add(1, Ordering::Relaxed);
            stream.set_read_timeout(Some(POLL))?;
            stream.set_write_timeout(Some(POLL))?;
            ws_loop(&mut stream, &mut reader, state)
        }
        _ => answer(&mut stream, "404 Not Found", "text/plain", "not found\n"),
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

fn answer(stream: &mut TcpStream, status: &str, content_type: &str, body: &str) -> io::Result<()> {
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
    rx: Receiver<ServerMsg>,
}

fn ws_loop(stream: &mut TcpStream, reader: &mut impl Read, state: &Arc<AppState>) -> io::Result<()> {
    let mut connection = match authenticate(stream, reader, state)? {
        Some(connection) => connection,
        None => return Ok(()),
    };
    let result = pump(stream, reader, state, &mut connection);
    connection.room.leave(&connection.session);
    result
}

/// The first frame must be a join. A refusal is written and the socket closed; a `None` answer
/// means the socket is already gone.
fn authenticate(stream: &mut TcpStream, reader: &mut impl Read, state: &Arc<AppState>) -> io::Result<Option<Connection>> {
    let Some((opcode, payload)) = frame::read_frame(reader, frame::MAX_FRAME)? else {
        return Ok(None);
    };
    state.counters.frames_in.fetch_add(1, Ordering::Relaxed);
    state.counters.bytes_in.fetch_add(payload.len() as u64, Ordering::Relaxed);
    if opcode == frame::CLOSE {
        return Ok(None);
    }
    if opcode == frame::PING {
        write_message(stream, &ServerMsg::Pong, state)?;
        return Ok(None);
    }
    let message = match frame::decode(&payload) {
        Ok(message) => message,
        Err(error) => {
            state.counters.auth_failures.fetch_add(1, Ordering::Relaxed);
            refuse(stream, "malformed", &error.to_string(), state)?;
            return Ok(None);
        }
    };
    let ClientMsg::Join { token, display, resume } = message else {
        state.counters.auth_failures.fetch_add(1, Ordering::Relaxed);
        refuse(stream, "auth_required", "the first frame must be a join", state)?;
        return Ok(None);
    };
    if token.len() > MAX_TOKEN {
        state.counters.auth_failures.fetch_add(1, Ordering::Relaxed);
        refuse(stream, "token_too_large", "the ticket is larger than the limit", state)?;
        return Ok(None);
    }
    let Some(document) = crate::auth::document_of(&token) else {
        state.counters.auth_failures.fetch_add(1, Ordering::Relaxed);
        refuse(stream, "auth_failed", "the ticket does not name a document", state)?;
        return Ok(None);
    };
    let room = match state.room(&document) {
        Ok(Some(room)) => room,
        Ok(None) => {
            state.counters.refused.fetch_add(1, Ordering::Relaxed);
            refuse(stream, "too_many_rooms", "the listener serves as many rooms as it may", state)?;
            return Ok(None);
        }
        Err(error) => {
            state.counters.refused.fetch_add(1, Ordering::Relaxed);
            refuse(stream, "storage", &error.to_string(), state)?;
            return Ok(None);
        }
    };
    let claims = match crate::auth::verify(&token, &state.config().jwt_secret, now_secs(), &document) {
        Ok(claims) => claims,
        Err(error) => {
            state.counters.auth_failures.fetch_add(1, Ordering::Relaxed);
            refuse(stream, error.code, error.message, state)?;
            return Ok(None);
        }
    };
    let display = display.trim();
    if display.is_empty() || display.len() > 120 {
        refuse(stream, "display", "a display name is one to 120 characters", state)?;
        return Ok(None);
    }
    let (tx, rx): (SyncSender<ServerMsg>, Receiver<ServerMsg>) = sync_channel(crate::PEER_QUEUE);
    let request = JoinRequest { display: display.to_owned(), role: claims.role, resume: resume.to_join() };
    let (joined, presence) = match room.join(&request, tx) {
        Ok(joined) => joined,
        Err(RoomError::TooManyPeers) => {
            state.counters.refused.fetch_add(1, Ordering::Relaxed);
            refuse(stream, "room_full", "the room holds as many peers as it may", state)?;
            return Ok(None);
        }
        // A resume point this room cannot serve is not an authentication failure: the client starts
        // from the document and joins fresh.
        Err(error @ RoomError::Sequence { .. }) => {
            state.counters.refused.fetch_add(1, Ordering::Relaxed);
            refuse(stream, "sequence_ahead", &error.to_string(), state)?;
            return Ok(None);
        }
        Err(error @ RoomError::Storage(_)) => {
            state.counters.refused.fetch_add(1, Ordering::Relaxed);
            refuse(stream, "storage", &error.to_string(), state)?;
            return Ok(None);
        }
        Err(error) => {
            refuse(stream, "refused", &error.to_string(), state)?;
            return Ok(None);
        }
    };
    let peer = frame::peer_view(&joined.peer);
    write_message(stream, &frame::joined_view(&joined, presence), state)?;
    Ok(Some(Connection { room, session: joined.session, peer, role: claims.role, rx }))
}

/// The socket after the join: client frames in, the room's outbox and answered requests out.
fn pump(stream: &mut TcpStream, reader: &mut impl Read, state: &Arc<AppState>, connection: &mut Connection) -> io::Result<()> {
    loop {
        drain(stream, state, connection)?;
        let Some((opcode, payload)) = frame::read_frame(reader, frame::MAX_FRAME)? else {
            continue;
        };
        match opcode {
            frame::CLOSE => return Ok(()),
            frame::PING => write_message(stream, &ServerMsg::Pong, state)?,
            frame::TEXT => {
                state.counters.frames_in.fetch_add(1, Ordering::Relaxed);
                state.counters.bytes_in.fetch_add(payload.len() as u64, Ordering::Relaxed);
                if !dispatch(stream, state, connection, &payload)? {
                    return Ok(());
                }
            }
            _ => {}
        }
    }
}

fn drain(stream: &mut TcpStream, state: &Arc<AppState>, connection: &mut Connection) -> io::Result<()> {
    loop {
        match connection.rx.try_recv() {
            Ok(message) => write_message(stream, &message, state)?,
            Err(TryRecvError::Empty | TryRecvError::Disconnected) => return Ok(()),
        }
    }
}

/// `false` ends the connection.
fn dispatch(stream: &mut TcpStream, state: &Arc<AppState>, connection: &mut Connection, payload: &[u8]) -> io::Result<bool> {
    let message = match frame::decode(payload) {
        Ok(message) => message,
        Err(error) => {
            refuse(stream, "malformed", &error.to_string(), state)?;
            return Ok(false);
        }
    };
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
            write_message(stream, &ServerMsg::Pong, state)?;
            Ok(())
        }
    };
    match result {
        Ok(()) => Ok(true),
        Err((code, detail)) => {
            refuse(stream, &code, &detail, state)?;
            Ok(code != "malformed")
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

fn refuse(stream: &mut TcpStream, code: &str, detail: &str, state: &Arc<AppState>) -> io::Result<()> {
    write_message(stream, &ServerMsg::Refused { code: code.to_owned(), detail: detail.to_owned() }, state)
}

fn write_message(stream: &mut TcpStream, message: &ServerMsg, state: &Arc<AppState>) -> io::Result<()> {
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
