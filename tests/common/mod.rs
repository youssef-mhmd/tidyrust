#![allow(dead_code)]
use std::fs;
use std::path::{Path, PathBuf};

pub const CARGO_TAG: &str = "Signature: 8a477f597d28d172789f06886806bc55\n\
# This file is a cache directory tag created by cargo.\n\
# For information about cache directory tags see https://bford.info/cachedir/\n";

pub fn write(path: impl AsRef<Path>, bytes: usize) {
    let path = path.as_ref();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, vec![b'x'; bytes]).unwrap();
}

/// A crate folder: `Cargo.toml` and one source file.
pub fn krate(dir: &Path) {
    write(dir.join("Cargo.toml"), 10);
    write(dir.join("src/main.rs"), 10);
}

/// A build folder as Cargo lays it out, with an empty debug and release profile.
pub fn target(dir: &Path) -> PathBuf {
    fs::create_dir_all(dir).unwrap();
    fs::write(dir.join("CACHEDIR.TAG"), CARGO_TAG).unwrap();
    for profile in ["debug", "release"] {
        for lock in [".cargo-lock", ".cargo-build-lock", ".cargo-artifact-lock"] {
            write(dir.join(profile).join(lock), 0);
        }
    }
    dir.to_path_buf()
}
