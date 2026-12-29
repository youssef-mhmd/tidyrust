use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::path::PathBuf;
use std::time::{Duration, SystemTime};
use tidyrust::app::{Action, App, Screen};
use tidyrust::clean::{Mode, Report};
use tidyrust::find::Project;
use tidyrust::measure::Usage;
use tidyrust::ui;
use tidyrust::worker::Event;

const GB: u64 = 1 << 30;

fn project(name: &str, parent: Option<usize>) -> Project {
    let root = PathBuf::from(name);
    Project {
        name: name.into(),
        targets: vec![root.join("target")],
        root,
        parent,
        depth: parent.map_or(0, |_| 1),
    }
}

fn usage(gb: u64, days_old: u64) -> Usage {
    Usage {
        debug: gb * GB,
        newest: Some(SystemTime::now() - Duration::from_secs(days_old * 86_400 + 60)),
        ..Usage::default()
    }
}

/// small 1 GB, big 5 GB with a 20 GB worktree inside, empty 0 B.
fn app() -> App {
    let mut app = App::new("root".into());
    app.on_event(Event::Found(vec![
        project("small", None),
        project("big", None),
        project("tree", Some(1)),
        project("empty", None),
    ]));
    app.on_event(Event::Measured(0, usage(1, 30)));
    app.on_event(Event::Measured(1, usage(5, 2)));
    app.on_event(Event::Measured(2, usage(20, 9)));
    app.on_event(Event::Measured(3, Usage::default()));
    app.on_event(Event::ScanDone);
    app
}

fn press(app: &mut App, keys: &str) -> Action {
    let mut last = Action::None;
    for c in keys.chars() {
        let code = match c {
            '↓' => KeyCode::Down,
            '↑' => KeyCode::Up,
            '⎋' => KeyCode::Esc,
            '⏎' => KeyCode::Enter,
            '⇥' => KeyCode::Tab,
            c => KeyCode::Char(c),
        };
        last = app.on_key(KeyEvent::new(code, KeyModifiers::NONE));
    }
    last
}

fn shown(app: &App) -> Vec<&str> {
    app.order
        .iter()
        .map(|&i| app.rows[i].project.name.as_str())
        .collect()
}

fn selected(app: &App) -> Vec<&str> {
    app.rows
        .iter()
        .filter(|r| r.selected)
        .map(|r| r.project.name.as_str())
        .collect()
}

fn screen(app: &mut App, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| ui::draw(frame, app)).unwrap();
    terminal.backend().to_string()
}

#[test]
fn every_sort_order_keeps_projects_under_their_parent() {
    let mut app = app();
    assert_eq!(shown(&app), ["big", "tree", "small", "empty"]);
    press(&mut app, "s");
    assert_eq!(
        shown(&app),
        ["small", "big", "tree", "empty"],
        "oldest first"
    );
    press(&mut app, "s");
    assert_eq!(shown(&app), ["big", "tree", "empty", "small"], "by name");
    press(&mut app, "s");
    assert_eq!(shown(&app), ["big", "tree", "small", "empty"]);
}

#[test]
fn cursor_stays_in_bounds() {
    let mut app = app();
    press(&mut app, "↑↑");
    assert_eq!(app.current(), Some(1));
    press(&mut app, "↓↓↓↓↓↓↓↓");
    assert_eq!(app.current(), Some(3));
}

#[test]
fn cursor_stays_on_its_project_when_sizes_arrive() {
    let mut app = App::new("root".into());
    app.on_event(Event::Found(vec![project("a", None), project("b", None)]));
    press(&mut app, "↓");
    let on = app.current();
    app.on_event(Event::Measured(1, usage(9, 1)));
    assert_eq!(app.current(), on);
}

#[test]
fn only_projects_with_something_to_clean_can_be_selected() {
    let mut app = app();
    press(&mut app, " ");
    assert_eq!(selected(&app), ["big"]);
    press(&mut app, " ");
    assert!(selected(&app).is_empty());
    press(&mut app, "↓↓↓ ");
    assert!(selected(&app).is_empty(), "empty has nothing to clean");
    press(&mut app, "a");
    assert_eq!(selected(&app), ["small", "big", "tree"]);
    press(&mut app, "a");
    assert!(selected(&app).is_empty());
}

#[test]
fn quitting() {
    assert!(matches!(press(&mut app(), "q"), Action::Quit));
    let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
    assert!(matches!(app().on_key(ctrl_c), Action::Quit));
}

#[test]
fn nothing_found_is_explained() {
    let mut app = App::new("root".into());
    app.on_event(Event::Found(vec![]));
    app.on_event(Event::ScanDone);
    press(&mut app, "↓↑ as");
    assert!(screen(&mut app, 80, 12).contains("No Rust projects"));
}

#[test]
fn list_shows_sizes_ages_and_total() {
    let text = screen(&mut app(), 90, 14);
    for part in ["26.0 GB", "big", "└ tree", "20.0 GB", "30 days ago", "[ ]"] {
        assert!(text.contains(part), "missing {part} in\n{text}");
    }
}

#[test]
fn tiny_windows_do_not_crash() {
    for (w, h) in [(1, 1), (10, 3), (30, 6)] {
        for keys in ["", "c", "cy"] {
            let mut app = app();
            press(&mut app, keys);
            screen(&mut app, w, h);
            app.on_event(Event::CleanDone);
            screen(&mut app, w, h);
        }
    }
}

