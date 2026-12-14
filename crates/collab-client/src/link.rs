//! The socket: RFC 6455 from the cabinet's side — masked frames out, the room's frames in.
//!
//! A [`Link`] is one upgraded connection to the listener's `/ws`. It sends the JSON messages
//! `wordcraft-collab-wire` names and hands back what the room answers; it never reads a body and
//! never decides what a message means. A read that finds the socket quiet for its window answers
//! `None`, so a caller can poll a window at a time instead of blocking on the room.
//!
//! The socket is plain unless the endpoint holds a [`Tls`](crate::Tls); then the same frames cross
//! a rustls layer and a listener without a certificate the roots accept is refused before the
//! upgrade.

use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

use base64::Engine as _;
#[cfg(not(target_arch = "wasm32"))]
use rustls::{ClientConnection, StreamOwned};
use wordcraft_collab_wire::frame::{self, ClientMsg, ServerMsg};

use crate::client::ClientError;
use crate::tls::Tls;

/// How long a dial waits for the socket and for the upgrade answer.
pub const DIAL_TIMEOUT: Duration = Duration::from_secs(10);

/// The longest upgrade answer this link reads before it gives up on the listener.
const MAX_HEAD: usize = 8 * 1024;

/// The bytes the link reads and writes: a plain socket or the TLS layer over it. The browser build
/// has the plain arm only; its TLS type refuses to be built at all.
enum Io {
    Plain(TcpStream),
    #[cfg(not(target_arch = "wasm32"))]
    Tls(Box<StreamOwned<ClientConnection, TcpStream>>),
}

impl Read for Io {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        match self {
            Io::Plain(socket) => socket.read(buffer),
            #[cfg(not(target_arch = "wasm32"))]
            Io::Tls(stream) => stream.read(buffer),
        }
    }
}

impl Write for Io {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        match self {
            Io::Plain(socket) => socket.write(buffer),
            #[cfg(not(target_arch = "wasm32"))]
            Io::Tls(stream) => stream.write(buffer),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Io::Plain(socket) => socket.flush(),
            #[cfg(not(target_arch = "wasm32"))]
            Io::Tls(stream) => stream.flush(),
        }
    }
}

/// One upgraded socket to the room.
pub struct Link {
    io: Io,
    /// The same socket, kept for timeouts: a timeout belongs to the socket under the TLS layer.
    socket: TcpStream,
}

impl std::fmt::Debug for Link {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Link").field("socket", &self.socket).finish_non_exhaustive()
    }
}

impl Link {
    /// Dial `addr` and finish the WebSocket upgrade on `/ws`.
    pub fn dial(addr: SocketAddr, timeout: Duration, tls: Option<&Tls>) -> Result<Link, ClientError> {
        let socket = TcpStream::connect_timeout(&addr, timeout).map_err(ClientError::io)?;
        socket.set_nodelay(true).map_err(ClientError::io)?;
        socket.set_read_timeout(Some(timeout)).map_err(ClientError::io)?;
        socket.set_write_timeout(Some(timeout)).map_err(ClientError::io)?;
        let mut link = match tls {
            None => {
                let io = Io::Plain(socket.try_clone().map_err(ClientError::io)?);
                Link { io, socket }
            }
            #[cfg(not(target_arch = "wasm32"))]
            Some(tls) => {
                let io = Io::Tls(Box::new(tls.connect(addr, socket.try_clone().map_err(ClientError::io)?)?));
                Link { io, socket }
            }
            #[cfg(target_arch = "wasm32")]
            Some(_) => return Err(ClientError::Link("TLS is native-only: the browser path dials through its host bridge".to_owned())),
        };
        let request = format!(
            "GET /ws HTTP/1.1\r\nHost: {addr}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {}\r\nSec-WebSocket-Version: 13\r\n\r\n",
            nonce(16)?
        );
        link.io.write_all(request.as_bytes()).map_err(ClientError::io)?;
        let head = link.read_head()?;
        if !head.starts_with("HTTP/1.1 101") {
            let status = head.lines().next().unwrap_or("no answer");
            return Err(ClientError::Handshake(format!("the listener answered {status}")));
        }
        Ok(link)
    }

    /// Put one client message on the wire.
    pub fn send(&mut self, message: &ClientMsg) -> Result<(), ClientError> {
        let payload = serde_json::to_vec(message).map_err(|error| ClientError::Handshake(format!("the message does not encode: {error}")))?;
        write_frame(&mut self.io, frame::TEXT, &payload).map_err(ClientError::io)
    }

    /// The next message the room sent, or `None` when `wait` passed with the socket quiet.
    pub fn next(&mut self, wait: Duration) -> Result<Option<ServerMsg>, ClientError> {
        self.socket.set_read_timeout(Some(wait)).map_err(ClientError::io)?;
        loop {
            let Some((opcode, payload)) = read_frame(&mut self.io)? else { return Ok(None) };
            match opcode {
                frame::CLOSE => return Err(ClientError::Closed),
                frame::TEXT => {
                    let message = serde_json::from_slice(&payload)
                        .map_err(|error| ClientError::Handshake(format!("the room sent a frame that is not a message: {error}")))?;
                    return Ok(Some(message));
                }
                // A ping, a pong or a binary frame: nothing this link acts on, but it keeps reading
                // inside the same window.
                _ => continue,
            }
        }
    }

