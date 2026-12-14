//! TLS in front of the listener: the certificate and key a room presents, and the socket wrapper
//! every accepted connection is handled through.
//!
//! The listener speaks TLS on the same port as its plain endpoints — there is no second listener to
//! keep in step. What a deployment hands over is two PEM files ([`TlsFiles`]); the key is read once
//! at startup and never logged. A certificate removed mid-run does not change a running room, and a
//! failed handshake closes the socket before any frame is read, so an unauthenticated peer never
//! reaches the join.
//!
//! The client half (what trust anchors the cabinet presents) is the client crate's, because the
//! listener has no opinion about who dials it.

use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::{ServerConfig, ServerConnection, StreamOwned};

use wordcraft_collab_wire::pem;

/// The certificate chain and the key file a room presents.
#[derive(Clone, Debug)]
pub struct TlsFiles {
    /// The PEM chain, leaf first.
    pub cert: PathBuf,
    /// The PEM private key (PKCS#8).
    pub key: PathBuf,
}

/// One accepted connection: a plain socket, or a socket with a finished-or-in-progress TLS layer.
pub(crate) enum Stream {
    Plain(TcpStream),
    Tls(Box<StreamOwned<ServerConnection, TcpStream>>, TcpStream),
}

/// The crypto provider and protocol versions a room uses. Both halves name `ring` explicitly, so a
/// build does not pick a provider by what happens to be in the feature graph.
pub(crate) fn provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

/// The server configuration `files` describe. A missing or unreadable file is an error, never a
/// silent fall-back to a plain listener: a deployment that meant to serve TLS must not serve
/// plaintext because a path was wrong.
pub fn server_config(files: &TlsFiles) -> io::Result<Arc<ServerConfig>> {
    let chain =
        std::fs::read(&files.cert).map_err(|error| io::Error::other(format!("cannot read the certificate {}: {error}", files.cert.display())))?;
    let key = std::fs::read(&files.key).map_err(|error| io::Error::other(format!("cannot read the key {}: {error}", files.key.display())))?;
    let chain = String::from_utf8(chain).map_err(|_| io::Error::other("the certificate file is not UTF-8 PEM"))?;
    let key = String::from_utf8(key).map_err(|_| io::Error::other("the key file is not UTF-8 PEM"))?;
    from_pem(&chain, &key).map_err(io::Error::other)
}

/// The configuration from certificate and key PEM text — what a test builds without a file.
pub fn from_pem(cert: &str, key: &str) -> Result<Arc<ServerConfig>, String> {
    let chain: Vec<CertificateDer<'static>> = pem::blocks(cert, "CERTIFICATE")?.into_iter().map(CertificateDer::from).collect();
    if chain.is_empty() {
        return Err("the certificate file holds no CERTIFICATE block".to_owned());
    }
    let key = pem::blocks(key, "PRIVATE KEY")?.into_iter().next().map(|der| PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(der)));
    let Some(key) = key else {
        return Err("the key file holds no PRIVATE KEY block (a PKCS#8 key is expected)".to_owned());
    };
    let config = ServerConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()
        .map_err(|error| error.to_string())?
        .with_no_client_auth()
        .with_single_cert(chain, key)
        .map_err(|error| error.to_string())?;
    Ok(Arc::new(config))
}

/// Wrap `socket` in a TLS layer under `config`. The handshake itself runs on the first read or
/// write, inside the connection handler's own timeouts.
pub(crate) fn accept(socket: TcpStream, config: &Arc<ServerConfig>) -> io::Result<Stream> {
    let connection = ServerConnection::new(Arc::clone(config)).map_err(|error| io::Error::other(error.to_string()))?;
    let timeouts = socket.try_clone()?;
    Ok(Stream::Tls(Box::new(StreamOwned::new(connection, socket)), timeouts))
}

impl Stream {
    /// Set both socket timeouts; for TLS they belong to the socket under the layer, which the same
    /// socket's duplicate carries.
    pub(crate) fn timeouts(&self, read: Option<Duration>, write: Option<Duration>) -> io::Result<()> {
        let socket = match self {
            Stream::Plain(socket) => socket,
            Stream::Tls(_, socket) => socket,
        };
        socket.set_read_timeout(read)?;
        socket.set_write_timeout(write)
    }
}

impl Read for Stream {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        match self {
            Stream::Plain(socket) => socket.read(buffer),
            Stream::Tls(stream, _) => stream.read(buffer),
        }
    }
}

impl Write for Stream {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        match self {
            Stream::Plain(socket) => socket.write(buffer),
            Stream::Tls(stream, _) => stream.write(buffer),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Stream::Plain(socket) => socket.flush(),
            Stream::Tls(stream, _) => stream.flush(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::from_pem;

    #[test]
    fn a_certificate_without_a_key_is_not_a_configuration() {
        let error = from_pem("-----BEGIN CERTIFICATE-----\naGVsbG8=\n-----END CERTIFICATE-----\n", "").expect_err("no key");
        assert!(error.contains("PRIVATE KEY"), "the error names what is missing: {error}");
    }
}
