// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeMap;
use std::io;
#[cfg(unix)]
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;
#[cfg(unix)]
use std::time::Instant;

use super::Setup;
#[cfg(unix)]
use super::notebook::{Guard, Notebook};
#[cfg(unix)]
use crate::launch::spawn_in_terminal;
use crate::launch::{App, Blueprint, EndError, GoesOn, Known, Life, Stage, Started, spawn};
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
    ///
    /// It answered the last list of programs within a second, or got it less than a second ago.
    /// While programs run it is asked again every 5 seconds.
    Guard,
    /// Nothing does it, because the guard did not start, is gone or does not answer. The next
    /// start of the app finds what was left. A guard that answers later counts again.
    NextStart,
}

type OnChange = Box<dyn Fn() + Send + Sync>;

/// Knows every program that runs.
///
/// `Arc<List>` is held by the app. A program that runs only holds a weak one.
///
/// Nobody waits for a process, a disk or a pipe while holding `state`.
#[derive(Debug)]
pub(super) struct List {
    /// The program file of the app.
    app: App,
    state: Mutex<State>,
    /// A start is over, and a program that came too late is ended.
    started: Condvar,
    /// Whoever writes takes this first and `state` after it, so the newest list comes last.
    #[cfg(unix)]
    notebook: Mutex<Notebook>,
    /// The same guard as in `notebook`, for a question that may not wait.
    #[cfg(unix)]
    guard: Option<Guard>,
    /// Wakes the thread that looks for new children. The thread ends with the list.
    #[cfg(unix)]
    wake: SyncSender<()>,
}

#[derive(Debug)]
struct State {
    closing: bool,
    next: u64,
    /// Starts that are not over. See [`Starting`].
    starting: usize,
    programs: BTreeMap<u64, Entry>,
    #[cfg(windows)]
    adopted: BTreeMap<u64, Weak<crate::ending::AdoptingJob>>,
}

/// Counts one start until it is dropped, so that [`List::end_all`] waits for it.
struct Starting<'a> {
    list: &'a List,
    number: u64,
}

