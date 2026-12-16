//! Zero-leftover temporary workspace management (NFR-3).
//!
//! [`TempWorkspace`] owns a scratch directory that is removed on drop,
//! on explicit [`TempWorkspace::finish`], on cancellation, and on error
//! unwinding. [`sweep_stale`] additionally removes `drdoc-*` directories
//! left behind by a process that died before cleanup could run.

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::error::{DrDocError, Result};

/// An owned scratch directory, deleted automatically when dropped.
pub struct TempWorkspace {
    inner: tempfile::TempDir,
}

impl TempWorkspace {
    /// Create a fresh `drdoc-*` directory in the system temp folder.
    pub fn create() -> Result<Self> {
        let inner = tempfile::Builder::new()
            .prefix("drdoc-")
            .tempdir()
            .map_err(|e| DrDocError::Io(format!("cannot create temporary workspace: {e}")))?;
        Ok(Self { inner })
    }

    /// The workspace directory path.
    pub fn path(&self) -> &Path {
        self.inner.path()
    }

    /// Create a file path inside the workspace (parent always exists).
    pub fn file(&self, name: &str) -> PathBuf {
        self.inner.path().join(name)
    }

    /// Explicitly delete the workspace now. Dropping without calling this
    /// also deletes it.
    pub fn finish(self) -> Result<()> {
        self.inner
            .close()
            .map_err(|e| DrDocError::Io(format!("cannot clean temporary workspace: {e}")))
    }
}

/// Remove `drdoc-*` temp directories older than `max_age`.
///
/// Intended to run once at CLI/desktop startup so a crashed previous run
/// cannot leave orphaned scratch behind forever. Returns how many
/// directories were removed. Best-effort: entries that cannot be read or
/// removed are skipped.
pub fn sweep_stale(max_age: Duration) -> usize {
    let root = std::env::temp_dir();
    let mut removed = 0usize;
    let Ok(entries) = std::fs::read_dir(&root) else {
        return 0;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if !name.starts_with("drdoc-") {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_dir() {
            continue;
        }
        let Ok(modified) = meta.modified() else {
            continue;
        };
        if modified.elapsed().unwrap_or_default() >= max_age
            && std::fs::remove_dir_all(entry.path()).is_ok()
        {
            removed += 1;
        }
    }
    removed
}

/// [`sweep_stale`] with the default 24-hour age threshold.
pub fn sweep_stale_default() -> usize {
    sweep_stale(Duration::from_secs(24 * 60 * 60))
}
