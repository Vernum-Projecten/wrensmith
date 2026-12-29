// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use super::Setup;
use super::courier::Courier;
use super::list::Protection;
use crate::ending::{Mark, one};
use crate::environment::Environment;
use crate::launch::{Blueprint, Input, Life, Output, spawn};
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

#[derive(Debug)]
struct Guard {
    lines: Arc<Courier<Vec<Recorded>>>,
    /// The guard itself, or `None` in a test.
    life: Option<Arc<Life>>,
}

impl Notebook {
    pub(super) fn open(setup: &Setup) -> Self {
        let app = one(std::process::id()).map(|row| row.mark);
        let guard = start_guard(setup)
            .inspect_err(|error| tracing::warn!(%error, "the guard did not start"))
            .ok();
        Self::new(app, guard, setup.records.clone())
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

    /// Returns what waits until the last list has arrived. The wait needs no lock on the list.
    pub(super) fn delivery(&self) -> Delivery {
        Delivery {
            guard: self.guard.as_ref().map(|guard| Arc::clone(&guard.lines)),
            file: self.file.clone(),
        }
    }

    pub(super) fn protection(&self) -> Protection {
        let guards = self.guard.as_ref().is_some_and(|guard| {
            let lives = guard
                .life
                .as_ref()
                .is_none_or(|life| life.ended().is_none());
            lives && guard.lines.works()
        });
        if guards {
            Protection::Guard
        } else {
            Protection::NextStart
        }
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
fn start_guard(setup: &Setup) -> io::Result<Guard> {
    use std::io::Write as _;
    // An app that forgets `stand_when_asked` would otherwise start itself for ever.
    if std::env::args_os().any(|argument| argument == crate::guard::ARGUMENT) {
        return Err(io::Error::other("this process was started to be the guard"));
    }
    let mut started = spawn(
        Blueprint {
            program: setup.app.clone(),
            arguments: vec![crate::guard::ARGUMENT.into()],
            // It is the app itself, so inside an `AppImage` it needs the libraries of that.
            environment: Environment::clone(&setup.environment),
            folder: "/".into(),
            input: Input::Open,
            output: Output::Ignore,
            errors: Output::Ignore,
        },
        Box::new(|| {}),
    )?;
    let mut pipe = started
        .input
        .take()
        .ok_or_else(|| io::Error::other("the guard has no input"))?;
    let lines = Courier::new("guard", move |programs: Vec<Recorded>| {
        let mut line = serde_json::to_vec(&programs)?;
        line.push(b'\n');
        pipe.write_all(&line)
    })?;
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
        assert_eq!(notebook.protection(), Protection::Guard);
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
