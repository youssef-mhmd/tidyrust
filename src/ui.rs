//! Draws the app.
mod cleaning;

use crate::app::{App, Row, Screen, Sort};
use crate::format;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Cell, Paragraph, Row as TableRow, Table};
use std::time::SystemTime;

const ACCENT: Color = Color::Rgb(222, 110, 60);
const BAR_WIDTH: u64 = 12;

pub fn draw(frame: &mut Frame, app: &mut App) {
    match app.screen {
        Screen::List => draw_browser(frame, app),
        Screen::Confirm { mode, scroll } => {
            let scroll = cleaning::draw_confirm(frame, app, mode, scroll);
            app.screen = Screen::Confirm { mode, scroll };
        }
        Screen::Cleaning { row, expected, .. } => {
            cleaning::draw_progress(frame, app, row, expected);
        }
        Screen::Done { ref report, scroll } => {
            let held = cleaning::draw_done(frame, app, report, scroll);
            if let Screen::Done { scroll, .. } = &mut app.screen {
                *scroll = held;
            }
        }
    }
}

fn draw_browser(frame: &mut Frame, app: &mut App) {
    let [header, list, details, keys] = Layout::vertical([
        Constraint::Length(2),
        Constraint::Min(1),
        Constraint::Length(3),
        Constraint::Length(1),
    ])
    .areas(frame.area());

    draw_header(frame, app, header);
    draw_list(frame, app, list);
    draw_details(frame, app, details);
    frame.render_widget(key_hints(app), keys);
}

fn draw_header(frame: &mut Frame, app: &App, area: Rect) {
    let mut line = vec![
        Span::from(" tidyrust ").bold().fg(Color::Black).bg(ACCENT),
        Span::from(format!("  {} in build folders", format::size(app.total()))).bold(),
    ];
    if app.scanning {
        line.push(Span::from("  measuring…").dim());
    }
    let used: usize = line.iter().map(Span::width).sum();
    let root = app.root.display().to_string();
    let room = (area.width as usize).saturating_sub(used + 2);
    line.push(Span::from(format!("  {}", format::keep_end(&root, room))).dim());
    frame.render_widget(Line::from(line), area);
}

fn draw_list(frame: &mut Frame, app: &mut App, area: Rect) {
    if app.rows.is_empty() {
        let text = if app.scanning {
            " Looking for Rust projects…"
        } else {
            " No Rust projects here."
        };
        frame.render_widget(Paragraph::new(text).dim(), area);
        return;
    }
    let now = SystemTime::now();
    let largest = app.rows.iter().map(Row::bytes).max().unwrap_or(0);
    let rows = app
        .order
        .iter()
        .map(|&i| table_row(&app.rows[i], largest, now));
    let widths = [
        Constraint::Length(4),
        Constraint::Fill(1),
        Constraint::Length(10),
        Constraint::Length(BAR_WIDTH as u16),
        Constraint::Length(14),
    ];
    let mark = |sort, label: &str| {
        if app.sort == sort {
            format!("{label} ▾")
        } else {
            label.to_string()
        }
    };
    let titles = TableRow::new([
        Cell::from(""),
        Cell::from(mark(Sort::Name, "Project")),
        Cell::from(Line::from(mark(Sort::Largest, "Size")).right_aligned()),
        Cell::from(""),
        Cell::from(mark(Sort::Oldest, "Last built")),
    ]);
    let table = Table::new(rows, widths)
        .header(titles.style(Style::new().dim()))
        .column_spacing(1)
        .row_highlight_style(Style::new().add_modifier(Modifier::REVERSED));
    frame.render_stateful_widget(table, area, &mut app.table);
}

fn table_row(row: &Row, largest: u64, now: SystemTime) -> TableRow<'static> {
    let bytes = row.bytes();
    let check = match (row.selected, bytes) {
        (true, _) => " [x]",
        (false, 0) => "",
        (false, _) => " [ ]",
    };
    let indent = match row.project.depth {
        0 => String::new(),
        depth => format!("{}└ ", "  ".repeat(depth - 1)),
    };
    let size = row
        .usage
        .as_ref()
        .map_or("…".into(), |u| format::size(u.total()));
    let newest = row.usage.as_ref().and_then(|u| u.newest);
    let bar = (bytes * BAR_WIDTH).checked_div(largest).unwrap_or(0) as usize;
    let table_row = TableRow::new([
        Cell::from(check),
        Cell::from(format!("{indent}{}", row.project.name)),
        Cell::from(Line::from(size).right_aligned()),
        Cell::from(Span::from("█".repeat(bar)).fg(ACCENT)),
        Cell::from(format::age(newest, now)),
    ]);
    if row.selected {
        table_row.bold()
    } else if bytes == 0 {
        table_row.dim()
    } else {
        table_row
    }
}

fn draw_details(frame: &mut Frame, app: &App, area: Rect) {
    let Some(row) = app.current().map(|i| &app.rows[i]) else {
        return;
    };
    let mut lines = vec![Line::default()];
    if let Some(usage) = row.usage.as_ref().filter(|u| u.total() > 0) {
        let parts = [
            ("debug", usage.debug),
            ("release", usage.release),
            ("incremental cache", usage.incremental),
            ("other", usage.other),
        ];
        let parts: Vec<String> = parts
            .into_iter()
            .filter(|(_, bytes)| *bytes > 0)
            .map(|(what, bytes)| format!("{what} {}", format::size(bytes)))
            .collect();
        lines.push(Line::from(format!(" {}", parts.join("  ·  "))));
    }
    let root = row.project.root.display().to_string();
    let room = (area.width as usize).saturating_sub(1);
    lines.push(Line::from(format!(" {}", format::keep_end(&root, room))).dim());
    frame.render_widget(Paragraph::new(lines), area);
}

fn key_hints(app: &App) -> Line<'static> {
    let mut hints = vec![("space", "select"), ("a", "all"), ("s", "sort")];
    if !app.chosen().is_empty() {
        hints.push(("c", "clean"));
    }
    if !app.scanning {
        hints.push(("r", "rescan"));
    }
    hints.push(("q", "quit"));
    hint_line(&hints)
}

fn hint_line(hints: &[(&'static str, &'static str)]) -> Line<'static> {
    let mut spans = vec![Span::from(" ")];
    for (key, what) in hints {
        spans.push(Span::from(*key).bold().fg(ACCENT));
        spans.push(Span::from(format!(" {what}   ")));
    }
    Line::from(spans)
}
