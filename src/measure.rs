//! Measures build folders and says what the space is used for.
use rayon::prelude::*;
use std::fs;
use std::ops::AddAssign;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// What a build folder holds, in bytes. The four parts never overlap.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Usage {
    pub debug: u64,
    pub release: u64,
    /// The incremental caches of every profile.
    pub incremental: u64,
    /// Custom profiles, docs, and anything else.
    pub other: u64,
    /// When the newest file was written, which is about when it was last built.
    pub newest: Option<SystemTime>,
    /// Release apps and installers someone may want to keep.
    pub products: Vec<PathBuf>,
}

impl Usage {
    pub fn total(&self) -> u64 {
        self.debug + self.release + self.incremental + self.other
    }
}

impl AddAssign for Usage {
    fn add_assign(&mut self, more: Usage) {
        self.debug += more.debug;
        self.release += more.release;
        self.incremental += more.incremental;
        self.other += more.other;
        self.newest = self.newest.max(more.newest);
        self.products.extend(more.products);
    }
}

pub fn measure_all(targets: &[PathBuf]) -> Usage {
    targets.iter().fold(Usage::default(), |mut sum, target| {
        sum += measure(target);
        sum
    })
}

pub fn measure(target: &Path) -> Usage {
    let profiles = profile_dirs(target);
    let mut usage = Usage::default();
    let outside = tally(target, &profiles);
    usage.other = outside.bytes;
    usage.newest = outside.newest;

    for profile in &profiles {
        let cache = incremental_dir(profile);
        let cached = tally(&cache, &[]);
        let built = tally(profile, &[cache]);
        usage.incremental += cached.bytes;
        usage.newest = usage.newest.max(cached.newest).max(built.newest);
        let debug = profile.ends_with("debug");
        if debug {
            usage.debug += built.bytes;
        } else if profile.ends_with("release") {
            usage.release += built.bytes;
        } else {
            usage.other += built.bytes;
        }
        if !debug {
            usage.products.extend(products(profile));
        }
    }
    usage
}

/// The folders Cargo builds into: `debug`, `release`, custom profiles, and the same again
/// one level down for each cross-compilation target. Cargo keeps its lock files there, which
/// tells them apart from anything a project happens to give a similar name.
pub fn profile_dirs(target: &Path) -> Vec<PathBuf> {
    let mut profiles = Vec::new();
    for dir in subfolders(target) {
        if locks(&dir).is_empty() {
            profiles.extend(
                subfolders(&dir)
                    .into_iter()
                    .filter(|d| !locks(d).is_empty()),
            );
        } else {
            profiles.push(dir);
        }
    }
    profiles.sort();
    profiles
}

/// The lock files Cargo holds while it builds this profile. Their names depend on its version.
pub fn locks(profile: &Path) -> Vec<PathBuf> {
    [".cargo-lock", ".cargo-build-lock", ".cargo-artifact-lock"]
        .iter()
        .map(|name| profile.join(name))
        .filter(|path| path.is_file())
        .collect()
}

pub fn incremental_dir(profile: &Path) -> PathBuf {
    profile.join("incremental")
}

/// Folders directly inside `dir`, without links.
fn subfolders(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .collect()
}

#[derive(Default, Clone, Copy)]
struct Tally {
    bytes: u64,
    newest: Option<SystemTime>,
}

impl Tally {
    fn plus(self, more: Tally) -> Tally {
        Tally {
            bytes: self.bytes + more.bytes,
            newest: self.newest.max(more.newest),
        }
    }
}

/// Adds up every file under `dir`, leaving out the folders in `except`.
fn tally(dir: &Path, except: &[PathBuf]) -> Tally {
    let mut sum = Tally::default();
    let Ok(entries) = fs::read_dir(dir) else {
        return sum;
    };
    let mut inside = Vec::new();
    for entry in entries.flatten() {
        // Unlike `fs::metadata`, this describes a link itself and not what it points to.
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_dir() {
            let path = entry.path();
            if !except.contains(&path) {
                inside.push(path);
            }
        } else {
            sum = sum.plus(Tally {
                bytes: meta.len(),
                newest: meta.modified().ok(),
            });
        }
    }
    sum.plus(
        inside
            .par_iter()
            .map(|d| tally(d, except))
            .reduce(Tally::default, Tally::plus),
    )
}

fn products(profile: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = files(profile).into_iter().filter(|p| is_app(p)).collect();
    let mut folders = vec![profile.join("bundle")];
    while let Some(dir) = folders.pop() {
        folders.extend(subfolders(&dir));
        found.extend(files(&dir).into_iter().filter(|p| is_installer(p)));
    }
    found.sort_by_key(|p| (p.components().count(), p.clone()));
    found
}

fn files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.path())
        .collect()
}

#[cfg(windows)]
fn is_app(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "exe")
}

#[cfg(not(windows))]
fn is_app(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.extension().is_none()
        && fs::metadata(path).is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
}

fn is_installer(path: &Path) -> bool {
    path.extension().is_some_and(|e| {
        ["exe", "msi", "dmg", "deb", "rpm", "AppImage"]
            .iter()
            .any(|known| e == *known)
    })
}
