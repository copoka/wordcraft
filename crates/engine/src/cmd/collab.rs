//! Real-time collaboration settings (`collab.*`).
//!
//! The engine records the feature flag and the server address; the live session belongs to the
//! front end, which opens it through the adapter seam (`docs/collab/adapter-increment.md`). While
//! `prefs.collab.enabled` is false — the default — a single-user session makes no calls and shows
//! no panel, exactly as before the feature existed (TASK.md §1).

use serde_json::{Value, json};

use crate::{CmdError, CmdResult, CommandSpec, Session};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("collab.enable", "Collaborate", "Review › Collaborate", enable).params(r#"{"server"?: string}"#),
        CommandSpec::new("collab.disable", "Stop Collaborating", "Review › Collaborate", disable),
        CommandSpec::new("collab.status", "Collaboration Status", "Review › Collaborate", status).pure(),
    ]
}

fn valid_server(server: &str) -> bool {
    (server.starts_with("ws://") || server.starts_with("wss://")) && !server.contains(char::is_whitespace)
}

fn enable(s: &mut Session, v: &Value) -> CmdResult {
    if let Some(server) = v.get("server").and_then(Value::as_str) {
        if !valid_server(server) {
            return Err(CmdError::Params("`server` must be a ws:// or wss:// URL".into()));
        }
        s.prefs.collab.server = server.to_string();
    }
    s.prefs.collab.enabled = true;
    s.status = "Collaboration enabled".into();
    Ok(json!({"enabled": true, "server": s.prefs.collab.server}))
}

fn disable(s: &mut Session, _v: &Value) -> CmdResult {
    s.prefs.collab.enabled = false;
    s.status = "Collaboration off".into();
    Ok(json!({"enabled": false, "server": s.prefs.collab.server}))
}

fn status(s: &mut Session, _v: &Value) -> CmdResult {
    Ok(json!({
        "enabled": s.prefs.collab.enabled,
        "server": s.prefs.collab.server,
        "author": s.author,
        // The engine only carries the switch; a session is opened by the front end that has a
        // transport (the desktop's, the cabinet's, or the in-process relay of a test).
        "session": "front end",
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use wordcraft_doc::Document;

    fn session() -> Session {
        Session::new(Document::new())
    }

    #[test]
    fn collaboration_is_off_by_default() {
        let mut s = session();
        let result = status(&mut s, &Value::Null).expect("status");
        assert_eq!(result["enabled"], false);
        assert_eq!(result["server"], "");
    }

    #[test]
    fn enabling_records_the_server() {
        let mut s = session();
        let result = enable(&mut s, &json!({"server": "wss://collab.example/ws"})).expect("enable");
        assert_eq!(result["enabled"], true);
        assert_eq!(s.prefs.collab.server, "wss://collab.example/ws");
        assert!(s.prefs.collab.enabled);
    }

    #[test]
    fn enabling_without_a_server_keeps_the_flag_and_the_address() {
        let mut s = session();
        enable(&mut s, &json!({"server": "ws://127.0.0.1:8087/ws"})).expect("enable");
        disable(&mut s, &Value::Null).expect("disable");
        enable(&mut s, &Value::Null).expect("enable again");
        assert!(s.prefs.collab.enabled);
        assert_eq!(s.prefs.collab.server, "ws://127.0.0.1:8087/ws");
    }

    #[test]
    fn a_bad_server_is_refused() {
        let mut s = session();
        let err = enable(&mut s, &json!({"server": "http://collab.example"})).expect_err("http is not a socket URL");
        assert!(matches!(err, CmdError::Params(_)));
        assert!(!s.prefs.collab.enabled, "a refused command leaves the flag alone");
    }

    #[test]
    fn disabling_keeps_the_address() {
        let mut s = session();
        enable(&mut s, &json!({"server": "ws://127.0.0.1:9999/ws"})).expect("enable");
        let result = disable(&mut s, &Value::Null).expect("disable");
        assert_eq!(result["enabled"], false);
        assert_eq!(s.prefs.collab.server, "ws://127.0.0.1:9999/ws");
    }
}