impl Drop for Starting<'_> {
    fn drop(&mut self) {
        let mut state = self.list.lock();
        state.starting = state.starting.saturating_sub(1);
        drop(state);
        self.list.started.notify_all();
    }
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
        let app = App::at(&setup.app);
        #[cfg(unix)]
        let app = app.with_limit(setup.start_limit);
        #[cfg(unix)]
        let (wake, woken) = sync_channel(1);
        #[cfg(unix)]
        let notebook = Notebook::open(setup, &app);
        let list = Arc::new(Self {
            app,
            state: Mutex::new(State {
                closing: false,
                next: 0,
                starting: 0,
                programs: BTreeMap::new(),
                #[cfg(windows)]
                adopted: BTreeMap::new(),
            }),
            started: Condvar::new(),
            #[cfg(unix)]
            guard: notebook.guard(),
            #[cfg(unix)]
            notebook: Mutex::new(notebook),
            #[cfg(unix)]
            wake,
        });
        #[cfg(unix)]
        {
            let theirs = Arc::downgrade(&list);
            std::thread::Builder::new()
                .name("children".into())
                .spawn(move || {
                    now_and_then(&woken, LOOK, |due| Some(theirs.upgrade()?.look_when(due)));
                })?;
        }
        Ok(list)
    }

    pub(super) fn app(&self) -> &App {
        &self.app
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
        self.guard
            .as_ref()
            .map_or(Protection::NextStart, Guard::protection)
    }

    /// Starts a program and keeps it in the list. Returns `None` when the app is closing.
    pub(super) fn launch(
        self: &Arc<Self>,
        name: &str,
        blueprint: &Blueprint,
        goes_on: GoesOn<'_>,
    ) -> io::Result<Option<Started>> {
        self.launch_with(name, |on_change, known| {
            spawn(blueprint, &self.app, on_change, known, goes_on)
        })
    }

    /// Does the same for a program whose input and output is a terminal.
    #[cfg(unix)]
    pub(super) fn launch_in_terminal(
        self: &Arc<Self>,
        name: &str,
        blueprint: &Blueprint,
        terminal: &std::os::fd::OwnedFd,
    ) -> io::Result<Option<Started>> {
        self.launch_with(name, |on_change, known| {
            spawn_in_terminal(blueprint, &self.app, terminal, on_change, known)
        })
    }

    fn starting(&self, state: &mut State) -> Starting<'_> {
        state.starting = state.starting.saturating_add(1);
        state.next = state.next.saturating_add(1);
        Starting {
            list: self,
            number: state.next,
        }
    }

    /// Counts the start, writes it down, and lets it go.
    ///
    /// The guard and the file know the process before there is a program in it, so an app that is
    /// killed at any moment leaves nothing that nobody knows.
    ///
    /// The list is free during the start itself, which can take long for a program on a disk
    /// that does not answer. [`List::end_all`] waits for the count, and a program that starts
    /// too late is ended before the count goes down.
    fn launch_with(
        self: &Arc<Self>,
        name: &str,
        start: impl FnOnce(OnChange, Known<'_>) -> io::Result<Started>,
    ) -> io::Result<Option<Started>> {
        let starting = {
            let mut state = self.lock();
            if state.closing {
                return Ok(None);
            }
            self.starting(&mut state)
        };
        let number = starting.number;
        let known = |life: &Arc<Life>| {
            if self.keep(number, name, life) {
                return Err(io::Error::other("the app is closing"));
            }
            self.wait_until_written();
            Ok(())
        };
        match start(self.tells(number), &known) {
            Ok(started) => Ok(Some(started)),
            // Whoever closes the app ended it, or `known` did.
            Err(_) if self.lock().closing => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Keeps a program that the terminal started.
    #[cfg(windows)]
    pub(super) fn adopt(
        &self,
        process: std::os::windows::io::RawHandle,
        id: u32,
    ) -> io::Result<Arc<crate::ending::AdoptingJob>> {
        let mut state = self.lock();
        state.next = state.next.saturating_add(1);
        let number = state.next;
        let job = Arc::new(crate::ending::AdoptingJob::around(process, id)?);
        if state.closing {
            job.end();
        }
        state.adopted.retain(|_, job| job.strong_count() > 0);
        state.adopted.insert(number, Arc::downgrade(&job));
        Ok(job)
    }

    /// Puts a program in the list, and says whether the app is closing.
    fn keep(&self, number: u64, name: &str, life: &Arc<Life>) -> bool {
        #[cfg(windows)]
        let _: &str = name;
        let mut state = self.lock();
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
        let closing = state.closing;
        drop(state);
        self.write_down();
        closing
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
        drop(state);
        self.write_down();
    }

    /// Makes a start known to the guard and the file before the caller goes on.
    #[cfg(unix)]
    fn wait_until_written(&self) {
        // A full channel means that the thread is awake already.
        if self.wake.try_send(()).is_err() {
            tracing::trace!("the thread for children is awake");
        }
        let delivery = self.notebook().delivery();
        delivery.wait();
    }

    #[cfg(unix)]
    fn notebook(&self) -> MutexGuard<'_, Notebook> {
        self.notebook.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Tells the guard and the file what runs now.
    ///
    /// The processes of a program can be out of reach while someone looks for them, so this can
    /// take some time. Only others who write wait for it.
    #[cfg(unix)]
    fn write_down(&self) {
        let mut notebook = self.notebook();
        let programs: Vec<(String, Arc<Life>)> = self
            .lock()
            .programs
            .values()
            .map(|entry| (entry.name.clone(), Arc::clone(&entry.life)))
            .collect();
        let programs = programs
            .iter()
            .map(|(name, life)| Recorded::new(name, &life.kin()))
            .collect();
        notebook.write(programs);
    }

    #[cfg(windows)]
    #[expect(clippy::unused_self, reason = "macOS and Linux need it")]
    fn write_down(&self) {}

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
        // A start that comes back now ends its own program, and counts until that is done.
        let (mut state, late) = self
            .started
            .wait_timeout_while(self.lock(), STARTING, |state| state.starting > 0)
            .unwrap_or_else(PoisonError::into_inner);
        state
            .programs
            .retain(|_, entry| !matches!(entry.life.stage(), Stage::Gone(_)));
        let all_gone = state.programs.is_empty();
        drop(state);
        #[cfg(unix)]
        {
            let delivery = {
                self.write_down();
                self.notebook().delivery()
            };
            delivery.wait();
        }
        if late.timed_out() || !all_gone {
            return result.and(Err(EndError::StillRunning));
        }
        result
    }
}

/// Calls `look` each time that `pause` is over, for as long as something runs.
///
/// `look` hears whether it is time, and answers whether something runs, or `None` at the end. A
/// wake-up only starts the clock. It never moves the time of the next look, because then many
/// starts after each other would put it off for ever.
#[cfg(unix)]
fn now_and_then(woken: &Receiver<()>, pause: Duration, mut look: impl FnMut(bool) -> Option<bool>) {
    let mut next: Option<Instant> = None;
    loop {
        let waited = match next {
            Some(next) => woken.recv_timeout(next.saturating_duration_since(Instant::now())),
            None => woken.recv().map_err(|_gone| RecvTimeoutError::Disconnected),
        };
        if waited == Err(RecvTimeoutError::Disconnected) {
            return;
        }
        let due = next.is_some_and(|next| next <= Instant::now());
        let Some(runs) = look(due) else { return };
        next = match next {
            Some(next) if runs && !due => Some(next),
            _ => runs.then(|| Instant::now() + pause),
        };
    }
}

#[cfg(unix)]
impl List {
    /// Looks when it is time, and says whether something runs.
    fn look_when(&self, due: bool) -> bool {
        let runs = !self.lock().programs.is_empty();
        if runs && due {
            self.look();
        }
        runs
    }

    /// Finds the children of all programs with one list of processes for all.
    ///
    /// A child that makes a session for itself is only known while its parent lives. And the
    /// next start of the app only knows what the file says.
    fn look(&self) {
        let lives: Vec<Arc<Life>> = self
            .lock()
            .programs
            .values()
            .map(|entry| Arc::clone(&entry.life))
            .collect();
        match crate::ending::since(Instant::now()) {
            Ok(table) => {
                for life in &lives {
                    life.kin().update_from(&table);
                }
                self.write_down();
                self.notebook().ask_the_guard();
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
    use crate::launch::{Input, Output, testing};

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

    const LONG: Duration = Duration::from_secs(60);

    /// Makes a list without a guard, in a folder that has to live as long.
    fn list() -> io::Result<(Arc<List>, tempfile::TempDir)> {
        let folder = tempfile::tempdir()?;
        // It starts programs, and cannot be a guard.
        let app = folder.path().join("app");
        testing::app()?.persist(&app)?;
        let setup = Setup::new(Environment::default(), app, folder.path().join("records"));
        Ok((List::open(&setup)?, folder))
    }

    /// The next start finds the program in this file, also when the app is killed right now.
    ///
    /// The file comes long after a program could have looked, and well before a start stops waiting.
    #[test]
    fn a_program_is_written_down_before_it_runs() {
        let (list, folder) = list().expect("a list");
        let records = folder.path().join("records");
        list.notebook()
            .write_slowly(records.clone(), Duration::from_millis(300));
        let looks = Blueprint {
            program: "/bin/sh".into(),
            arguments: vec![
                "-c".into(),
                "grep -q \"\\\"id\\\":$$,\" \"$0\"/*.json".into(),
                records.into(),
            ],
            environment: [("PATH".into(), "/usr/bin:/bin".into())]
                .into_iter()
                .collect(),
            ..sleeps()
        };
        let started = list.launch("looks", &looks, &|| true).expect("a start");
        let ended = started.expect("a program").life.wait(LONG);
        assert_eq!(ended, Some(crate::ending::Ended::Code(0)));
    }

    /// Someone who starts a program every few seconds must not put off the look for children.
    #[test]
    fn many_starts_after_each_other_do_not_put_off_the_look() {
        let (wake, woken) = sync_channel(1);
        let (tell, looks) = mpsc::channel();
        let looking = thread::spawn(move || {
            now_and_then(&woken, Duration::from_millis(50), |due| {
                if due && tell.send(()).is_err() {
                    return None;
                }
                Some(true)
            });
        });
        let (stop, stopped) = mpsc::channel::<()>();
        let starts = thread::spawn(move || {
            while stopped.try_recv() == Err(mpsc::TryRecvError::Empty) {
                if wake.send(()).is_err() {
                    return;
                }
            }
        });
        let seen = (0..3).all(|_| looks.recv_timeout(LONG / 6).is_ok());
        stop.send(()).expect("starts that go on");
        starts.join().expect("no panic");
        looking.join().expect("no panic");
        assert!(seen, "the look never came");
    }

    #[test]
    fn nothing_is_looked_at_while_nothing_runs() {
        let (wake, woken) = sync_channel(8);
        for _ in 0..3 {
            wake.send(()).expect("a listener");
        }
        drop(wake);
        let mut heard = Vec::new();
        now_and_then(&woken, Duration::ZERO, |due| {
            heard.push(due);
            Some(false)
        });
        assert_eq!(heard, [false, false, false]);
    }

    /// The interface asks this while it draws.
    #[test]
    fn the_protection_is_known_while_the_processes_are_out_of_reach() {
        let (list, _folder) = list().expect("a list");
        let started = list.launch("tool", &sleeps(), &|| true).expect("a start");
        let life = started.expect("a program").life;
        let (begins, begun) = mpsc::channel();
        let out_of_reach = life.kin();
        let theirs = Arc::clone(&list);
        let writes = thread::spawn(move || {
            begins.send(()).expect("a listener");
            theirs.write_down();
        });
        begun.recv_timeout(LONG).expect("someone who writes");
        // The one who writes has the notebook now, and waits for the processes.
        while list.notebook.try_lock().is_ok() {
            thread::yield_now();
        }
        let theirs = Arc::clone(&list);
        let (tell, told) = mpsc::channel();
        thread::spawn(move || tell.send((theirs.protection(), theirs.lock().closing)));
        let answer = told.recv_timeout(LONG / 6);
        drop(out_of_reach);
        writes.join().expect("no panic");
        list.end_all(Duration::ZERO).expect("an end");
        assert_eq!(answer, Ok((Protection::NextStart, false)));
    }

    /// Whoever hears that everything ended has to be able to trust it.
    #[test]
    fn the_end_waits_until_a_program_that_came_too_late_is_gone() {
        let (list, _folder) = list().expect("a list");
        let (begins, begun) = mpsc::channel();
        let (go_on, gate) = mpsc::channel::<()>();
        let (tell, told) = mpsc::channel();
        let theirs = Arc::clone(&list);
        let slow = thread::spawn(move || {
            theirs.launch_with("slow", |on_change, known| {
                begins.send(()).map_err(io::Error::other)?;
                gate.recv_timeout(LONG).map_err(io::Error::other)?;
                let tells = |life: &Arc<Life>| {
                    tell.send(Arc::clone(life)).map_err(io::Error::other)?;
                    known(life)
                };
                spawn(&sleeps(), &theirs.app, on_change, &tells, &|| true)
            })
        });
        begun.recv_timeout(LONG).expect("a start that hangs");
        let theirs = Arc::clone(&list);
        let closing = thread::spawn(move || {
            let ended = theirs.end_all(Duration::ZERO);
            (ended, told.recv().map(|life| life.stage()))
        });
        while !list.lock().closing {
            thread::yield_now();
        }
        go_on.send(()).expect("a start that waits");
        let (ended, stage) = closing.join().expect("no panic");
        assert!(ended.is_ok());
        assert!(matches!(stage, Ok(Stage::Gone(_))), "{stage:?}");
        assert!(matches!(slow.join().expect("no panic"), Ok(None)));
    }

    #[test]
    fn a_start_that_hangs_does_not_stop_the_others() {
        let (list, _folder) = list().expect("a list");
        let (begins, begun) = mpsc::channel();
        let (go_on, gate) = mpsc::channel::<()>();
        let theirs = Arc::clone(&list);
        let slow = thread::spawn(move || {
            theirs.launch_with("slow", |on_change, known| {
                begins.send(()).map_err(io::Error::other)?;
                gate.recv_timeout(LONG).map_err(io::Error::other)?;
                spawn(&sleeps(), &theirs.app, on_change, known, &|| true)
            })
        });
        begun.recv_timeout(LONG).expect("a start that hangs");

        let (tell, told) = mpsc::channel();
        let theirs = Arc::clone(&list);
        thread::spawn(move || {
            let started = theirs.launch("other", &sleeps(), &|| true);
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
        assert!(matches!(list.launch("late", &sleeps(), &|| true), Ok(None)));
    }
}
