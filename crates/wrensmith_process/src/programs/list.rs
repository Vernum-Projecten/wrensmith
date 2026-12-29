// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeMap;
use std::io;
#[cfg(unix)]
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use super::Setup;
#[cfg(unix)]
use super::notebook::Notebook;
use crate::launch::{Blueprint, EndError, Life, Stage, Started, spawn};
#[cfg(unix)]
use crate::records::Recorded;

/// How long the end of the app waits for a program that is still being started.
const STARTING: Duration = Duration::from_secs(5);
/// How often to look for new children of the programs that run.
#[cfg(unix)]
const LOOK: Duration = Duration::from_secs(5);

/// Says what ends the programs when the app itself is killed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Protection {
    /// The system does it, on Windows.
    System,
    /// Our guard does it, on macOS and Linux.
    Guard,
    /// Nothing does it, because the guard did not start, is gone or does not listen. The next
    /// start of the app finds what was left.
    NextStart,
}

type OnChange = Box<dyn Fn() + Send + Sync>;

/// Knows every program that runs.
///
/// `Arc<List>` is held by the app. A program that runs only holds a weak one.
#[derive(Debug)]
pub(super) struct List {
    state: Mutex<State>,
    /// A start is over.
    started: Condvar,
    /// Wakes the thread that looks for new children. The thread ends with the list.
    #[cfg(unix)]
    wake: SyncSender<()>,
}

#[derive(Debug)]
struct State {
    closing: bool,
    next: u64,
    /// Starts that the system is busy with. They are not in `programs` yet.
    starting: usize,
    programs: BTreeMap<u64, Entry>,
    #[cfg(windows)]
    adopted: BTreeMap<u64, Weak<crate::ending::AdoptingJob>>,
    #[cfg(unix)]
    notebook: Notebook,
}

#[derive(Debug)]
struct Entry {
    #[cfg(unix)]
    name: String,
    life: Arc<Life>,
}

impl List {
    #[cfg_attr(
        windows,
        expect(clippy::unnecessary_wraps, reason = "macOS and Linux start a thread")
    )]
    pub(super) fn open(setup: &Setup) -> io::Result<Arc<Self>> {
        #[cfg(windows)]
        let _: &Setup = setup;
        #[cfg(unix)]
        let (wake, woken) = sync_channel(1);
        let list = Arc::new(Self {
            state: Mutex::new(State {
                closing: false,
                next: 0,
                starting: 0,
                programs: BTreeMap::new(),
                #[cfg(windows)]
                adopted: BTreeMap::new(),
                #[cfg(unix)]
                notebook: Notebook::open(setup),
            }),
            started: Condvar::new(),
            #[cfg(unix)]
            wake,
        });
        #[cfg(unix)]
        {
            let theirs = Arc::downgrade(&list);
            std::thread::Builder::new()
                .name("children".into())
                .spawn(move || look_for_children(&theirs, &woken))?;
        }
        Ok(list)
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
        self.lock().notebook.protection()
    }

    /// Starts a program and keeps it in the list. Returns `None` when the app is closing.
    pub(super) fn launch(
        self: &Arc<Self>,
        name: &str,
        blueprint: Blueprint,
    ) -> io::Result<Option<Started>> {
        self.launch_with(name, |on_change| spawn(blueprint, on_change))
    }

    /// Counts the start, does it, and writes down what came of it.
    ///
    /// The list is free during the start itself, which can take long for a program on a disk
    /// that does not answer. [`List::end_all`] waits for the count, and a program that starts
    /// too late is ended here.
    fn launch_with(
        self: &Arc<Self>,
        name: &str,
        start: impl FnOnce(OnChange) -> io::Result<Started>,
    ) -> io::Result<Option<Started>> {
        let number = {
            let mut state = self.lock();
            if state.closing {
                return Ok(None);
            }
            state.starting = state.starting.saturating_add(1);
            state.take_number()
        };
        let started = start(self.tells(number));
        let mut state = self.lock();
        if let Ok(started) = &started {
            Self::keep(&mut state, number, name, &started.life);
        }
        state.starting = state.starting.saturating_sub(1);
        let closing = state.closing;
        drop(state);
        self.started.notify_all();
        let started = started?;
        if closing {
            started.life.end(Duration::ZERO).map_err(io::Error::other)?;
            return Ok(None);
        }
        self.wait_until_written();
        Ok(Some(started))
    }

    /// Keeps a program that the terminal started.
    #[cfg(unix)]
    pub(super) fn adopt(self: &Arc<Self>, name: &str, id: u32) -> io::Result<Arc<Life>> {
        let mut state = self.lock();
        let number = state.take_number();
        let life = crate::launch::adopt(id, self.tells(number))?;
        Self::keep(&mut state, number, name, &life);
        let closing = state.closing;
        drop(state);
        if closing {
            life.end(Duration::ZERO).map_err(io::Error::other)?;
        }
        self.wait_until_written();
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

    fn keep(state: &mut State, number: u64, name: &str, life: &Arc<Life>) {
        #[cfg(windows)]
        let _: &str = name;
        // One that is gone told so before it was in the list, and will not say it again.
        if !matches!(life.stage(), Stage::Gone(_)) {
            state.programs.insert(
                number,
                Entry {
                    #[cfg(unix)]
                    name: name.into(),
                    life: Arc::clone(life),
                },
            );
        }
        state.write_down();
    }

    fn tells(self: &Arc<Self>, number: u64) -> OnChange {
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
        state.write_down();
    }

    /// Makes a start known to the guard and the file before the caller goes on.
    #[cfg(unix)]
    fn wait_until_written(&self) {
        // A full channel means that the thread is awake already.
        if self.wake.try_send(()).is_err() {
            tracing::trace!("the thread for children is awake");
        }
        let delivery = self.lock().notebook.delivery();
        delivery.wait();
    }

    #[cfg(windows)]
    #[expect(clippy::unused_self, reason = "macOS and Linux need it")]
    fn wait_until_written(&self) {}

    /// Ends every program at the same time, and lets nothing start any more.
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
        let mut result = Ok(());
        std::thread::scope(|scope| {
            let ends: Vec<_> = lives
                .iter()
                .map(|life| scope.spawn(move || life.end(limit)))
                .collect();
            for end in ends {
                let end = end.join().unwrap_or(Err(EndError::StillRunning));
                result = std::mem::replace(&mut result, Ok(())).and(end.map(drop));
            }
        });
        // A start that comes back now ends its own program.
        #[cfg_attr(windows, expect(unused_mut, reason = "macOS and Linux write it down"))]
        let (mut state, late) = self
            .started
            .wait_timeout_while(self.lock(), STARTING, |state| state.starting > 0)
            .unwrap_or_else(PoisonError::into_inner);
        #[cfg(unix)]
        {
            state
                .programs
                .retain(|_, entry| !matches!(entry.life.stage(), Stage::Gone(_)));
            state.write_down();
            let delivery = state.notebook.delivery();
            drop(state);
            delivery.wait();
        }
        #[cfg(windows)]
        drop(state);
        if late.timed_out() {
            return result.and(Err(EndError::StillRunning));
        }
        result
    }
}

