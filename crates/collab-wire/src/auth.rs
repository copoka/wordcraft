//! HS256 verification for the room handshake. The cabinet issues the ticket; the relay only checks
//! it, and neither a token nor a payload ever reaches a log.

use std::fmt;

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use craft_live::Role;
use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

/// The application a ticket must name.
pub const APP: &str = "wordcraft";

/// The audiences a cabinet ticket may carry.
pub const AUDIENCES: [&str; 2] = ["collab", "wordcraft"];

/// A verified ticket, in the relay's vocabulary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Claims {
    pub sub: String,
    pub doc: String,
    pub role: Role,
    pub sid: String,
    pub exp: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuthError {
    pub code: &'static str,
    pub message: &'static str,
}

impl AuthError {
    fn new(code: &'static str, message: &'static str) -> Self {
        AuthError { code, message }
    }
}

impl fmt::Display for AuthError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for AuthError {}

#[derive(Serialize, Deserialize)]
struct RawClaims {
    sub: String,
    doc: String,
    role: String,
    sid: String,
    exp: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    aud: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    app: Option<String>,
}

#[derive(Deserialize)]
struct Header {
    alg: String,
}

#[derive(Serialize)]
struct RawHeader<'a> {
    alg: &'a str,
    typ: &'a str,
}

/// Verify `token` against `secret`, `document` and the host clock in seconds since the epoch.
///
/// A ticket with neither `app` nor `aud` is refused: an unaddressed token would be accepted by
/// every room of every application that shares a secret.
pub fn verify(token: &str, secret: &[u8], now: u64, document: &str) -> Result<Claims, AuthError> {
    let mut parts = token.split('.');
    let (Some(header_part), Some(payload), Some(signature), None) = (parts.next(), parts.next(), parts.next(), parts.next()) else {
        return Err(AuthError::new("malformed", "a token has three dot-separated parts"));
    };
    let header: Header = decode(header_part, "the token header is not base64 JSON")?;
    if header.alg != "HS256" {
        return Err(AuthError::new("algorithm", "only HS256 tokens are accepted"));
    }
    let signature = URL_SAFE_NO_PAD.decode(signature).map_err(|_| AuthError::new("malformed", "the token signature is not base64url"))?;
    let claims: RawClaims = decode(payload, "the token payload is not base64 JSON")?;
    let mut mac = Hmac::<Sha256>::new_from_slice(secret).map_err(|_| AuthError::new("secret", "the relay secret is unusable"))?;
    mac.update(format!("{header_part}.{payload}").as_bytes());
    mac.verify_slice(&signature).map_err(|_| AuthError::new("signature", "the token signature does not verify"))?;
    if claims.exp <= now {
        return Err(AuthError::new("expired", "the token has expired"));
    }
    if let Some(app) = &claims.app
        && app != APP
    {
        return Err(AuthError::new("wrong_app", "the token is for another application"));
    }
    if let Some(aud) = &claims.aud
        && !AUDIENCES.contains(&aud.as_str())
    {
        return Err(AuthError::new("wrong_audience", "the token names no live audience"));
    }
    if claims.app.is_none() && claims.aud.is_none() {
        return Err(AuthError::new("unaddressed", "the token names neither an app nor an audience"));
    }
    if claims.doc != document {
        return Err(AuthError::new("wrong_doc", "the token is for another document"));
    }
    if claims.sub.trim().is_empty() {
        return Err(AuthError::new("subject", "the token has no subject"));
    }
    let role = match claims.role.as_str() {
        "edit" => Role::Edit,
        "comment" => Role::Comment,
        "view" => Role::View,
        _ => return Err(AuthError::new("role", "the token names no known role")),
    };
    Ok(Claims { sub: claims.sub, doc: claims.doc, role, sid: claims.sid, exp: claims.exp })
}

/// The document a token claims, read without checking the signature. A listener that serves more
/// than one room uses it to pick the room before it verifies; [`verify`] still has to accept the
/// token against that document, so the choice never widens what the token may reach.
pub fn document_of(token: &str) -> Option<String> {
    #[derive(Deserialize)]
    struct Doc {
        doc: String,
    }
    let payload = token.split('.').nth(1)?;
    let bytes = URL_SAFE_NO_PAD.decode(payload).ok()?;
    serde_json::from_slice::<Doc>(&bytes).ok().map(|raw| raw.doc)
}

/// Sign claims for a host or a test; real issuance stays with the cabinet.
pub fn sign(claims: &Claims, secret: &[u8]) -> Result<String, AuthError> {
    let header = serde_json::to_vec(&RawHeader { alg: "HS256", typ: "JWT" }).map_err(|_| AuthError::new("encode", "the header does not encode"))?;
    let raw = RawClaims {
        sub: claims.sub.clone(),
        doc: claims.doc.clone(),
        role: role_name(claims.role).to_owned(),
        sid: claims.sid.clone(),
        exp: claims.exp,
        aud: Some(AUDIENCES[0].to_owned()),
        app: Some(APP.to_owned()),
    };
    let payload = serde_json::to_vec(&raw).map_err(|_| AuthError::new("encode", "the payload does not encode"))?;
    let (header, payload) = (URL_SAFE_NO_PAD.encode(header), URL_SAFE_NO_PAD.encode(payload));
    let mut mac = Hmac::<Sha256>::new_from_slice(secret).map_err(|_| AuthError::new("secret", "the relay secret is unusable"))?;
    mac.update(format!("{header}.{payload}").as_bytes());
    Ok(format!("{header}.{payload}.{}", URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes())))
}

fn role_name(role: Role) -> &'static str {
    match role {
        Role::Edit => "edit",
        Role::Comment => "comment",
        Role::View => "view",
    }
}

fn decode<T: for<'de> Deserialize<'de>>(part: &str, message: &'static str) -> Result<T, AuthError> {
    let bytes = URL_SAFE_NO_PAD.decode(part).map_err(|_| AuthError::new("malformed", message))?;
    serde_json::from_slice(&bytes).map_err(|_| AuthError::new("malformed", message))
}
