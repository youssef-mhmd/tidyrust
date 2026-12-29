//! Slow work, done away from the interface. Results come back as events.
use crate::find::{Project, find_projects};
use crate::measure::{Usage, measure_all};
use rayon::prelude::*;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::thread;

#[derive(Debug)]
pub enum Event {
    Found(Vec<Project>),
    /// The project at this index has been measured.
    Measured(usize, Usage),
    ScanDone,
}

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
