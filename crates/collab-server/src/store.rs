//! A journal on disk behind [`craft_live_relay::Journal`].
//!
//! One record is a little-endian `u32` length, the encoded envelope, and the first eight bytes of
//! its SHA-256. The relay appends an envelope before it acknowledges the sequence, so a record that
//! is not whole was never acknowledged and is dropped at open; a whole record whose checksum does
//! not match is refused, never skipped. The file is truncated to the last whole record before a new
//! append, so a torn tail can never swallow the next one.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use craft_live_relay::Journal;
use sha2::{Digest, Sha256};

const CHECK: usize = 8;
const HEADER: usize = 4;

/// An append-only journal for one room.
pub struct FileJournal {
    path: PathBuf,
    file: Mutex<File>,
    records: AtomicU64,
    bytes: AtomicU64,
}

impl FileJournal {
    /// Open (or create) the journal at `path`. A torn tail is dropped and the file truncated.
    pub fn open(path: impl Into<PathBuf>) -> Result<FileJournal, String> {
        let path = path.into();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
        }
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        let mut raw = Vec::new();
        file.read_to_end(&mut raw).map_err(|error| format!("{}: {error}", path.display()))?;
        let scan = scan(&raw)?;
        if scan.valid != raw.len() {
            file.set_len(scan.valid as u64).map_err(|error| format!("{}: {error}", path.display()))?;
        }
        file.seek(SeekFrom::End(0)).map_err(|error| format!("{}: {error}", path.display()))?;
        Ok(FileJournal { path, file: Mutex::new(file), records: AtomicU64::new(scan.records.len() as u64), bytes: AtomicU64::new(scan.valid as u64) })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Whole records read from the file so far.
    pub fn records(&self) -> u64 {
        self.records.load(Ordering::Relaxed)
    }

    /// Durable bytes in the file.
    pub fn bytes(&self) -> u64 {
        self.bytes.load(Ordering::Relaxed)
    }
}

impl Journal for FileJournal {
    fn read_all(&self) -> Result<Vec<Vec<u8>>, String> {
        let mut file = self.file.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        file.seek(SeekFrom::Start(0)).map_err(|error| error.to_string())?;
        let mut raw = Vec::new();
        file.read_to_end(&mut raw).map_err(|error| error.to_string())?;
        Ok(scan(&raw)?.records)
    }

    fn append(&self, entry: &[u8]) -> Result<(), String> {
        let mut file = self.file.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        file.seek(SeekFrom::End(0)).map_err(|error| error.to_string())?;
        let mut record = Vec::with_capacity(HEADER + entry.len() + CHECK);
        let length = u32::try_from(entry.len()).map_err(|_| "the record is larger than a journal entry".to_owned())?;
        record.extend_from_slice(&length.to_le_bytes());
        record.extend_from_slice(entry);
        record.extend_from_slice(&check(entry));
        file.write_all(&record).map_err(|error| error.to_string())?;
        file.sync_data().map_err(|error| error.to_string())?;
        self.records.fetch_add(1, Ordering::Relaxed);
        self.bytes.fetch_add(record.len() as u64, Ordering::Relaxed);
        Ok(())
    }
}

struct Scan {
    records: Vec<Vec<u8>>,
    valid: usize,
}

/// Every whole record up to the first torn one. A complete record with a wrong checksum is a
/// refusal: skipping it would silently drop an acknowledged sequence position.
fn scan(raw: &[u8]) -> Result<Scan, String> {
    let mut records = Vec::new();
    let mut at = 0;
    while at < raw.len() {
        if raw.len() - at < HEADER {
            break;
        }
        let mut length = [0u8; 4];
        length.copy_from_slice(&raw[at..at + HEADER]);
        let length = u32::from_le_bytes(length) as usize;
        let end = at + HEADER + length + CHECK;
        if end > raw.len() {
            break;
        }
        let payload = &raw[at + HEADER..at + HEADER + length];
        if raw[at + HEADER + length..end] != check(payload) {
            return Err(format!("the journal record at byte {at} does not match its checksum"));
        }
        records.push(payload.to_vec());
        at = end;
    }
    Ok(Scan { records, valid: at })
}

fn check(payload: &[u8]) -> [u8; CHECK] {
    let digest = Sha256::digest(payload);
    let mut out = [0u8; CHECK];
    out.copy_from_slice(&digest[..CHECK]);
    out
}
