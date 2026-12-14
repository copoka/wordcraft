//! The entries a replica holds, in the room's sequence order.
//!
//! The room numbers every accepted operation with a durable sequence; a replica applies them in
//! that order and names its own position with the last one it applied. The journal keeps both, so a
//! reconnect can ask for exactly what is missing and a repeated entry (the join tail and a live
//! broadcast can both carry it) counts once.

use std::fmt;

use wordcraft_collab_wire::frame::EntryView;

/// The entries this replica applied, oldest first, and the sequence it stands at.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Journal {
    entries: Vec<EntryView>,
    version: u64,
}

impl Journal {
    /// A journal standing at `version` with the entries it was given.
    pub fn new(entries: Vec<EntryView>, version: u64) -> Journal {
        Journal { entries, version }
    }

    /// The last sequence this replica applied; `0` is the document as it was joined from.
    ///
    pub fn version(&self) -> u64 {
        self.version
    }

    /// Every entry held, oldest first.
    pub fn entries(&self) -> &[EntryView] {
        &self.entries
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The journal a join answer settles: the tail in order, ending at the room's `version`.
    ///
    /// A fresh join answers the whole journal, whose first entry is `1`; a resume answers only what
    /// the replica missed, whose first entry follows the sequence it asked from. Either way the
    /// entries are contiguous and the last one is the room's sequence; an empty tail is a replica
    /// already at it, and the journal stands at `version` with nothing to apply.
    pub fn settled(entries: Vec<EntryView>, version: u64) -> Result<Journal, Gap> {
        let Some(first) = entries.first() else {
            return Ok(Journal::new(Vec::new(), version));
        };
        let mut held = first.sequence.saturating_sub(1);
        for entry in &entries {
            if entry.sequence != held.saturating_add(1) {
                return Err(Gap { held, arrived: entry.sequence });
            }
            held = entry.sequence;
        }
        if held != version {
            return Err(Gap { held, arrived: version });
        }
        Ok(Journal::new(entries, version))
    }

    /// Append `entry` in order.
    ///
    /// An entry this replica already applied is ignored; one that skips a sequence is a [`Gap`]
    /// and the journal is left exactly as it was, so the caller resumes from the room's journal
    /// instead of applying an incomplete tail.
    pub fn push(&mut self, entry: EntryView) -> Result<(), Gap> {
        if entry.sequence <= self.version {
            return Ok(());
        }
        if entry.sequence != self.version.saturating_add(1) {
            return Err(Gap { held: self.version, arrived: entry.sequence });
        }
        self.version = entry.sequence;
        self.entries.push(entry);
        Ok(())
    }

    /// The entries after `since`, oldest first: the tail a resume point asks for.
    pub fn after(&self, since: u64) -> Vec<EntryView> {
        self.entries.iter().filter(|entry| entry.sequence > since).cloned().collect()
    }
}

/// An entry — or the room's own sequence — arrived ahead of the one this replica expected: the
/// tail in between is missing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gap {
    /// The sequence the replica stands at.
    pub held: u64,
    /// The sequence that arrived.
    pub arrived: u64,
}

impl fmt::Display for Gap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the replica holds {} and entry {} arrived: the tail in between is missing", self.held, self.arrived)
    }
}

impl std::error::Error for Gap {}

#[cfg(test)]
mod tests {
    use super::{Gap, Journal};
    use wordcraft_collab_wire::frame::{EntryView, WireBody};

    fn entry(sequence: u64) -> EntryView {
        EntryView { sequence, body: WireBody::Frame { payload: String::new() } }
    }

    #[test]
    fn entries_apply_in_order_and_a_repeat_counts_once() {
        let mut journal = Journal::default();
        assert_eq!(journal.push(entry(1)), Ok(()));
        assert_eq!(journal.push(entry(1)), Ok(()));
        assert_eq!(journal.push(entry(2)), Ok(()));
        assert_eq!(journal.version(), 2);
        assert_eq!(journal.entries().len(), 2);
        assert_eq!(journal.after(1).iter().map(|entry| entry.sequence).collect::<Vec<_>>(), vec![2]);
    }

    #[test]
    fn a_resume_tail_starts_where_the_replica_asked_from() {
        let journal = Journal::settled(vec![entry(2), entry(3)], 3).expect("a resume tail");
        assert_eq!(journal.version(), 3);
        assert_eq!(journal.after(1).iter().map(|entry| entry.sequence).collect::<Vec<_>>(), vec![2, 3]);
        assert_eq!(Journal::settled(Vec::new(), 3).expect("nothing missed").version(), 3);
        assert_eq!(Journal::settled(vec![entry(1), entry(3)], 3), Err(Gap { held: 1, arrived: 3 }));
        assert_eq!(Journal::settled(vec![entry(1), entry(2)], 3), Err(Gap { held: 2, arrived: 3 }));
    }

    #[test]
    fn a_skipped_sequence_is_a_gap_and_changes_nothing() {
        let mut journal = Journal::new(vec![entry(1)], 1);
        assert_eq!(journal.push(entry(3)), Err(Gap { held: 1, arrived: 3 }));
        assert_eq!(journal.version(), 1);
        assert_eq!(journal.entries().len(), 1);
    }
}
