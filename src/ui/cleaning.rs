//! The screens of a clean-up: confirmation, progress and result.
use super::{ACCENT, hint_line};
use crate::app::App;
use crate::clean::{Mode, Report};
use crate::format;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Gauge, Paragraph};
use std::path::Path;
use std::sync::atomic::Ordering;

/// Draws the confirmation and returns how far it is really scrolled.
pub fn draw_confirm(frame: &mut Frame, app: &App, mode: Mode, scroll: u16) -> u16 {
    let [head, body, keys] = Layout::vertical([
        Constraint::Length(5),
        Constraint::Min(1),
        Constraint::Length(1),
    ])
    .areas(frame.area());
    let chosen = app.chosen();

    let option = |key: &str, this: Mode, name: &str, effect: &str| {
        let size = format::size(app.chosen_bytes(this));
        let mark = if mode == this { "▸" } else { " " };
        let text = format!(" {mark} {key}  {name:<24}{size:>10}   ");
        let line = Line::from(vec![Span::from(text), Span::from(effect.to_string()).dim()]);
        if mode == this {
            line.bold().fg(ACCENT)
        } else {
            line
        }
    };
    let options = vec![
        Line::from(format!(" Clean {}?", count(chosen.len(), "project"))).bold(),
        Line::default(),
        option(
            "1",
            Mode::Everything,
            "Everything",
            "the next build starts from scratch",
        ),
        option(
            "2",
            Mode::Incremental,
            "Incremental cache only",
            "compiled dependencies stay",
        ),
    ];
    frame.render_widget(Paragraph::new(options), head);

    let mut lines = Vec::new();
    if mode == Mode::Everything {
        lines.extend(products_warning(app, &chosen, body.width));
    }
    for &i in &chosen {
        let row = &app.rows[i];
        let size = format::size(row.cleanable(mode));
        lines.push(Line::from(format!(" {size:>10}  {}", row.project.name)));
        for target in &row.project.targets {
            lines.push(path_line(13, target, app, body.width).dim());
        }
    }
    let scroll = draw_scrolled(frame, lines, body, scroll);

    let hints: &[_] = if app.chosen_bytes(mode) > 0 {
        &[
            ("y", "delete"),
            ("1/2", "choose"),
            ("↑↓", "scroll"),
            ("esc", "back"),
        ]
    } else {
        &[
            ("1/2", "choose"),
            ("esc", "back"),
            ("", "(nothing to clean this way)"),
        ]
    };
    frame.render_widget(hint_line(hints), keys);
    scroll
}

/// Release apps and installers are easy to forget, so name every one that would go.
fn products_warning(app: &App, chosen: &[usize], width: u16) -> Vec<Line<'static>> {
    let mut lines: Vec<Line> = chosen
        .iter()
        .filter_map(|&i| app.rows[i].usage.as_ref())
        .flat_map(|usage| &usage.products)
        .map(|path| path_line(3, path, app, width))
        .collect();
    if !lines.is_empty() {
        let title = " These built apps and installers will be deleted too:";
        lines.insert(0, Line::from(title).fg(Color::Yellow));
        lines.push(Line::default());
    }
    lines
}

pub fn draw_progress(frame: &mut Frame, app: &App, row: Option<usize>, expected: u64) {
    let [title, bar, note] = Layout::vertical([
        Constraint::Length(2),
        Constraint::Length(1),
        Constraint::Min(1),
    ])
    .areas(frame.area());
    let name = row.map_or("", |i| app.rows[i].project.name.as_str());
    frame.render_widget(Line::from(format!(" Cleaning {name}…")).bold(), title);
    let freed = app.progress.load(Ordering::Relaxed);
    let gauge = Gauge::default()
        .gauge_style(Style::new().fg(ACCENT))
        .ratio((freed as f64 / expected.max(1) as f64).min(1.0))
        .label(format!(
            "{} of {}",
            format::size(freed),
            format::size(expected)
        ));
    frame.render_widget(gauge, bar);
    let text = "\n Ctrl+C stops here. That is safe: what is left can be cleaned later.";
    frame.render_widget(Paragraph::new(text).dim(), note);
}

/// Draws the result and returns how far it is really scrolled.
pub fn draw_done(frame: &mut Frame, app: &App, report: &Report, scroll: u16) -> u16 {
    let [title, body, keys] = Layout::vertical([
        Constraint::Length(2),
        Constraint::Min(1),
        Constraint::Length(1),
    ])
    .areas(frame.area());
    let freed = format!(" Freed {}", format::size(report.freed));
    frame.render_widget(Line::from(freed).bold().fg(ACCENT), title);
    frame.render_widget(hint_line(&[("enter", "back to the list")]), keys);
    if report.failed.is_empty() {
        return 0;
    }
    let n = count(report.failed.len(), "item");
    let title = format!(" {n} could not be cleaned. If an app is running, close it first.");
    let mut lines = vec![Line::from(title).fg(Color::Yellow)];
    for (path, why) in &report.failed {
        lines.push(path_line(3, path, app, body.width));
        lines.push(Line::from(format!("     {why}")).dim());
    }
    draw_scrolled(frame, lines, body, scroll)
}

/// Draws lines that may not fit, and returns the scroll position held within their end.
fn draw_scrolled(frame: &mut Frame, lines: Vec<Line>, area: Rect, scroll: u16) -> u16 {
    let extra = lines.len().saturating_sub(area.height as usize);
    let scroll = scroll.min(u16::try_from(extra).unwrap_or(u16::MAX));
    frame.render_widget(Paragraph::new(lines).scroll((scroll, 0)), area);
    scroll
}

/// An indented path, relative to the scanned folder, that keeps its end if it is too long.
fn path_line(indent: usize, path: &Path, app: &App, width: u16) -> Line<'static> {
    let path = path
        .strip_prefix(&app.root)
        .unwrap_or(path)
        .display()
        .to_string();
    let room = (width as usize).saturating_sub(indent);
    Line::from(format!(
        "{}{}",
        " ".repeat(indent),
        format::keep_end(&path, room)
    ))
}

fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}
