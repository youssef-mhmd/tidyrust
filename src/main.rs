use ratatui::crossterm::event;
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::mpsc::Receiver;
use std::time::{Duration, SystemTime};
use tidyrust::app::{Action, App};
use tidyrust::worker::Event;
use tidyrust::{find, format, measure, ui, update, worker};

const HELP: &str = "\
Find Rust projects, see how much disk their build folders use, and clean them.

Usage: tidyrust [OPTIONS] [PATH]

  PATH           Folder to scan (default: the current folder)
  --list         Print a plain table instead of opening the app
  --update       Update to the latest release
  -h, --help     Show this help
  -V, --version  Show the version";

fn main() -> ExitCode {
    let mut list = !io::stdout().is_terminal();
    let mut path: Option<PathBuf> = None;
    for arg in std::env::args_os().skip(1) {
        match arg.to_str() {
            Some("--list") => list = true,
            Some("-h" | "--help") => {
                println!("{HELP}");
                return ExitCode::SUCCESS;
            }
            Some("-V" | "--version") => {
                println!("tidyrust {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            Some("--update") => {
                return match update::run() {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(e) => {
                        eprintln!("tidyrust: {e}");
                        ExitCode::FAILURE
                    }
                };
            }
            Some(option) if option.starts_with('-') => {
                return usage_error(&format!("unknown option {option}"));
            }
            _ if path.is_some() => return usage_error("only one PATH can be scanned at a time"),
            _ => path = Some(arg.into()),
        }
    }
    let path = path.unwrap_or_else(|| ".".into());
    if !path.is_dir() {
        return usage_error(&format!("{} is not a folder", path.display()));
    }
    // Absolute paths give "." a name, and lift Windows' 260-character limit.
    let root = match std::path::absolute(&path) {
        Ok(root) => root,
        Err(e) => return usage_error(&format!("{}: {e}", path.display())),
    };

    match if list { print_table(&root) } else { run(root) } {
        // `tidyrust --list | head` closes the pipe early, which is fine.
        Err(e) if e.kind() != io::ErrorKind::BrokenPipe => {
            eprintln!("tidyrust: {e}");
            ExitCode::FAILURE
        }
        _ => ExitCode::SUCCESS,
    }
}

fn usage_error(message: &str) -> ExitCode {
    eprintln!("tidyrust: {message}\nTry 'tidyrust --help'.");
    ExitCode::from(2)
}

fn run(root: PathBuf) -> io::Result<()> {
    let mut app = App::new(root.clone());
    let mut events = worker::scan(root.clone());
    let mut cleaning: Option<Receiver<Event>> = None;
    ratatui::run(|terminal| {
        loop {
            while let Ok(event) = events.try_recv() {
                app.on_event(event);
            }
            while let Some(Ok(event)) = cleaning.as_ref().map(Receiver::try_recv) {
                app.on_event(event);
            }
            terminal.draw(|frame| ui::draw(frame, &mut app))?;
            if !event::poll(Duration::from_millis(100))? {
                continue;
            }
            // Windows also reports key releases, which would count every key twice.
            let Some(key) = event::read()?.as_key_press_event() else {
                continue;
            };
            match app.on_key(key) {
                Action::None => {}
                Action::Quit => return Ok(()),
                Action::Rescan => events = worker::scan(root.clone()),
                Action::Clean(jobs, mode) => {
                    cleaning = Some(worker::clean_all(jobs, mode, app.progress.clone()));
                }
            }
        }
    })
}

fn print_table(root: &Path) -> io::Result<()> {
    let now = SystemTime::now();
    let mut rows: Vec<_> = find::find_projects(root)
        .into_iter()
        .map(|p| (measure::measure_all(&p.targets), p))
        .collect();
    rows.sort_by_key(|(usage, _)| std::cmp::Reverse(usage.total()));

    let mut out = io::stdout().lock();
    for (usage, project) in &rows {
        writeln!(
            out,
            "{:>10}  {:<12}  {}  ({})",
            format::size(usage.total()),
            format::age(usage.newest, now),
            project.name,
            project.root.display()
        )?;
    }
    let total = rows.iter().map(|(usage, _)| usage.total()).sum();
    writeln!(
        out,
        "{:>10}  in {} projects",
        format::size(total),
        rows.len()
    )
}