#[test]
fn only_y_on_the_confirmation_starts_cleaning() {
    for keys in ["c", "cc", "c⏎", "c ", "cn", "c⎋", "y", "⏎", "c2q", "cnyy"] {
        let action = press(&mut app(), keys);
        assert!(matches!(action, Action::None), "{keys} did {action:?}");
    }
    let expected = vec![(1, vec![PathBuf::from("big").join("target")])];
    assert_eq!(
        press(&mut app(), "cy"),
        Action::Clean(expected, Mode::Everything)
    );
}

#[test]
fn a_selection_is_cleaned_instead_of_the_highlighted_row() {
    let Action::Clean(jobs, _) = press(&mut app(), "↓ ↓ ↑↑cy") else {
        panic!()
    };
    assert_eq!(jobs.iter().map(|(i, _)| *i).collect::<Vec<_>>(), [2, 0]);
}

#[test]
fn projects_with_nothing_to_clean_cannot_be_confirmed() {
    let mut app = app();
    press(&mut app, "↓↓↓c");
    assert!(matches!(app.screen, Screen::List));
}

#[test]
fn confirmation_follows_the_mode() {
    let mut app = app();
    let mut both = usage(5, 2);
    both.incremental = 3 * GB;
    both.products = vec![PathBuf::from("root").join("setup.exe")];
    app.on_event(Event::Measured(1, both));
    press(&mut app, "ac");
    let text = screen(&mut app, 100, 20);
    for part in [
        "Clean 3 projects?",
        "▸ 1  Everything",
        "29.0 GB",
        "setup.exe",
        "20.0 GB  tree",
    ] {
        assert!(text.contains(part), "missing {part} in\n{text}");
    }
    press(&mut app, "2");
    let text = screen(&mut app, 100, 20);
    assert!(
        text.contains("▸ 2") && text.contains("3.0 GB  big"),
        "{text}"
    );
    assert!(
        !text.contains("setup.exe"),
        "apps stay in this mode\n{text}"
    );

    // Projects without an incremental cache are left out.
    let Action::Clean(jobs, Mode::Incremental) = press(&mut app, "y") else {
        panic!()
    };
    assert_eq!(jobs.len(), 1);
}

#[test]
fn incremental_only_with_no_cache_does_nothing() {
    let mut app = app();
    assert!(matches!(press(&mut app, "c⇥y"), Action::None));
    assert!(screen(&mut app, 80, 20).contains("nothing to clean this way"));
}

#[test]
fn results_are_shown_and_the_list_is_updated() {
    let mut app = app();
    press(&mut app, " cy");
    assert!(
        matches!(press(&mut app, "qy⎋"), Action::None),
        "keys do nothing while cleaning"
    );
    app.on_event(Event::Cleaning(1));
    assert!(screen(&mut app, 80, 10).contains("Cleaning big"));
    let report = Report {
        freed: 4 * GB,
        failed: vec![(
            PathBuf::from("big/target/debug/app.exe"),
            "Access is denied".into(),
        )],
    };
    app.on_event(Event::Cleaned(1, report, usage(1, 0)));
    app.on_event(Event::CleanDone);
    let text = screen(&mut app, 80, 12);
    for part in [
        "Freed 4.0 GB",
        "1 item could not",
        "app.exe",
        "Access is denied",
    ] {
        assert!(text.contains(part), "missing {part} in\n{text}");
    }
    press(&mut app, "⏎");
    assert!(matches!(app.screen, Screen::List));
    assert!(selected(&app).is_empty());
    assert_eq!(app.total(), 22 * GB);
}

#[test]
fn long_confirmations_scroll_to_the_end_and_no_further() {
    let mut app = app();
    press(&mut app, "ac");
    press(&mut app, &"↓".repeat(50));
    assert!(screen(&mut app, 80, 8).contains("small"));
    press(&mut app, "↑↑↑↑↑↑");
    assert!(screen(&mut app, 80, 8).contains("big"));
}

#[test]
fn details_show_where_the_space_went() {
    let mut app = app();
    let mut usage = usage(5, 2);
    usage.incremental = 3 * GB;
    app.on_event(Event::Measured(1, usage));
    let text = screen(&mut app, 100, 14);
    assert!(
        text.contains("debug 5.0 GB  ·  incremental cache 3.0 GB"),
        "{text}"
    );
}

#[test]
fn sizes_arriving_late_never_change_what_is_being_confirmed() {
    let mut app = App::new("root".into());
    app.on_event(Event::Found(vec![project("a", None), project("b", None)]));
    app.on_event(Event::Measured(0, usage(1, 1)));
    press(&mut app, "c");
    app.on_event(Event::Measured(1, usage(50, 1)));
    let Action::Clean(jobs, _) = press(&mut app, "y") else {
        panic!()
    };
    assert_eq!(jobs, [(0, vec![PathBuf::from("a").join("target")])]);
}

#[test]
fn long_paths_keep_their_end_and_the_total_stays_visible() {
    let root = PathBuf::from("r".repeat(120));
    let mut app = App::new(root.clone());
    app.on_event(Event::Found(vec![project("a", None)]));
    app.on_event(Event::Measured(0, usage(1, 1)));
    app.on_event(Event::ScanDone);
    assert!(screen(&mut app, 80, 12).contains("1.0 GB in build folders"));
    press(&mut app, "cy");
    let file = root.join("d".repeat(120)).join("running.exe");
    let report = Report {
        freed: 0,
        failed: vec![(file, "Access is denied".into())],
    };
    app.on_event(Event::Cleaned(0, report, usage(1, 1)));
    app.on_event(Event::CleanDone);
    let text = screen(&mut app, 80, 12);
    assert!(text.contains("running.exe"), "{text}");
}
