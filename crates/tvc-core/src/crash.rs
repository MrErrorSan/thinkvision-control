//! a marker file around risky monitor operations (capability read, finder snapshot/compare). The engine writes
//! it before the operation and removes it after; a marker still there whose process is no longer running means that
//! process died inside one, so the app starts in safe mode.
//!
//! Each process has its own file in the display's folder, `risky-operation-pid-<pid>.txt`, so a command-line run
//! never reads or clears the open app's. An older `risky-operation.txt` has no owner and counts as left over.
//!
//! There is deliberately no drop guard: a panic unwinding out of the operation is exactly the crash to remember.

use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

const PREFIX: &str = "risky-operation";

/// This process's marker in one display's folder, holding the name of the operation in progress.
#[derive(Clone, Debug)]
pub struct Marker {
    path: PathBuf,
}

/// A marker whose process is no longer running.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeftOver {
    /// The operation it never finished ("capability read", "finder snapshot"…); "" when unreadable.
    pub operation: String,
    path: PathBuf,
}

impl LeftOver {
    pub fn clear(&self) {
        let _ = fs::remove_file(&self.path);
    }
}

impl Marker {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { path: dir.into().join(format!("{PREFIX}-pid-{}.txt", std::process::id())) }
    }

    /// Every marker in `dir` whose process is gone: `is_alive(pid)` answers for the others' pids; this process's
    /// marker is never left over, an older marker without a pid always is.
    pub fn left_over(dir: &Path, is_alive: impl Fn(u32) -> bool) -> Vec<LeftOver> {
        let Ok(entries) = fs::read_dir(dir) else { return Vec::new() };
        entries.flatten().filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            if name != format!("{PREFIX}.txt") {
                let pid: u32 = name.strip_prefix(&format!("{PREFIX}-pid-"))?.strip_suffix(".txt")?.parse().ok()?;
                if pid == std::process::id() || is_alive(pid) {
                    return None;
                }
            }
            let operation = match fs::read_to_string(entry.path()) {
                Ok(text) => text.trim().to_string(),
                Err(e) if e.kind() == ErrorKind::NotFound => return None,
                Err(_) => String::new(),
            };
            Some(LeftOver { operation, path: entry.path() })
        }).collect()
    }

    /// Removes the marker.
    pub fn clear(&self) {
        let _ = fs::remove_file(&self.path);
    }

    /// Writes the marker before `operation`, flushed to disk so even a system crash leaves it behind.
    pub(crate) fn arm(&self, operation: &str) {
        if let Some(dir) = self.path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        if let Ok(mut file) = File::create(&self.path) {
            let _ = file.write_all(operation.as_bytes()).and_then(|()| file.sync_all());
        }
    }

    /// Removes the marker after the operation finished.
    pub(crate) fn disarm(&self) {
        self.clear();
    }
}
