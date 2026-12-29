//! Finds Rust projects and the build folders that belong to them.
use rayon::prelude::*;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

const TAG_SIGNATURE: &str = "Signature: 8a477f597d28d172789f06886806bc55";

#[derive(Debug, Clone, PartialEq)]
pub struct Project {
    pub name: String,
    pub root: PathBuf,
    /// Usually one, but `CARGO_TARGET_DIR` can leave several in the same project.
    pub targets: Vec<PathBuf>,
    /// Index of the project this one sits inside. Parents always come first.
    pub parent: Option<usize>,
    pub depth: usize,
}

/// Is this a real folder (not a link) that Cargo marked as its own?
///
/// Everything tidyrust deletes is behind this check. Other tools write the same
/// `CACHEDIR.TAG` file, so the signature alone is not enough.
pub fn is_cargo_target(dir: &Path) -> bool {
    fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir())
        && fs::read_to_string(dir.join("CACHEDIR.TAG"))
            .is_ok_and(|tag| tag.starts_with(TAG_SIGNATURE) && tag.contains("created by cargo"))
}

/// Every Rust project under `root`, each parent before the projects inside it.
///
/// A crate inside another project is a workspace member and gets no entry, unless it has
/// its own build folder or its own `.git` (as worktrees do).
pub fn find_projects(root: &Path) -> Vec<Project> {
    let found = walk(root);

    let mut targets: HashMap<&Path, Vec<PathBuf>> = HashMap::new();
    let mut roots: Vec<&Path> = Vec::new();
    for target in &found.targets {
        let owner = target
            .ancestors()
            .skip(1)
            .find(|a| contains(&found.crates, a));
        // With no crate around it, the build folder is what a deleted project left behind.
        let owner = owner.unwrap_or(target);
        targets.entry(owner).or_default().push(target.clone());
        roots.push(owner);
    }
    for dir in &found.crates {
        let nested = dir.ancestors().skip(1).any(|a| contains(&found.crates, a));
        if !nested || contains(&found.repos, dir) {
            roots.push(dir);
        }
    }
    // Paths compare by component, so a folder sorts right before everything inside it.
    roots.sort();
    roots.dedup();

    let mut projects: Vec<Project> = Vec::with_capacity(roots.len());
    for dir in roots {
        let parent = projects.iter().rposition(|p| dir.starts_with(&p.root));
        projects.push(Project {
            name: name(dir, root, &found.repos),
            root: dir.to_path_buf(),
            targets: targets.remove(dir).unwrap_or_default(),
            parent,
            depth: parent.map_or(0, |p| projects[p].depth + 1),
        });
    }
    projects
}

/// The repo's name plus the path inside it; outside a repo, the path from the scanned folder.
fn name(dir: &Path, scanned: &Path, repos: &[PathBuf]) -> String {
    let base = dir
        .ancestors()
        .find(|a| contains(repos, a))
        .and_then(Path::parent)
        .unwrap_or(scanned);
    match dir.strip_prefix(base) {
        Ok(rest) if !rest.as_os_str().is_empty() => rest.display().to_string(),
        _ => dir.file_name().map_or_else(
            || dir.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        ),
    }
}

/// All folders of interest, each list sorted.
#[derive(Default)]
struct Found {
    crates: Vec<PathBuf>,
    repos: Vec<PathBuf>,
    targets: Vec<PathBuf>,
}

fn contains(sorted: &[PathBuf], dir: &Path) -> bool {
    sorted.binary_search_by(|p| p.as_path().cmp(dir)).is_ok()
}

fn walk(root: &Path) -> Found {
    let mut found = visit(root);
    found.crates.sort();
    found.repos.sort();
    found.targets.sort();
    found
}

fn visit(dir: &Path) -> Found {
    let mut found = Found::default();
    // Folders we may not read are skipped: on a whole-drive scan there are always some.
    let Ok(entries) = fs::read_dir(dir) else {
        return found;
    };
    let mut inside = Vec::new();
    let mut tagged = false;
    for entry in entries.flatten() {
        let name = entry.file_name();
        // Links count as neither file nor folder here, so they are never followed.
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if name == ".git" {
            found.repos.push(dir.to_path_buf());
        } else if kind.is_dir() {
            if !skip(dir, &name.to_string_lossy()) {
                inside.push(entry.path());
            }
        } else if name == "Cargo.toml" {
            found.crates.push(dir.to_path_buf());
        } else if name == "CACHEDIR.TAG" {
            tagged = true;
        }
    }
    if tagged && is_cargo_target(dir) {
        return Found {
            targets: vec![dir.to_path_buf()],
            ..Found::default()
        };
    }
    let nested = inside
        .par_iter()
        .map(|d| visit(d))
        .reduce(Found::default, |mut a, b| {
            a.crates.extend(b.crates);
            a.repos.extend(b.repos);
            a.targets.extend(b.targets);
            a
        });
    found.crates.extend(nested.crates);
    found.repos.extend(nested.repos);
    found.targets.extend(nested.targets);
    found
}

/// Folders full of other people's code, or closed to us anyway.
fn skip(parent: &Path, name: &str) -> bool {
    match name {
        "node_modules" | ".rustup" | "$RECYCLE.BIN" | "System Volume Information" => true,
        "registry" | "git" => parent.file_name().is_some_and(|p| p == ".cargo"),
        _ => false,
    }
}
