//! The operating surface: the listener's counters and the room map's state, without a document
//! byte. Neither answer carries a ticket, a payload or an actor name.

use std::fmt::Write;
use std::sync::atomic::{AtomicU64, Ordering};

/// What one listener has done since it started.
#[derive(Debug, Default)]
pub struct Counters {
    pub active: AtomicU64,
    pub total: AtomicU64,
    pub refused: AtomicU64,
    pub upgrades: AtomicU64,
    pub frames_in: AtomicU64,
    pub frames_out: AtomicU64,
    pub auth_failures: AtomicU64,
    pub bytes_in: AtomicU64,
    /// Submissions the relay refused (a lock, a role, a view).
    pub submit_failures: AtomicU64,
    /// Accepted submissions the journal refused to keep.
    pub journal_failures: AtomicU64,
    /// Frames a peer's outbox could not take.
    pub dropped_frames: AtomicU64,
}

/// The room map's state a health answer reports.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Status {
    pub rooms: usize,
    pub peers: usize,
    pub records: u64,
    pub bytes: u64,
    pub uptime_ms: u64,
}

/// `/healthz`: one line of JSON and no room contents.
pub fn health_json(status: &Status) -> String {
    format!(
        "{{\"status\":\"ok\",\"rooms\":{},\"peers\":{},\"journalRecords\":{},\"journalBytes\":{},\"uptimeMs\":{}}}\n",
        status.rooms, status.peers, status.records, status.bytes, status.uptime_ms
    )
}

/// `/metrics`: the Prometheus text format, one line per counter.
pub fn metrics_text(status: &Status, counters: &Counters) -> String {
    let mut out = String::new();
    for (name, help, value) in [
        ("wordcraft_collab_rooms", "Rooms the listener serves.", status.rooms as u64),
        ("wordcraft_collab_peers", "Authenticated sockets in every room.", status.peers as u64),
        ("wordcraft_collab_journal_records", "Whole records in the rooms' journals.", status.records),
        ("wordcraft_collab_journal_bytes", "Durable bytes in the rooms' journals.", status.bytes),
        ("wordcraft_collab_uptime_ms", "Time since the listener started, in milliseconds.", status.uptime_ms),
    ] {
        let _ = writeln!(out, "# HELP {name} {help}");
        let _ = writeln!(out, "# TYPE {name} gauge");
        let _ = writeln!(out, "{name} {value}");
    }
    for (name, help, counter) in [
        ("wordcraft_collab_connections_active", "Sockets the listener serves right now.", &counters.active),
        ("wordcraft_collab_connections_total", "Sockets the listener accepted.", &counters.total),
        ("wordcraft_collab_connections_refused_total", "Sockets refused by the room or connection limit.", &counters.refused),
        ("wordcraft_collab_upgrades_total", "WebSocket upgrades completed.", &counters.upgrades),
        ("wordcraft_collab_frames_in_total", "Client frames dispatched to a room.", &counters.frames_in),
        ("wordcraft_collab_frames_out_total", "Room frames written to a socket.", &counters.frames_out),
        ("wordcraft_collab_auth_failures_total", "Joins refused by the authenticator.", &counters.auth_failures),
        ("wordcraft_collab_bytes_in_total", "Client frame payload bytes read.", &counters.bytes_in),
        ("wordcraft_collab_submit_failures_total", "Submissions the relay refused.", &counters.submit_failures),
        ("wordcraft_collab_journal_failures_total", "Accepted submissions the journal refused.", &counters.journal_failures),
        ("wordcraft_collab_dropped_frames_total", "Frames a peer's outbox could not take.", &counters.dropped_frames),
    ] {
        let _ = writeln!(out, "# HELP {name} {help}");
        let _ = writeln!(out, "# TYPE {name} counter");
        let _ = writeln!(out, "{name} {}", counter.load(Ordering::Relaxed));
    }
    out
}