    /// Send a close frame. The room drops the session's presence and locks and keeps the sequence.
    pub fn close(mut self) {
        let _ = write_frame(&mut self.io, frame::CLOSE, &[]);
    }

    /// The upgrade answer up to and including its blank line.
    fn read_head(&mut self) -> Result<String, ClientError> {
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            if head.len() >= MAX_HEAD {
                return Err(ClientError::Handshake("the upgrade answer is larger than the head limit".to_owned()));
            }
            match self.io.read(&mut byte) {
                Ok(0) => return Err(ClientError::Closed),
                Ok(_) => head.push(byte[0]),
                Err(error) if is_idle(&error) || error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(ClientError::io(error)),
            }
        }
        String::from_utf8(head).map_err(|_| ClientError::Handshake("the upgrade answer is not UTF-8".to_owned()))
    }
}

/// A base64 nonce: the upgrade key and the mask a client frame carries.
fn nonce(bytes: usize) -> Result<String, ClientError> {
    let mut raw = vec![0u8; bytes];
    getrandom::fill(&mut raw).map_err(|error| ClientError::Link(format!("no random bytes: {error}")))?;
    Ok(base64::engine::general_purpose::STANDARD.encode(raw))
}

/// One whole frame from the room, or `None` when the first byte does not arrive inside the socket's
/// read window.
///
/// A server frame is never masked and never fragmented; one that is either answers an error and the
/// caller closes.
fn read_frame(io: &mut impl Read) -> Result<Option<(u8, Vec<u8>)>, ClientError> {
    let mut start = [0u8; 1];
    if !read_start(io, &mut start)? {
        return Ok(None);
    }
    let mut head = [0u8; 1];
    read_full(io, &mut head)?;
    let opcode = start[0] & 0x0f;
    if start[0] & 0x80 == 0 && opcode < frame::CLOSE {
        return Err(ClientError::Handshake("the room fragmented a frame".to_owned()));
    }
    if head[0] & 0x80 != 0 {
        return Err(ClientError::Handshake("the room masked a server frame".to_owned()));
    }
    let length = match head[0] & 0x7f {
        126 => {
            let mut extended = [0u8; 2];
            read_full(io, &mut extended)?;
            usize::from(u16::from_be_bytes(extended))
        }
        127 => {
            let mut extended = [0u8; 8];
            read_full(io, &mut extended)?;
            usize::try_from(u64::from_be_bytes(extended))
                .map_err(|_| ClientError::Handshake("the room's frame length does not fit this machine".to_owned()))?
        }
        short => usize::from(short),
    };
    if length > frame::MAX_FRAME {
        return Err(ClientError::Handshake("the room's frame is larger than the limit".to_owned()));
    }
    let mut payload = vec![0u8; length];
    read_full(io, &mut payload)?;
    Ok(Some((opcode, payload)))
}

/// The first byte of a frame, or `false` when the window passed with the socket idle.
fn read_start(io: &mut impl Read, buffer: &mut [u8]) -> Result<bool, ClientError> {
    loop {
        match io.read(buffer) {
            Ok(0) => return Err(ClientError::Closed),
            Ok(_) => return Ok(true),
            Err(error) if is_idle(&error) => return Ok(false),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(ClientError::io(error)),
        }
    }
}

/// The rest of a frame, waiting through the socket's own read window: the start byte has arrived,
/// so a pause inside the frame is a slow room, not an idle one.
fn read_full(io: &mut impl Read, buffer: &mut [u8]) -> Result<(), ClientError> {
    let mut filled = 0;
    while filled < buffer.len() {
        match io.read(&mut buffer[filled..]) {
            Ok(0) => return Err(ClientError::Closed),
            Ok(read) => filled += read,
            Err(error) if is_idle(&error) || error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(ClientError::io(error)),
        }
    }
    Ok(())
}

fn is_idle(error: &io::Error) -> bool {
    matches!(error.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut)
}

/// A client frame: always masked (RFC 6455 §5.3).
fn write_frame(stream: &mut impl Write, opcode: u8, payload: &[u8]) -> io::Result<()> {
    let mut frame = Vec::with_capacity(payload.len() + 14);
    frame.push(0x80 | opcode);
    let length = payload.len();
    if length < 126 {
        frame.push(0x80 | length as u8);
    } else if length <= usize::from(u16::MAX) {
        frame.push(0x80 | 126);
        frame.extend_from_slice(&(length as u16).to_be_bytes());
    } else {
        frame.push(0x80 | 127);
        frame.extend_from_slice(&(length as u64).to_be_bytes());
    }
    let mut mask = [0u8; 4];
    getrandom::fill(&mut mask).map_err(|error| io::Error::other(format!("no random bytes: {error}")))?;
    frame.extend_from_slice(&mask);
    frame.extend(payload.iter().enumerate().map(|(index, byte)| byte ^ mask[index % 4]));
    stream.write_all(&frame)
}
