mod common;
use common::{target, write};
use tidyrust::measure::measure;

#[test]
fn breakdown_adds_up() {
    let tmp = tempfile::tempdir().unwrap();
    let t = target(&tmp.path().join("target"));
    write(t.join("debug/build/a/1/out/a.rlib"), 100);
    write(t.join("debug/incremental/a-1/s/x.bin"), 40);
    write(t.join("release/build/a/1/out/a.rlib"), 30);
    write(t.join("release/incremental/a-1/x.bin"), 2);
    write(t.join("doc/index.html"), 7);

    let usage = measure(&t);
    assert_eq!(
        (usage.debug, usage.release, usage.incremental),
        (100, 30, 42)
    );
    assert_eq!(usage.other, 7 + common::CARGO_TAG.len() as u64);
    assert_eq!(usage.total(), 179 + common::CARGO_TAG.len() as u64);
    assert!(usage.newest.is_some());
}

#[test]
fn cross_compiled_profiles_are_recognised() {
    let tmp = tempfile::tempdir().unwrap();
    let t = target(&tmp.path().join("target"));
    target(&t.join("wasm32-unknown-unknown"));
    write(
        t.join("wasm32-unknown-unknown/debug/incremental/a/x.bin"),
        11,
    );
    write(t.join("wasm32-unknown-unknown/debug/build/a.rlib"), 5);
    let usage = measure(&t);
    assert_eq!((usage.debug, usage.incremental), (5, 11));
}

#[test]
fn a_crate_named_incremental_is_not_the_cache() {
    let tmp = tempfile::tempdir().unwrap();
    let t = target(&tmp.path().join("target"));
    write(t.join("debug/build/incremental/1/a.rlib"), 50);
    let usage = measure(&t);
    assert_eq!((usage.debug, usage.incremental), (50, 0));
}

#[test]
fn installers_and_release_apps_are_reported_as_products() {
    let tmp = tempfile::tempdir().unwrap();
    let t = target(&tmp.path().join("target"));
    let app = t.join(if cfg!(windows) {
        "release/app.exe"
    } else {
        "release/app"
    });
    write(&app, 5);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&app, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    write(t.join("release/app.d"), 5);
    write(t.join("release/bundle/nsis/setup.exe"), 5);
    write(t.join("release/build/x/1/build-script.exe"), 5);
    write(t.join("debug/app.exe"), 5);
    assert_eq!(
        measure(&t).products,
        [app, t.join("release/bundle/nsis/setup.exe")]
    );
}

#[test]
fn a_missing_folder_measures_zero() {
    assert_eq!(measure(std::path::Path::new("does/not/exist")).total(), 0);
}
