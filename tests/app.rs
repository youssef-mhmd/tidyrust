use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::path::PathBuf;
use std::time::{Duration, SystemTime};
use tidyrust::app::{Action, App};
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
        screen(&mut app(), w, h);
    }
}
