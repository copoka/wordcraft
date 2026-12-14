//! `wordcraft-collab-server`: the authoritative live room behind a WebSocket listener.
//!
//! ```text
//! COLLAB_BIND=127.0.0.1:8087 \
//! COLLAB_JWT_SECRET=dev-secret \
//! COLLAB_DATA_DIR=collab-data \
//! wordcraft-collab-server
//! ```
//!
//! Endpoints: `GET /healthz`, `GET /metrics`, `GET /ws` (WebSocket, ticket in the first frame).
//! Tickets are HS256 and name the application, the document and the role; the key is read once
//! and never logged. Every accepted body is durable in the room's journal before its sequence is
//! acknowledged, so a restart replays the same tail.

use std::process::ExitCode;
use std::sync::Arc;

use wordcraft_collab_server::{AppState, Config, server};

fn main() -> ExitCode {
    let config = match Config::from_env() {
        Ok(config) => config,
        Err(message) => {
            eprintln!("wordcraft-collab-server: {message}");
            return ExitCode::from(2);
        }
    };
    let bind = config.bind.clone();
    let listener = match std::net::TcpListener::bind(&bind) {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("wordcraft-collab-server: cannot bind {bind}: {error}");
            return ExitCode::from(2);
        }
    };
    eprintln!("wordcraft-collab-server: listening on {bind}");
    match server::serve(Arc::new(AppState::new(config)), listener) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("wordcraft-collab-server: stopped: {error}");
            ExitCode::FAILURE
        }
    }
}
