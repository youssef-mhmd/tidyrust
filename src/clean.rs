//! Deletes build folders. This is the only module that deletes anything.
use crate::find::is_cargo_target;
use crate::measure::{incremental_dir, locks, profile_dirs};
use rayon::prelude::*;
use std::fmt;
use std::fs::{self, File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mode {
    /// The whole build folder.
    Everything,
    /// Only the incremental caches, so compiled dependencies stay.
    Incremental,
}

/// Why nothing was deleted.
#[derive(Debug)]
pub enum CleanError {
    NotCargo,
    Building,
    Io(io::Error),
}

impl fmt::Display for CleanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CleanError::NotCargo => write!(f, "skipped: not a Cargo build folder"),
            CleanError::Building => write!(f, "skipped: Cargo is building here right now"),
            CleanError::Io(e) => write!(f, "skipped: {e}"),
        }
    }
}

impl std::error::Error for CleanError {}

#[derive(Debug, Default)]
pub struct Report {
    pub freed: u64,
    /// What could not be deleted, and why. Usually an app that is still running.
    pub failed: Vec<(PathBuf, String)>,
}

impl Report {
    pub fn add(&mut self, more: Report) {
        self.freed += more.freed;
        self.failed.extend(more.failed);
    }

    fn plus(mut self, more: Report) -> Report {
        self.add(more);
        self
    }

    fn failure(path: &Path, error: &io::Error) -> Report {
        Report {
            freed: 0,
            failed: vec![(path.to_path_buf(), error.to_string())],
        }
    }
}

/// Cleans one build folder, adding the bytes it frees to `progress` as it goes.
///
/// Files that cannot be deleted are reported and the rest still goes.
pub fn clean(target: &Path, mode: Mode, progress: &AtomicU64) -> Result<Report, CleanError> {
    if !is_cargo_target(target) {
        return Err(CleanError::NotCargo);
    }
    let profiles = profile_dirs(target);
    let lock_files: Vec<PathBuf> = profiles.iter().flat_map(|p| locks(p)).collect();
    // Held while deleting, so a build that starts meanwhile waits instead of breaking.
    let held = hold(&lock_files)?;

    if mode == Mode::Incremental {
        let mut report = Report::default();
        for cache in profiles.iter().map(|p| incremental_dir(p)) {
            if fs::symlink_metadata(&cache).is_ok_and(|m| m.is_dir()) {
                report.add(remove_dir(&cache, &[], progress));
            }
        }
        return Ok(report);
    }

    // The tag goes last: if anything is left over, the folder can still be recognised as
    // Cargo's and cleaned again.
    let tag = target.join("CACHEDIR.TAG");
    let mut keep = lock_files;
    keep.push(tag.clone());
    let mut report = remove_contents(target, &keep, progress);
    drop(held);
    if report.failed.is_empty() {
        report.add(remove_contents(
            target,
            std::slice::from_ref(&tag),
            progress,
        ));
    }
    if report.failed.is_empty() {
        report.add(remove_dir(target, &[], progress));
    }
    Ok(report)
}

fn hold(lock_files: &[PathBuf]) -> Result<Vec<File>, CleanError> {
    lock_files
        .iter()
        .map(|path| {
            let file = File::options()
                .read(true)
                .write(true)
                .open(path)
                .map_err(CleanError::Io)?;
            match file.try_lock() {
                Ok(()) => Ok(file),
                Err(TryLockError::WouldBlock) => Err(CleanError::Building),
                Err(TryLockError::Error(e)) => Err(CleanError::Io(e)),
            }
        })
        .collect()
}

/// Deletes a folder and what is in it, except for `keep` and the folders leading there.
fn remove_dir(dir: &Path, keep: &[PathBuf], progress: &AtomicU64) -> Report {
    let report = remove_contents(dir, keep, progress);
    if !report.failed.is_empty() || keep.iter().any(|k| k.starts_with(dir)) {
        return report;
    }
    match fs::remove_dir(dir) {
        Ok(()) => report,
        Err(e) => report.plus(Report::failure(dir, &e)),
    }
}

fn remove_contents(dir: &Path, keep: &[PathBuf], progress: &AtomicU64) -> Report {
    let entries: Vec<fs::DirEntry> = match fs::read_dir(dir).and_then(Iterator::collect) {
        Ok(entries) => entries,
        Err(e) => return Report::failure(dir, &e),
    };
    entries
        .par_iter()
        .map(|entry| {
            let path = entry.path();
            if keep.contains(&path) {
                return Report::default();
            }
            // Describes a link itself, never what it points to.
            let meta = match entry.metadata() {
                Ok(meta) => meta,
                Err(e) => return Report::failure(&path, &e),
            };
            if meta.is_dir() {
                return remove_dir(&path, keep, progress);
            }
            let (freed, removed) = if meta.is_symlink() {
                // Windows removes links to folders the way it removes folders.
                (0, fs::remove_file(&path).or_else(|_| fs::remove_dir(&path)))
            } else {
                (meta.len(), fs::remove_file(&path))
            };
            match removed {
                Ok(()) => {
                    progress.fetch_add(freed, Ordering::Relaxed);
                    Report {
                        freed,
                        failed: Vec::new(),
                    }
                }
                Err(e) => Report::failure(&path, &e),
            }
        })
        .reduce(Report::default, Report::plus)
}
