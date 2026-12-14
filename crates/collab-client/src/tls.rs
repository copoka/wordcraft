//! TLS under the cabinet's link: what the cabinet trusts, and the socket the link reads through.
//!
//! The listener's certificate is verified against the roots the cabinet names — a public store in
//! production, the deployment's own CA in a private installation ([`Tls::trusting_pem`]). A dial
//! without a [`Tls`] stays plain, which is what a loopback room behind a terminating proxy needs;
//! a dial with one fails closed: an unverifiable listener is a [`ClientError::Link`], never a
//! socket that quietly fell back to plaintext.
//!
//! The link is native, and so is this module: `ring`'s build script needs a C compiler the browser
//! target does not have. On wasm32 [`Tls`] exists only so the API is the same, and building one is
//! an error — the web path reaches its room through the host bridge instead
//! (`docs/collab/host-bridge.md`).

#[cfg(target_arch = "wasm32")]
use crate::client::ClientError;

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::net::{SocketAddr, TcpStream};
    use std::sync::Arc;

    use rustls::pki_types::{CertificateDer, ServerName};
    use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned};

    use wordcraft_collab_wire::pem;

    use crate::client::ClientError;

    /// The trust anchors a room is verified against.
    #[derive(Clone)]
    pub struct Tls {
        config: Arc<ClientConfig>,
    }

    impl Tls {
        /// Trust the certificates in `certificates` (PEM), and nothing else.
        ///
        /// A file with no certificate is an error: a client with an empty store would refuse every
        /// room, and a caller that meant to pass a CA and passed a path's text should hear it here.
        pub fn trusting_pem(certificates: &str) -> Result<Tls, ClientError> {
            let mut roots = RootCertStore::empty();
            let blocks = pem::blocks(certificates, "CERTIFICATE").map_err(ClientError::Handshake)?;
            if blocks.is_empty() {
                return Err(ClientError::Handshake("the trust file holds no CERTIFICATE block".to_owned()));
            }
            for der in blocks {
                roots
                    .add(CertificateDer::from(der))
                    .map_err(|error| ClientError::Handshake(format!("the certificate is not a trust anchor: {error}")))?;
            }
            let config = ClientConfig::builder_with_provider(provider())
                .with_safe_default_protocol_versions()
                .map_err(|error| ClientError::Handshake(error.to_string()))?
                .with_root_certificates(roots)
                .with_no_client_auth();
            Ok(Tls { config: Arc::new(config) })
        }

        /// Verify `socket` presents a certificate these roots sign for `addr`.
        pub(crate) fn connect(&self, addr: SocketAddr, socket: TcpStream) -> Result<StreamOwned<ClientConnection, TcpStream>, ClientError> {
            let name = ServerName::try_from(addr.ip().to_string())
                .map_err(|error| ClientError::Handshake(format!("the room's address is not a name: {error}")))?;
            let connection = ClientConnection::new(Arc::clone(&self.config), name).map_err(|error| ClientError::Handshake(error.to_string()))?;
            Ok(StreamOwned::new(connection, socket))
        }
    }

    impl std::fmt::Debug for Tls {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.debug_struct("Tls").finish_non_exhaustive()
        }
    }

    /// The crypto provider both halves name explicitly, so a build does not pick one by feature
    /// graph.
    fn provider() -> Arc<rustls::crypto::CryptoProvider> {
        Arc::new(rustls::crypto::ring::default_provider())
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use native::Tls;

/// On wasm32 there is no socket to layer: the type exists to keep [`Endpoint`](crate::Endpoint)'s
/// `with_tls` signature the same, and hands back an error rather than a dial that silently ignores
/// the trust it was given.
#[cfg(target_arch = "wasm32")]
#[derive(Clone, Debug)]
pub struct Tls(());

#[cfg(target_arch = "wasm32")]
impl Tls {
    /// Always an error: the browser reaches its room through the host bridge.
    pub fn trusting_pem(_certificates: &str) -> Result<Tls, ClientError> {
        Err(ClientError::Link("TLS is native-only: the browser path dials through its host bridge".to_owned()))
    }
}
