//! What the app knows and how it reacts. No drawing and no disk access here.
use crate::clean::{Mode, Report};
use crate::find::Project;
use crate::measure::Usage;
use crate::worker::{Event, Job};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::widgets::TableState;
use std::cmp::Reverse;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::time::SystemTime;

pub struct Row {
    pub project: Project,
    /// `None` until measured.
    pub usage: Option<Usage>,
    pub selected: bool,
}

impl Row {
    pub fn bytes(&self) -> u64 {
        self.usage.as_ref().map_or(0, Usage::total)
    }

    /// What cleaning in this mode would free.
    pub fn cleanable(&self, mode: Mode) -> u64 {
        match mode {
            Mode::Everything => self.bytes(),
            Mode::Incremental => self.usage.as_ref().map_or(0, |u| u.incremental),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Sort {
    Largest,
    Oldest,
    Name,
}

pub enum Screen {
    List,
    /// Nothing is deleted until this screen is answered with `y`.
    Confirm {
        mode: Mode,
        scroll: u16,
    },
    Cleaning {
        /// The project being cleaned.
        row: Option<usize>,
        expected: u64,
        report: Report,
    },
    Done {
        report: Report,
        scroll: u16,
    },
}

/// What the main loop should do after a key press.
#[derive(Debug, PartialEq)]
pub enum Action {
    None,
    Quit,
    Rescan,
    Clean(Vec<Job>, Mode),
}

pub struct App {
    pub root: PathBuf,
    pub rows: Vec<Row>,
    /// The rows as shown, as indexes into `rows`.
    pub order: Vec<usize>,
    pub table: TableState,
    pub sort: Sort,
    pub scanning: bool,
    pub screen: Screen,
    /// Bytes freed so far by the cleaning that is running.
    pub progress: Arc<AtomicU64>,
    /// Until the cursor is moved it stays at the top; after that it follows its project.
    moved: bool,
}

impl App {
    pub fn new(root: PathBuf) -> Self {
        App {
            root,
            rows: Vec::new(),
            order: Vec::new(),
            table: TableState::default(),
            sort: Sort::Largest,
            scanning: true,
            screen: Screen::List,
            progress: Arc::default(),
            moved: false,
        }
    }

    /// Index of the highlighted row.
    pub fn current(&self) -> Option<usize> {
        self.table
            .selected()
            .and_then(|at| self.order.get(at))
            .copied()
    }

    /// The rows to clean, as shown: the selected ones, or else the highlighted one.
    pub fn chosen(&self) -> Vec<usize> {
        let selected: Vec<usize> = self
            .order
            .iter()
            .copied()
            .filter(|&i| self.rows[i].selected)
            .collect();
        if selected.is_empty() {
            self.current()
                .filter(|&i| self.rows[i].bytes() > 0)
                .into_iter()
                .collect()
        } else {
            selected
        }
    }

    pub fn chosen_bytes(&self, mode: Mode) -> u64 {
        self.chosen()
            .iter()
            .map(|&i| self.rows[i].cleanable(mode))
            .sum()
    }

    pub fn total(&self) -> u64 {
        self.rows.iter().map(Row::bytes).sum()
    }

    pub fn on_event(&mut self, event: Event) {
        match event {
            Event::Found(projects) => {
                self.rows = projects
                    .into_iter()
                    .map(|project| Row {
                        project,
                        usage: None,
                        selected: false,
                    })
                    .collect();
                self.order.clear();
                self.moved = false;
            }
            Event::Measured(i, usage) => self.rows[i].usage = Some(usage),
            Event::ScanDone => self.scanning = false,
            Event::Cleaning(i) => {
                if let Screen::Cleaning { row, .. } = &mut self.screen {
                    *row = Some(i);
                }
            }
            Event::Cleaned(i, done, usage) => {
                if let Screen::Cleaning { report, .. } = &mut self.screen {
                    report.add(done);
                }
                self.rows[i].usage = Some(usage);
                self.rows[i].selected = false;
            }
            Event::CleanDone => {
                if let Screen::Cleaning { report, .. } = &mut self.screen {
                    self.screen = Screen::Done {
                        report: std::mem::take(report),
                        scroll: 0,
                    };
                }
            }
        }
        self.arrange();
    }

    pub fn on_key(&mut self, key: KeyEvent) -> Action {
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            return if key.code == KeyCode::Char('c') {
                Action::Quit
            } else {
                Action::None
            };
        }
        match &mut self.screen {
            Screen::List => self.on_list_key(key.code),
            Screen::Confirm { mode, scroll } => {
                match key.code {
                    KeyCode::Char('y') => return self.start_cleaning(),
                    KeyCode::Char('1') => *mode = Mode::Everything,
                    KeyCode::Char('2') => *mode = Mode::Incremental,
                    KeyCode::Tab => {
                        *mode = match mode {
                            Mode::Everything => Mode::Incremental,
                            Mode::Incremental => Mode::Everything,
                        }
                    }
                    KeyCode::Down => *scroll = scroll.saturating_add(1),
                    KeyCode::Up => *scroll = scroll.saturating_sub(1),
                    KeyCode::Esc | KeyCode::Char('n' | 'q') => self.screen = Screen::List,
                    _ => {}
                }
                Action::None
            }
            Screen::Cleaning { .. } => Action::None,
            Screen::Done { scroll, .. } => {
                match key.code {
                    KeyCode::Down => *scroll = scroll.saturating_add(1),
                    KeyCode::Up => *scroll = scroll.saturating_sub(1),
                    KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') => {
                        self.screen = Screen::List;
                    }
                    _ => {}
                }
                Action::None
            }
        }
    }

    fn start_cleaning(&mut self) -> Action {
        let Screen::Confirm { mode, .. } = self.screen else {
            return Action::None;
        };
        let jobs: Vec<Job> = self
            .chosen()
            .into_iter()
            .filter(|&i| self.rows[i].cleanable(mode) > 0)
            .map(|i| (i, self.rows[i].project.targets.clone()))
            .collect();
        if jobs.is_empty() {
            return Action::None;
        }
        self.progress = Arc::default();
        self.screen = Screen::Cleaning {
            row: None,
            expected: self.chosen_bytes(mode),
            report: Report::default(),
        };
        Action::Clean(jobs, mode)
    }

    fn on_list_key(&mut self, code: KeyCode) -> Action {
        match code {
            KeyCode::Char('q') | KeyCode::Esc => return Action::Quit,
            KeyCode::Char('c') if !self.chosen().is_empty() => {
                // Sizes may still be arriving. Pin the cursor to its project, so that
                // re-sorting cannot change what is about to be confirmed.
                self.moved = true;
                self.screen = Screen::Confirm {
                    mode: Mode::Everything,
                    scroll: 0,
                };
            }
            KeyCode::Down | KeyCode::Char('j') => self.move_by(1),
            KeyCode::Up | KeyCode::Char('k') => self.move_by(-1),
            KeyCode::PageDown => self.move_by(10),
            KeyCode::PageUp => self.move_by(-10),
            KeyCode::Home => self.move_by(isize::MIN),
            KeyCode::End => self.move_by(isize::MAX),
            KeyCode::Char(' ') => {
                if let Some(i) = self.current() {
                    let row = &mut self.rows[i];
                    row.selected = !row.selected && row.bytes() > 0;
                }
            }
            KeyCode::Char('a') => {
                let all = self.rows.iter().all(|r| r.selected || r.bytes() == 0);
                for row in &mut self.rows {
                    row.selected = !all && row.bytes() > 0;
                }
            }
            KeyCode::Char('s') => {
                self.sort = match self.sort {
                    Sort::Largest => Sort::Oldest,
                    Sort::Oldest => Sort::Name,
                    Sort::Name => Sort::Largest,
                };
                self.arrange();
            }
            KeyCode::Char('r') if !self.scanning => {
                self.scanning = true;
                return Action::Rescan;
            }
            _ => {}
        }
        Action::None
    }

    fn move_by(&mut self, step: isize) {
        let Some(last) = self.order.len().checked_sub(1) else {
            return;
        };
        let at = self.table.selected().unwrap_or(0);
        self.table
            .select(Some(at.saturating_add_signed(step).min(last)));
        self.moved = true;
    }

    /// Sorts the rows, keeping every project directly under the one it sits inside.
    fn arrange(&mut self) {
        let current = self.current();
        let mut children: Vec<Vec<usize>> = vec![Vec::new(); self.rows.len()];
        let mut top = Vec::new();
        for (i, row) in self.rows.iter().enumerate() {
            match row.project.parent {
                Some(parent) => children[parent].push(i),
                None => top.push(i),
            }
        }

        // A project ranks by the largest total or the oldest build of its whole group, so a
        // big worktree is not buried under a small parent. Children come after their parent
        // in `rows`, so going backwards sees them first.
        let mut bytes: Vec<u64> = self.rows.iter().map(Row::bytes).collect();
        let mut built: Vec<Option<SystemTime>> = self
            .rows
            .iter()
            .map(|r| r.usage.as_ref().and_then(|u| u.newest))
            .collect();
        for i in (0..self.rows.len()).rev() {
            if let Some(parent) = self.rows[i].project.parent {
                bytes[parent] += bytes[i];
                built[parent] = [built[parent], built[i]].into_iter().flatten().min();
            }
        }
        let name = |i: usize| self.rows[i].project.name.to_lowercase();
        let sort = |list: &mut Vec<usize>| match self.sort {
            Sort::Largest => list.sort_by_key(|&i| (Reverse(bytes[i]), name(i))),
            Sort::Oldest => list.sort_by_key(|&i| (built[i].is_none(), built[i], name(i))),
            Sort::Name => list.sort_by_key(|&i| name(i)),
        };

        sort(&mut top);
        children.iter_mut().for_each(sort);
        let mut order = Vec::with_capacity(self.rows.len());
        let mut next: Vec<usize> = top.into_iter().rev().collect();
        while let Some(i) = next.pop() {
            order.push(i);
            next.extend(children[i].iter().rev());
        }

        let kept = current
            .filter(|_| self.moved)
            .and_then(|c| order.iter().position(|&i| i == c));
        self.table
            .select((!order.is_empty()).then(|| kept.unwrap_or(0)));
        self.order = order;
    }
}
