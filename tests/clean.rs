mod common;
use common::{target, write};
use std::fs::{self, File};
use std::sync::atomic::{AtomicU64, Ordering};
use tidyrust::clean::{CleanError, Mode, Report, clean};

fn run(target: &std::path::Path, mode: Mode) -> Result<Report, CleanError> {
    clean(target, mode, &AtomicU64::new(0))
}

#[test]
fn everything_removes_the_build_folder_and_nothing_else() {
    let tmp = tempfile::tempdir().unwrap();
    common::krate(tmp.path());
    let t = target(&tmp.path().join("target"));
    write(t.join("debug/build/a/1/out/a.rlib"), 100);
    write(t.join("release/app.exe"), 50);
    let progress = AtomicU64::new(0);
    let report = clean(&t, Mode::Everything, &progress).unwrap();

    assert!(!t.exists());
    assert!(tmp.path().join("src/main.rs").exists() && tmp.path().join("Cargo.toml").exists());
    assert!(report.failed.is_empty());
    assert_eq!(report.freed, 150 + common::CARGO_TAG.len() as u64);
    assert_eq!(progress.load(Ordering::Relaxed), report.freed);
}

#[test]
fn incremental_keeps_everything_else() {
    let tmp = tempfile::tempdir().unwrap();
    let t = target(&tmp.path().join("target"));
    let wasm = target(&t.join("wasm32-unknown-unknown"));
    write(t.join("debug/incremental/a-1/x.bin"), 40);
    write(t.join("release/incremental/a-1/x.bin"), 2);
    write(wasm.join("debug/incremental/a-1/x.bin"), 3);
    let kept = [
        t.join("debug/build/a/1/a.rlib"),
        t.join("debug/build/incremental/1/a.rlib"),
        t.join("doc/incremental/index.html"),
        t.join("release/app.exe"),
        t.join("debug/.cargo-lock"),
    ];
    kept.iter().for_each(|k| write(k, 9));

    let report = run(&t, Mode::Incremental).unwrap();
    assert_eq!(report.freed, 45);
    assert!(kept.iter().all(|k| k.exists()));
    assert!(!t.join("debug/incremental").exists());
    assert!(!wasm.join("debug/incremental").exists());
}

#[test]
fn refuses_folders_cargo_did_not_create() {
    let tmp = tempfile::tempdir().unwrap();
    let plain = tmp.path().join("target");
    write(plain.join("debug/incremental/precious.txt"), 1);
    for mode in [Mode::Everything, Mode::Incremental] {
        assert!(matches!(run(&plain, mode), Err(CleanError::NotCargo)));
    }
    assert!(plain.join("debug/incremental/precious.txt").exists());
}

#[test]
fn refuses_while_cargo_is_building() {
    for lock in [".cargo-lock", ".cargo-build-lock", ".cargo-artifact-lock"] {
        let tmp = tempfile::tempdir().unwrap();
        let t = target(&tmp.path().join("target"));
        write(t.join("debug/incremental/a/x.bin"), 1);
        let held = File::options()
            .write(true)
            .open(t.join("release").join(lock))
            .unwrap();
        held.lock_shared().unwrap();
        for mode in [Mode::Everything, Mode::Incremental] {
            assert!(matches!(run(&t, mode), Err(CleanError::Building)), "{lock}");
        }
        assert!(t.join("debug/incremental/a/x.bin").exists());
        drop(held);
        run(&t, Mode::Everything).unwrap();
        assert!(!t.exists());
    }
}

/// A folder link that needs no special rights: a junction on Windows, a symlink elsewhere.
fn link(from: &std::path::Path, to: &std::path::Path) {
    #[cfg(windows)]
    {
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            // mklink takes a forward slash for an option.
            .args([from, to].map(|p| p.components().collect::<std::path::PathBuf>()))
            .output()
            .unwrap();
        assert!(made.status.success());
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(to, from).unwrap();
}

#[test]
fn links_are_removed_without_touching_what_they_point_to() {
    let tmp = tempfile::tempdir().unwrap();
    let outside = tmp.path().join("outside");
    write(outside.join("precious.txt"), 1);
    let t = target(&tmp.path().join("target"));
    link(&t.join("debug/linked"), &outside);
    link(&t.join("debug/incremental"), &outside);

    run(&t, Mode::Incremental).unwrap();
    assert!(outside.join("precious.txt").exists());
    let report = run(&t, Mode::Everything).unwrap();
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert!(outside.join("precious.txt").exists());
    assert!(!t.exists());
}

#[test]
fn a_build_folder_that_is_itself_a_link_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let real = target(&tmp.path().join("real"));
    let linked = tmp.path().join("target");
    link(&linked, &real);
    assert!(matches!(
        run(&linked, Mode::Everything),
        Err(CleanError::NotCargo)
    ));
    assert!(real.join("debug/.cargo-lock").exists());
}

#[test]
fn read_only_files_are_removed() {
    let tmp = tempfile::tempdir().unwrap();
    let t = target(&tmp.path().join("target"));
    let file = t.join("debug/build/x/out/.git/objects/pack");
    write(&file, 1);
    let mut permissions = fs::metadata(&file).unwrap().permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&file, permissions).unwrap();
    assert!(run(&t, Mode::Everything).unwrap().failed.is_empty());
    assert!(!t.exists());
}

#[cfg(windows)]
#[test]
fn a_file_in_use_is_reported_and_the_rest_is_removed() {
    use std::os::windows::fs::OpenOptionsExt;
    use tidyrust::find::is_cargo_target;
    let tmp = tempfile::tempdir().unwrap();
    let t = target(&tmp.path().join("target"));
    write(t.join("debug/running.exe"), 5);
    write(t.join("debug/build/a.rlib"), 100);
    let open = File::options()
        .read(true)
        .share_mode(1)
        .open(t.join("debug/running.exe"))
        .unwrap();

    let report = run(&t, Mode::Everything).unwrap();
    assert_eq!(report.freed, 100);
    assert_eq!(report.failed.len(), 1);
    assert!(report.failed[0].0.ends_with("running.exe"));
    assert!(!t.join("debug/build").exists());
    // Still recognised, so it can be cleaned again once the app is closed.
    assert!(is_cargo_target(&t));
    drop(open);
    run(&t, Mode::Everything).unwrap();
    assert!(!t.exists());
}