impl State {
    fn take_number(&mut self) -> u64 {
        self.next = self.next.saturating_add(1);
        self.next
    }

    #[cfg(unix)]
    fn write_down(&mut self) {
        let programs = self
            .programs
            .values()
            .map(|entry| Recorded::new(&entry.name, &entry.life.kin()))
            .collect();
        self.notebook.write(programs);
    }

    #[cfg(windows)]
    #[expect(clippy::unused_self, reason = "macOS and Linux need it")]
    fn write_down(&mut self) {}
}

/// Finds the children of all programs now and then, with one list of processes for all.
///
/// A child that makes a session for itself is only known while its parent lives. And the next
/// start of the app only knows what the file says. The thread sleeps while nothing runs.
#[cfg(unix)]
fn look_for_children(list: &Weak<List>, woken: &Receiver<()>) {
    let mut busy = false;
    loop {
        let waited = if busy {
            woken.recv_timeout(LOOK)
        } else {
            woken.recv().map_err(|_gone| RecvTimeoutError::Disconnected)
        };
        if waited == Err(RecvTimeoutError::Disconnected) {
            return;
        }
        let Some(list) = list.upgrade() else { return };
        busy = !list.lock().programs.is_empty();
        if busy && waited == Err(RecvTimeoutError::Timeout) {
            list.look();
        }
    }
}

#[cfg(unix)]
impl List {
    fn look(&self) {
        let lives: Vec<Arc<Life>> = self
            .lock()
            .programs
            .values()
            .map(|entry| Arc::clone(&entry.life))
            .collect();
        match crate::ending::since(std::time::Instant::now()) {
            Ok(table) => {
                for life in &lives {
                    life.kin().update_from(&table);
                }
                self.lock().write_down();
            }
            Err(error) => tracing::warn!(%error, "the processes cannot be listed"),
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::sync::mpsc;
    use std::thread;

    use super::*;
    use crate::Environment;
    use crate::launch::{Input, Output};

    fn sleeps() -> Blueprint {
        Blueprint {
            program: "/bin/sleep".into(),
            arguments: vec!["1000".into()],
            environment: Environment::default(),
            folder: "/".into(),
            input: Input::Nothing,
            output: Output::Ignore,
            errors: Output::Ignore,
        }
    }

    #[test]
    fn a_start_that_hangs_does_not_stop_the_others() {
        const LONG: Duration = Duration::from_secs(60);
        let folder = tempfile::tempdir().expect("a folder");
        let setup = Setup::new(
            Environment::default(),
            "/no/such/guard".into(),
            folder.path().join("records"),
        );
        let list = List::open(&setup).expect("a list");
        let (begins, begun) = mpsc::channel();
        let (go_on, gate) = mpsc::channel::<()>();
        let theirs = Arc::clone(&list);
        let slow = thread::spawn(move || {
            theirs.launch_with("slow", |on_change| {
                begins.send(()).map_err(io::Error::other)?;
                gate.recv_timeout(LONG).map_err(io::Error::other)?;
                spawn(sleeps(), on_change)
            })
        });
        begun.recv_timeout(LONG).expect("a start that hangs");

        let (tell, told) = mpsc::channel();
        let theirs = Arc::clone(&list);
        thread::spawn(move || {
            let started = theirs.launch("other", sleeps());
            let protection = theirs.protection();
            tell.send((started, protection))
        });
        let (other, protection) = told.recv_timeout(LONG / 2).expect("no wait for the other");
        let other = other.expect("a start").expect("a program");
        assert_eq!(protection, Protection::NextStart);

        // The app closes while the slow one still starts. It must not stay behind.
        let theirs = Arc::clone(&list);
        let closing = thread::spawn(move || theirs.end_all(Duration::ZERO));
        assert!(other.life.wait(LONG).is_some());
        go_on.send(()).expect("a start that waits");
        assert!(closing.join().expect("no panic").is_ok());
        let slow = slow.join().expect("no panic").expect("a start");
        assert!(slow.is_none());
        assert!(matches!(list.launch("late", sleeps()), Ok(None)));
    }
}
