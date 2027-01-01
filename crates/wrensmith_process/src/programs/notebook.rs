// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use super::Setup;
use super::courier::Courier;
use super::list::Protection;
use crate::ending::{Mark, one};
use crate::environment::Environment;
use crate::guard::ANSWER;
use crate::launch::{App, Blueprint, Input, Life, Output, spawn};
use crate::records::{Record, Recorded};

/// How long a start waits for its record. Both places answer in much less.
const LIMIT: Duration = Duration::from_secs(1);

/// Tells the guard and a file what runs, so that it can be ended when the app is gone.
#[derive(Debug)]
pub(super) struct Notebook {
    app: Option<Mark>,
    last: Vec<Recorded>,
    file: Option<Arc<Courier<Record>>>,
    guard: Option<Guard>,
}

/// Is the guard, as the app knows it. Asking it something never waits.
#[derive(Clone, Debug)]
pub(super) struct Guard {
    lines: Arc<Courier<Vec<Recorded>>>,
    /// The guard itself, or `None` in a test.
    life: Option<Arc<Life>>,
}

impl Notebook {
    pub(super) fn open(setup: &Setup, program: &App) -> Self {
        let app = one(std::process::id()).map(|row| row.mark);
        let guard = start_guard(setup, program)
            .inspect_err(|error| tracing::warn!(%error, "the guard did not start"))
            .ok();
        // Only here, so a list that is written late brings no folder back that is gone.
        if let Err(error) = std::fs::create_dir_all(&setup.records) {
            tracing::warn!(%error, "the folder for the list of programs was not made");
        }
        let notebook = Self::new(app, guard, setup.records.clone());
        // The guard has to show that it listens before the first program needs it.
        notebook.ask_the_guard();
        notebook
    }

    fn new(app: Option<Mark>, guard: Option<Guard>, records: PathBuf) -> Self {
        let file = Courier::new("list of programs", move |record: Record| {
            // A disk that is full can have room later, so the thread goes on.
            if let Err(error) = record.save(&records) {
                tracing::warn!(%error, "the list of programs could not be written");
            }
            Ok(())
        })
        .inspect_err(|error| tracing::warn!(%error, "the list of programs is not written"))
        .ok()
        .map(Arc::new);
        Self {
            app,
            last: Vec::new(),
            file,
            guard,
        }
    }

    /// Says what runs now. Nothing happens when that is what it said before.
    pub(super) fn write(&mut self, programs: Vec<Recorded>) {
        if programs == self.last {
            return;
        }
        if let Some(guard) = &self.guard {
            guard.lines.give(programs.clone());
        }
        // The file has to say which app it is of. The guard knows that by its pipe.
        if let (Some(file), Some(app)) = (&self.file, self.app) {
            file.give(Record::new(app, programs.clone()));
        }
        self.last = programs;
    }

    pub(super) fn guard(&self) -> Option<Guard> {
        self.guard.clone()
    }

    /// Gives the guard the last list again, because its answer shows that it still listens.
    pub(super) fn ask_the_guard(&self) {
        if let Some(guard) = &self.guard {
            guard.lines.give(self.last.clone());
        }
    }

    /// Returns what waits until the last list has arrived. The wait needs no lock on the list.
    pub(super) fn delivery(&self) -> Delivery {
        Delivery {
            guard: self.guard.as_ref().map(|guard| Arc::clone(&guard.lines)),
            file: self.file.clone(),
        }
    }

    /// Writes the file from now on only after a while, as a slow disk does.
    #[cfg(test)]
    pub(super) fn write_slowly(&mut self, records: PathBuf, pause: Duration) {
        let slow = Courier::new("slow list of programs", move |record: Record| {
            std::thread::sleep(pause);
            record.save(&records)
        });
        self.file = Some(Arc::new(slow.expect("a thread")));
    }
}

impl Guard {
    pub(super) fn protection(&self) -> Protection {
        let lives = self.life.as_ref().is_none_or(|life| life.ended().is_none());
        if lives && self.lines.works(LIMIT) {
            Protection::Guard
        } else {
            Protection::NextStart
        }
    }
}

fn tell(guard: &mut impl Write, programs: &[Recorded]) -> io::Result<()> {
    let mut line = serde_json::to_vec(programs)?;
    line.push(b'\n');
    guard.write_all(&line)
}

