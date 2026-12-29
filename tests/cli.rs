mod common;
use common::{krate, target, write};
use std::process::{Command, Output};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tidyrust"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn lists_projects_with_sizes_when_not_in_a_terminal() {
    let tmp = tempfile::tempdir().unwrap();
    let app = tmp.path().join("app");
    krate(&app);
    write(
        target(&app.join("target")).join("debug/big"),
        3 * 1024 * 1024,
    );
    let out = run(&[tmp.path().to_str().unwrap()]);
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(out.status.success());
    assert!(
        text.contains("app") && text.contains("3.0 MB") && text.contains("today"),
        "{text}"
    );
}

#[test]
fn bad_paths_and_options_explain_themselves() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("file");
    write(&file, 1);
    for bad in ["no/such/folder", file.to_str().unwrap(), "--nope"] {
        let out = run(&[bad]);
        assert_eq!(out.status.code(), Some(2), "{bad}");
        assert!(String::from_utf8(out.stderr).unwrap().contains(bad));
    }
}

#[test]
fn version_and_help() {
    for flag in ["--version", "-V"] {
        let out = run(&[flag]);
        let expected = format!("tidyrust {}\n", env!("CARGO_PKG_VERSION"));
        assert_eq!(String::from_utf8(out.stdout).unwrap(), expected);
    }
    let help = String::from_utf8(run(&["--help"]).stdout).unwrap();
    assert!(
        help.contains("--update") && help.contains("--version"),
        "{help}"
    );
}
