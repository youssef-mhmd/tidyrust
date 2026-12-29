//! Slow work, done away from the interface. Results come back as events.
use crate::clean::{Mode, Report, clean};
use crate::find::{Project, find_projects};
use crate::measure::{Usage, measure_all};
use rayon::prelude::*;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::sync::mpsc::{Receiver, channel};
use std::thread;

#[derive(Debug)]
pub enum Event {
    Found(Vec<Project>),
    /// The project at this index has been measured.
    Measured(usize, Usage),
    ScanDone,
    /// Cleaning has moved on to the project at this index.
    Cleaning(usize),
    /// That project is done; the usage is what is left of it.
    Cleaned(usize, Report, Usage),
    CleanDone,
}

/// A project's index and its build folders.
pub type Job = (usize, Vec<PathBuf>);

/// Finds the projects first, so they can be shown, then measures them all.
///
/// Each scan has its own channel: dropping it is enough to forget an earlier scan. That is
/// also why failed sends are ignored here.
pub fn scan(root: PathBuf) -> Receiver<Event> {
    let (events, receiver) = channel();
    thread::spawn(move || {
        let projects = find_projects(&root);
        let _ = events.send(Event::Found(projects.clone()));
        projects.par_iter().enumerate().for_each(|(i, project)| {
            let _ = events.send(Event::Measured(i, measure_all(&project.targets)));
        });
        let _ = events.send(Event::ScanDone);
    });
    receiver
}

/// Cleans one project after another. `progress` counts the bytes freed so far.
pub fn clean_all(jobs: Vec<Job>, mode: Mode, progress: Arc<AtomicU64>) -> Receiver<Event> {
    let (events, receiver) = channel();
    thread::spawn(move || {
        for (i, targets) in jobs {
            let _ = events.send(Event::Cleaning(i));
            let mut report = Report::default();
            for target in &targets {
                match clean(target, mode, &progress) {
                    Ok(done) => report.add(done),
                    Err(e) => report.failed.push((target.clone(), e.to_string())),
                }
            }
            let _ = events.send(Event::Cleaned(i, report, measure_all(&targets)));
        }
        let _ = events.send(Event::CleanDone);
    });
    receiver
}
