mod common;
use common::{krate, target, write};
use std::fs;
use tidyrust::find::{Project, find_projects};

fn names(projects: &[Project]) -> Vec<(&str, usize)> {
    projects
        .iter()
        .map(|p| (p.name.as_str(), p.depth))
        .collect()
}

#[test]
fn workspace_members_are_folded_into_one_row() {
    let tmp = tempfile::tempdir().unwrap();
    let app = tmp.path().join("app");
    krate(&app);
    krate(&app.join("crates/core"));
    krate(&app.join("crates/cli"));
    let built = target(&app.join("target"));

    let found = find_projects(tmp.path());
    assert_eq!(names(&found), [("app", 0)]);
    assert_eq!(found[0].targets, [built]);
}

#[test]
fn worktrees_in_hidden_folders_are_listed_under_their_parent() {
    let tmp = tempfile::tempdir().unwrap();
    let app = tmp.path().join("app");
    krate(&app);
    fs::create_dir(app.join(".git")).unwrap();
    let tree = app.join(".claude/worktrees/agent-1");
    krate(&tree);
    write(tree.join(".git"), 5);

    let found = find_projects(tmp.path());
    assert_eq!(names(&found), [("app", 0), ("agent-1", 1)]);
    assert_eq!(found[1].parent, Some(0));
    assert!(found[0].targets.is_empty());
}

#[test]
fn nested_crate_with_its_own_build_folder_is_listed() {
    let tmp = tempfile::tempdir().unwrap();
    let app = tmp.path().join("app");
    krate(&app);
    fs::create_dir(app.join(".git")).unwrap();
    krate(&app.join("fuzz"));
    target(&app.join("fuzz/target"));

    let found = find_projects(tmp.path());
    let fuzz = format!("app{}fuzz", std::path::MAIN_SEPARATOR);
    assert_eq!(names(&found), [("app", 0), (fuzz.as_str(), 1)]);
}

#[test]
fn crate_in_a_subfolder_is_named_after_its_repo() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path().join("deep/tidyload");
    fs::create_dir_all(repo.join(".git")).unwrap();
    krate(&repo.join("src-tauri"));

    let found = find_projects(tmp.path());
    let name = format!("tidyload{}src-tauri", std::path::MAIN_SEPARATOR);
    assert_eq!(names(&found), [(name.as_str(), 0)]);
}

#[test]
fn a_project_can_have_several_build_folders() {
    let tmp = tempfile::tempdir().unwrap();
    let app = tmp.path().join("app");
    krate(&app);
    target(&app.join("target"));
    target(&app.join("target-agent"));
    assert_eq!(find_projects(tmp.path())[0].targets.len(), 2);
}

#[test]
fn build_folder_without_a_project_is_still_listed() {
    let tmp = tempfile::tempdir().unwrap();
    let left = target(&tmp.path().join("gone/target"));
    let found = find_projects(tmp.path());
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].targets, [left]);
}

#[test]
fn other_tools_caches_and_plain_target_folders_are_not_build_folders() {
    let tmp = tempfile::tempdir().unwrap();
    let app = tmp.path().join("app");
    krate(&app);
    write(app.join("target/notes.txt"), 9);
    fs::create_dir_all(app.join(".pytest_cache")).unwrap();
    fs::write(
        app.join(".pytest_cache/CACHEDIR.TAG"),
        "Signature: 8a477f597d28d172789f06886806bc55\n# created by pytest.\n",
    )
    .unwrap();
    assert!(find_projects(tmp.path())[0].targets.is_empty());
}

#[test]
fn downloaded_dependency_sources_are_not_projects() {
    let tmp = tempfile::tempdir().unwrap();
    krate(&tmp.path().join(".cargo/registry/src/serde"));
    krate(&tmp.path().join("web/node_modules/thing"));
    assert!(find_projects(tmp.path()).is_empty());
}

#[test]
fn scanning_a_project_folder_directly_works() {
    let tmp = tempfile::tempdir().unwrap();
    let app = tmp.path().join("app");
    krate(&app);
    target(&app.join("target"));
    assert_eq!(names(&find_projects(&app)), [("app", 0)]);
}