/// Waits until the guard says that it has a list.
///
/// The pipe alone proves nothing, because it takes many lists that nobody reads.
fn hear(guard: &mut impl Read) -> io::Result<()> {
    let mut answer = [0];
    guard.read_exact(&mut answer)?;
    if answer == [ANSWER] {
        Ok(())
    } else {
        Err(io::Error::other("the guard says something else"))
    }
}

/// Is a list on its way to the guard and the file.
pub(super) struct Delivery {
    guard: Option<Arc<Courier<Vec<Recorded>>>>,
    file: Option<Arc<Courier<Record>>>,
}

impl Delivery {
    /// Waits a short time until the guard and the file have the last list.
    pub(super) fn wait(self) {
        if self.guard.is_some_and(|guard| !guard.wait(LIMIT)) {
            tracing::warn!("the guard does not listen");
        }
        if self.file.is_some_and(|file| !file.wait(LIMIT)) {
            tracing::warn!("the list of programs takes long to write");
        }
    }
}

/// Starts the app a second time, to end the programs when this one is gone.
fn start_guard(setup: &Setup, app: &App) -> io::Result<Guard> {
    let mut started = spawn(
        &Blueprint {
            program: app.place(),
            arguments: vec![crate::guard::GUARDS.into()],
            // It is the app itself, so inside an `AppImage` it needs the libraries of that.
            environment: Environment::clone(&setup.environment),
            folder: "/".into(),
            input: Input::Open,
            output: Output::Direct,
            errors: Output::Ignore,
        },
        app,
        Box::new(|| {}),
        // It ends by itself with the app, because the app has the other end of its input.
        &|_| Ok(()),
        &|| true,
    )?;
    let mut pipe = started
        .input
        .take()
        .ok_or_else(|| io::Error::other("the guard has no input"))?;
    let mut answers = started
        .output
        .take_pipe()
        .ok_or_else(|| io::Error::other("the guard has no output"))?;
    let lines = Courier::with_answers(
        "guard",
        move |programs: Vec<Recorded>| tell(&mut pipe, &programs),
        move || hear(&mut answers),
    )?;
    Ok(Guard {
        lines: Arc::new(lines),
        life: Some(started.life),
    })
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;
    use crate::ending::Kin;

    fn programs(id: u32) -> Vec<Recorded> {
        vec![Recorded::new("tool", &Kin::new(id, true, []))]
    }

    fn notebook(app: Option<Mark>) -> (Notebook, mpsc::Receiver<Vec<Recorded>>) {
        let (tell, told) = mpsc::channel();
        let lines = Courier::new("test", move |list| {
            tell.send(list).map_err(io::Error::other)
        })
        .expect("a thread");
        let guard = Guard {
            lines: Arc::new(lines),
            life: None,
        };
        let folder = std::env::temp_dir().join("wrensmith-no-such-folder");
        (Notebook::new(app, Some(guard), folder), told)
    }

    #[test]
    fn the_guard_hears_it_also_when_the_app_does_not_know_itself() {
        let (mut notebook, told) = notebook(None);
        notebook.write(programs(5));
        notebook.delivery().wait();
        assert_eq!(told.try_recv(), Ok(programs(5)));
        let guard = notebook.guard().expect("a guard");
        assert_eq!(guard.protection(), Protection::Guard);
    }

    #[test]
    fn only_the_answer_of_the_guard_counts() {
        for (answers, listens) in [(&b"."[..], true), (b"", false), (b"x", false)] {
            assert_eq!(hear(&mut { answers }).is_ok(), listens, "{answers:?}");
        }
    }

    /// An idle guard is asked now and then, so one that stops later is noticed too.
    #[test]
    fn the_guard_is_asked_again_with_the_same_list() {
        let (mut notebook, told) = notebook(None);
        notebook.write(programs(5));
        notebook.delivery().wait();
        notebook.ask_the_guard();
        notebook.delivery().wait();
        assert_eq!(
            told.try_iter().collect::<Vec<_>>(),
            [programs(5), programs(5)]
        );
    }

    #[test]
    fn the_same_list_is_written_once() {
        let (mut notebook, told) = notebook(None);
        for id in [5, 5, 6, 6, 5] {
            notebook.write(programs(id));
            notebook.delivery().wait();
        }
        drop(notebook);
        let heard: Vec<_> = told.iter().collect();
        assert_eq!(heard, [programs(5), programs(6), programs(5)]);
    }
}
