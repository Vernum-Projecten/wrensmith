// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeMap;
use std::io;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use super::Setup;
use crate::launch::{Blueprint, EndError, Life, Stage, Started, spawn};
#[cfg(unix)]
use crate::{
    ending::{Mark, one},
    environment::Environment,
    launch::{Input, Output, PipeWriter},
    records::{Record, Recorded},
};

/// Says what ends the programs when the app itself is killed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Protection {
    /// The system does it, on Windows.
    System,
    /// Our guard does it, on macOS and Linux.
    Guard,
    /// Nothing does it, because the guard did not start or is gone. The next start of the app
    /// finds what was left.
    NextStart,
}

/// Knows every program that runs.
///
/// `Arc<List>` is held by the app. A program that runs only holds a weak one.
#[derive(Debug)]
pub(super) struct List {
    state: Mutex<State>,
    #[cfg(unix)]
    records: std::path::PathBuf,
}

#[derive(Debug, Default)]
struct State {
    closing: bool,
    next: u64,
    programs: BTreeMap<u64, Entry>,
    #[cfg(windows)]
    adopted: BTreeMap<u64, Weak<crate::ending::AdoptingJob>>,
    #[cfg(unix)]
    app: Option<Mark>,
    #[cfg(unix)]
    guard: Option<(Started, PipeWriter)>,
}

#[derive(Debug)]
struct Entry {
    #[cfg(unix)]
    name: String,
    life: Arc<Life>,
}

impl List {
    pub(super) fn open(setup: &Setup) -> Arc<Self> {
        #[cfg(windows)]
        let _: &Setup = setup;
        Arc::new(Self {
            state: Mutex::new(State {
                #[cfg(unix)]
                app: one(std::process::id()).map(|row| row.mark),
                #[cfg(unix)]
                guard: start_guard(setup)
                    .inspect_err(|error| tracing::warn!(%error, "the guard did not start"))
                    .ok(),
                ..State::default()
            }),
            #[cfg(unix)]
            records: setup.records.clone(),
        })
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    #[cfg(windows)]
    #[expect(
        clippy::unused_self,
        reason = "macOS and Linux have to look at the guard"
    )]
    pub(super) fn protection(&self) -> Protection {
        Protection::System
    }

    #[cfg(unix)]
    pub(super) fn protection(&self) -> Protection {
        let state = self.lock();
        match &state.guard {
            Some((guard, _)) if guard.life.ended().is_none() => Protection::Guard,
            _ => Protection::NextStart,
        }
    }

    /// Starts a program and keeps it in the list. Returns `None` when the app is closing.
    ///
    /// The list stays locked during the start, so that no program can slip past
    /// [`List::end_all`].
    pub(super) fn launch(
        self: &Arc<Self>,
        name: &str,
        blueprint: Blueprint,
    ) -> io::Result<Option<Started>> {
        let mut state = self.lock();
        if state.closing {
            return Ok(None);
        }
        let number = state.take_number();
        let started = spawn(blueprint, self.tells(number))?;
        self.keep(&mut state, number, name, Arc::clone(&started.life));
        Ok(Some(started))
    }

    /// Keeps a program that the terminal started.
    #[cfg(unix)]
    pub(super) fn adopt(self: &Arc<Self>, name: &str, id: u32) -> io::Result<Arc<Life>> {
        let mut state = self.lock();
        let number = state.take_number();
        let life = crate::launch::adopt(id, self.tells(number))?;
        self.keep(&mut state, number, name, Arc::clone(&life));
        let closing = state.closing;
        drop(state);
        if closing {
            life.end(Duration::ZERO).map_err(io::Error::other)?;
        }
        Ok(life)
    }

    /// Keeps a program that the terminal started.
    #[cfg(windows)]
    pub(super) fn adopt(
        &self,
        process: std::os::windows::io::RawHandle,
    ) -> io::Result<Arc<crate::ending::AdoptingJob>> {
        let mut state = self.lock();
        let number = state.take_number();
        let job = Arc::new(crate::ending::AdoptingJob::around(process)?);
        if state.closing {
            job.end();
        }
        state.adopted.retain(|_, job| job.strong_count() > 0);
        state.adopted.insert(number, Arc::downgrade(&job));
        Ok(job)
    }

    fn keep(&self, state: &mut State, number: u64, name: &str, life: Arc<Life>) {
        #[cfg(windows)]
        let _: &str = name;
        // It can be over already. Then `changed` waits for this lock and takes it out.
        state.programs.insert(
            number,
            Entry {
                #[cfg(unix)]
                name: name.into(),
                life,
            },
        );
        self.write_down(state);
    }

    fn tells(self: &Arc<Self>, number: u64) -> Box<dyn Fn() + Send + Sync> {
        let list: Weak<Self> = Arc::downgrade(self);
        Box::new(move || {
            if let Some(list) = list.upgrade() {
                list.changed(number);
            }
        })
    }

    fn changed(&self, number: u64) {
        let mut state = self.lock();
        let gone = state
            .programs
            .get(&number)
            .is_some_and(|entry| matches!(entry.life.stage(), Stage::Gone(_)));
        if gone {
            state.programs.remove(&number);
        }
        self.write_down(&mut state);
    }

    /// Tells the guard and the file what runs now.
    #[cfg(unix)]
    fn write_down(&self, state: &mut State) {
        use std::io::Write as _;
        let Some(app) = state.app else { return };
        let programs = state
            .programs
            .values()
            .map(|entry| Recorded::new(&entry.name, &entry.life.kin()))
            .collect();
        let record = Record::new(app, programs);
        if let Some((_, pipe)) = &mut state.guard {
            let told = serde_json::to_vec(&record)
                .map_err(io::Error::from)
                .and_then(|mut line| {
                    line.push(b'\n');
                    pipe.write_all(&line)
                });
            if let Err(error) = told {
                tracing::warn!(%error, "the guard is gone");
                state.guard = None;
            }
        }
        if let Err(error) = record.save(&self.records) {
            tracing::warn!(%error, "the list of programs could not be written");
        }
    }

    #[cfg(windows)]
    #[expect(clippy::unused_self, reason = "macOS and Linux need it")]
    fn write_down(&self, _state: &mut State) {}

    pub(super) fn end_all(&self, limit: Duration) -> Result<(), EndError> {
        let lives: Vec<Arc<Life>> = {
            let mut state = self.lock();
            state.closing = true;
            #[cfg(windows)]
            for job in state.adopted.values().filter_map(Weak::upgrade) {
                job.end();
            }
            state
                .programs
                .values()
                .map(|entry| Arc::clone(&entry.life))
                .collect()
        };
        std::thread::scope(|scope| {
            let ends: Vec<_> = lives
                .iter()
                .map(|life| scope.spawn(move || life.end(limit)))
                .collect();
            let mut result = Ok(());
            for end in ends {
                let end = end.join().unwrap_or(Err(EndError::StillRunning));
                result = result.and(end.map(drop));
            }
            result
        })
    }
}

impl State {
    fn take_number(&mut self) -> u64 {
        self.next = self.next.saturating_add(1);
        self.next
    }
}

/// Starts the app a second time, to end the programs when this one is gone.
#[cfg(unix)]
fn start_guard(setup: &Setup) -> io::Result<(Started, PipeWriter)> {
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
    let pipe = started
        .input
        .take()
        .ok_or_else(|| io::Error::other("the guard has no input"))?;
    Ok((started, pipe))
}
