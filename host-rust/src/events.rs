// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
//! Recent host observations with profile-scoped persistence and severity filtering.
use std::{
    collections::VecDeque,
    fs::{File, OpenOptions},
    io::{self, Write},
    path::Path,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

struct Journal {
    level: u8,
    file: Option<File>,
    failed: bool,
    events: VecDeque<(SystemTime, String)>,
}
static JOURNAL: Mutex<Journal> = Mutex::new(Journal {
    level: 2,
    file: None,
    failed: false,
    events: VecDeque::new(),
});
/// Switch destinations at a host-generation boundary, retaining recent history.
pub fn configure(dir: &Path, level: u8, name: &str) {
    let mut j = JOURNAL.lock().unwrap();
    j.level = level;
    j.failed = false;
    j.file = None;
    if !name.is_empty() {
        let mut options = OpenOptions::new();
        options.create(true).append(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(dir.join(name)) {
            Ok(f) => j.file = Some(f),
            Err(_) => j.failed = true,
        }
    }
}
/// Report failed persistence while keeping in-memory diagnostics available.
pub fn file_failed() -> bool {
    JOURNAL.lock().unwrap().failed
}
/// Record an informational host observation.
pub fn record(message: &str, request: Option<u64>) {
    record_at(2, message, request)
}
/// Persist only operator-safe lifecycle messages and numeric request identifiers.
pub fn record_at(level: u8, message: &str, request: Option<u64>) {
    let mut j = JOURNAL.lock().unwrap();
    if level < j.level {
        return;
    }
    let text = match request {
        Some(id) => format!("Request {id} · {message}"),
        None => message.into(),
    };
    let now = SystemTime::now();
    let epoch = now.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    let write_result: io::Result<()> = match j.file.as_mut() {
        Some(f) => writeln!(f, "{epoch} [{level}] {text}"),
        None => Ok(()),
    };
    if write_result.is_err() {
        j.failed = true;
        j.file = None;
    }
    if j.events.len() == 128 {
        j.events.pop_front();
    }
    j.events.push_back((now, text));
}
/// Return recent events newest first, filtering by operator-supplied search text.
pub fn recent(filter: &str) -> Vec<(SystemTime, String)> {
    let filter = filter.to_lowercase();
    JOURNAL
        .lock()
        .unwrap()
        .events
        .iter()
        .rev()
        .filter(|(_, message)| message.to_lowercase().contains(&filter))
        .cloned()
        .collect()
}
