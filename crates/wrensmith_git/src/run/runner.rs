// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::cell::Cell;
use std::io::{self, Read, Write as _};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use tempfile::TempDir;
use wrensmith_process::{Ended, Folder, Input, Output, Program, Programs, Running, Start, Word};
use wrensmith_project::Folders;

use super::lines::Lines;
use super::{News, Order, Watch, Words, events};
use crate::ask::{Asked, Door, VARIABLE};
use crate::problem::{GitError, Problem};

/// How often to look whether the command should stop.
const LOOK: Duration = Duration::from_millis(20);

/// A start that takes longer than this is told. Usually it takes some milliseconds.
const SLOW: Duration = Duration::from_secs(2);

/// How long Git may take to clean up when it is stopped.
const ENDING: Duration = Duration::from_secs(5);

/// How long to listen on after Git ended, when a program that it left still holds the output.
const AFTER_THE_END: Duration = Duration::from_millis(500);

/// Commands whose helpers still run, such as one that remembers a password for some minutes.
const MOST_LEFT: usize = 32;

/// Settings for every command. They count for this command only, and none is written anywhere.
///
/// <https://git-scm.com/docs/git-config>
const SETTINGS: [&str; 10] = [
    // Otherwise some commands ask each repository in the project what changed there, and so start the
    // programs that its settings name.
    "diff.ignoreSubmodules=dirty",
    "submodule.recurse=false",
    // It would run on in the background, and end halfway with the app.
    "maintenance.auto=false",
    "maintenance.autoDetach=false",
    "gc.autoDetach=false",
    // An address must never run a command, whatever the settings say.
    "protocol.ext.allow=never",
    // Git would make up an address from the name of the computer.
    "user.useConfigOnly=true",
    // Beside a lock Git writes its own number then. `Repository::locks` reads it.
    // https://git-scm.com/docs/git-config#Documentation/git-config.txt-corelockfilePid
    "core.lockfilePid=true",
    "i18n.commitEncoding=UTF-8",
    "i18n.logOutputEncoding=UTF-8",
];

/// Variables of the person that would change what we read, or that write secrets into the words.
///
/// <https://git-scm.com/docs/git#_environment_variables>
const LEFT_OUT: [&str; 17] = [
    "GIT_ALLOW_PROTOCOL",
    "GIT_DIFF_OPTS",
    "GIT_EXTERNAL_DIFF",
    "GIT_GLOB_PATHSPECS",
    "GIT_ICASE_PATHSPECS",
    "GIT_LITERAL_PATHSPECS",
    "GIT_NOGLOB_PATHSPECS",
    "GIT_CURL_VERBOSE",
    "GIT_TRACE",
    "GIT_TRACE_CURL",
    "GIT_TRACE_PACKET",
    "GIT_TRACE_REDACT",
    "GIT_TRACE_SETUP",
    "GIT_TRACE2",
    "GIT_TRACE2_PERF",
    // The messages of Git come in English, and the letters of the person stay for hooks.
    "LANGUAGE",
    "LC_ALL",
];

/// Variables that lead Git to a repository. A command in no project must not take one from the app.
const LEAD_ELSEWHERE: [&str; 6] = [
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_COMMON_DIR",
    "GIT_DIR",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_WORK_TREE",
];

/// Starts the commands of Git. The app has one of these.
#[derive(Debug)]
pub(crate) struct Runner {
    programs: Arc<Programs>,
    folders: Folders,
    notes: PathBuf,
    /// The program file of the app, which answers the questions of Git.
    app: PathBuf,
    /// A folder that only the person can open, for files of single commands.
    private: PathBuf,
    /// The first two numbers of the version of Git, when it said them.
    version: Option<(u32, u32)>,
    /// Commands that ended and left a program behind. It ends with this value.
    left: Mutex<Vec<Running>>,
    ending: Mutex<Ending>,
    /// Hears when a step is done.
    is_done: Condvar,
}

/// Steps that would leave things half done, and whether the app wants to end.
#[derive(Debug, Default)]
struct Ending {
    unfinished: u32,
    is_wanted: bool,
}

/// A step that goes to its end. The app waits for it before it quits.
#[derive(Debug)]
pub(crate) struct Unfinished<'a>(&'a Runner);

impl Drop for Unfinished<'_> {
    fn drop(&mut self) {
        let mut ending = self.0.ending();
        ending.unfinished = ending.unfinished.saturating_sub(1);
        drop(ending);
        self.0.is_done.notify_all();
    }
}

/// What came of a command.
#[derive(Debug)]
pub(crate) struct Done {
    pub(crate) ended: Ended,
    pub(crate) output: Vec<u8>,
    /// Whether there was more output than wanted. Then the command did not finish.
    pub(crate) is_cut: bool,
    pub(crate) words: Words,
    pub(crate) failed_hook: Option<String>,
    /// Whether the person gave no answer to a question.
    pub(crate) was_refused: bool,
}

impl Done {
    /// Returns the output, or the problem when the command failed.
    pub(crate) fn well(self) -> Result<Vec<u8>, GitError> {
        if self.ended.went_well() && !self.is_cut {
            Ok(self.output)
        } else {
            Err(GitError::after(self))
        }
    }
}

enum Heard {
    Output(Vec<u8>),
    Words(Vec<u8>),
    /// One of the two outputs ended.
    OneEnded,
    Asked(Asked),
}

/// Why listening ended early.
enum Break {
    TooMuch,
    Stopped,
    TookTooLong,
}

impl Runner {
    pub(crate) fn new(
        programs: Arc<Programs>,
        folders: Folders,
        app: PathBuf,
        private: PathBuf,
        version: Option<(u32, u32)>,
    ) -> Self {
        Self {
            programs,
            notes: folders.data().join("thrown-away"),
            folders,
            app,
            private,
            version,
            left: Mutex::default(),
            ending: Mutex::default(),
            is_done: Condvar::new(),
        }
    }

    /// Says whether Git is older than this version. A version that nobody knows is not.
    pub(crate) fn is_older_than(&self, version: (u32, u32)) -> bool {
        self.version.is_some_and(|ours| ours < version)
    }

    /// Returns the folder of the app that remembers its folders in projects.
    pub(crate) fn notes(&self) -> &Path {
        &self.notes
    }

    fn ending(&self) -> MutexGuard<'_, Ending> {
        // It holds two plain values, which are right also after a panic.
        self.ending.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Begins a step that goes to its end. When the app ends, only parts of one that began before start.
    pub(crate) fn begin(&self) -> Result<Unfinished<'_>, GitError> {
        let mut ending = self.ending();
        if ending.is_wanted && ending.unfinished == 0 {
            return Err(Problem::Stopped.into());
        }
        ending.unfinished = ending.unfinished.saturating_add(1);
        Ok(Unfinished(self))
    }

    /// Says whether a command that can be stopped has to stop, because the app ends.
    fn has_to_stop(&self, watch: &Watch<'_>) -> bool {
        !watch.goes_on() || !watch.goes_to_the_end() && self.ending().is_wanted
    }

    /// Stops what can be stopped, starts nothing new, and waits for the rest. It returns `false` when the
    /// rest took longer than this.
    pub(crate) fn end(&self, limit: Duration) -> bool {
        let mut ending = self.ending();
        ending.is_wanted = true;
        let waited = self
            .is_done
            .wait_timeout_while(ending, limit, |ending| ending.unfinished > 0);
        let (ending, _) = waited.unwrap_or_else(PoisonError::into_inner);
        ending.unfinished == 0
    }

    /// Makes a folder for one command, which is gone when it is dropped.
    pub(crate) fn own_folder(&self) -> io::Result<TempDir> {
        tempfile::Builder::new()
            .prefix(crate::program::OWN)
            .tempdir_in(&self.private)
    }

    /// Runs a command in a project to its end. A failure of Git itself is in the answer.
    pub(crate) fn run(
        &self,
        folder: Folder,
        order: Order,
        watch: &Watch<'_>,
    ) -> Result<Done, GitError> {
        self.run_from(Start::new(Program::named("git"), folder), order, watch)
    }

    /// Runs a command that has nothing to do with any repository.
    pub(crate) fn run_nowhere(&self, order: Order, watch: &Watch<'_>) -> Result<Done, GitError> {
        let mut start = Start::new(Program::named("git"), Folder::elsewhere(&self.private)?);
        for name in LEAD_ELSEWHERE {
            start = start.unset(name);
        }
        self.run_from(start, order, watch)
    }

    fn run_from(&self, start: Start, order: Order, watch: &Watch<'_>) -> Result<Done, GitError> {
        if self.has_to_stop(watch) {
            return Err(Problem::Stopped.into());
        }
        let _unfinished = watch.goes_to_the_end().then(|| self.begin()).transpose()?;
        let own = order.works.then(|| self.own_folder()).transpose()?;
        let events = own.as_ref().map(|own| own.path().join("events"));
        let (tell, told) = sync_channel(64);
        let door = if order.works {
            let tell = tell.clone();
            Some(Door::open(&self.folders, move |asked| {
                // NOTE: our own design; nobody listens after the end, and the question is refused.
                drop(tell.send(Heard::Asked(asked)));
            })?)
        } else {
            None
        };
        let has_input = !order.input.is_empty();
        let start = self.complete(start, &order, door.as_ref(), events.as_deref())?;
        let (begin, is_told) = (Instant::now(), Cell::new(false));
        let mut running = self.programs.start_while(start, &|| {
            if begin.elapsed() > SLOW && !is_told.replace(true) {
                watch.tell(News::StartsSlowly);
            }
            !self.has_to_stop(watch)
        })?;
        listen(running.take_output(), &tell, Heard::Output)?;
        listen(running.take_errors(), &tell, Heard::Words)?;
        drop(tell);
        if has_input && let Some(mut input) = running.take_input() {
            thread::Builder::new()
                .name("input of git".into())
                .spawn(move || {
                    // A command that ended early reads no more, and says itself why.
                    drop(input.write_all(&order.input));
                })?;
        }

        let mut lines = Lines::default();
        let mut output = Vec::new();
        let heard = Listening {
            runner: self,
            running: &running,
            told: &told,
            door: door.as_ref(),
            watch,
            patience: order.patience,
            most: order.most,
        }
        .to_the_end(&mut output, &mut lines);
        let ended = match heard {
            Ok(ended) => ended,
            Err(_) => running.end(ENDING).unwrap_or(Ended::Unknown),
        };
        // What Git said last can still be on its way.
        while let Ok(Heard::Words(bytes)) = told.try_recv() {
            lines.add(&bytes, |_progress| {});
        }
        let (words, lost) = lines.finish();
        let words = match &door {
            Some(door) => door.without_secrets(words),
            None => words,
        };
        let words = Words::new(&words, lost);
        self.keep_what_it_left(running);
        let is_cut = match heard {
            Err(Break::Stopped) => return Err(GitError::with_words(Problem::Stopped, words)),
            Err(Break::TookTooLong) => {
                return Err(GitError::with_words(Problem::TookTooLong, words));
            }
            Err(Break::TooMuch) => true,
            Ok(_) => false,
        };
        let failed_hook = match events {
            Some(events) if !ended.went_well() => events::failed_hook(&events),
            _ => None,
        };
        Ok(Done {
            ended,
            output,
            is_cut,
            words,
            failed_hook,
            was_refused: door.is_some_and(|door| door.was_refused()),
        })
    }

    fn complete(
        &self,
        start: Start,
        order: &Order,
        door: Option<&Door>,
        events: Option<&Path>,
    ) -> Result<Start, GitError> {
        let mut start = start
            .argument(Word::fixed("--no-pager"))
            .input(if order.input.is_empty() {
                Input::Nothing
            } else {
                Input::Open
            })
            .output(Output::Direct)
            .errors(Output::Direct);
        for setting in SETTINGS {
            start = start.arguments([Word::fixed("-c"), Word::fixed(setting)]);
        }
        start = start.arguments(order.words.iter().cloned());
        for name in LEFT_OUT {
            start = start.unset(name);
        }
        start = start
            .set("LC_MESSAGES", Word::fixed("C"))
            .set("GIT_TERMINAL_PROMPT", Word::fixed("0"))
            // `:` stands for an editor that changes nothing.
            .set("GIT_EDITOR", Word::fixed(":"))
            .set("GIT_SEQUENCE_EDITOR", Word::fixed(":"))
            .set("GIT_OPTIONAL_LOCKS", Word::fixed("0"));
        if let Some(events) = events {
            start = start.set("GIT_TRACE2_EVENT", Word::path(events)?);
        } else {
            start = start.unset("GIT_TRACE2_EVENT");
        }
        start = if let Some(door) = door {
            let app = Word::path(&self.app)?;
            start
                .set("GIT_ASKPASS", app.clone())
                .set("SSH_ASKPASS", app)
                .set("SSH_ASKPASS_REQUIRE", Word::fixed("force"))
                .set(VARIABLE, Word::path(door.address())?)
        } else {
            // Nobody expects a question from a command that only looks.
            start
                .unset("GIT_ASKPASS")
                .unset("SSH_ASKPASS")
                .set("SSH_ASKPASS_REQUIRE", Word::fixed("never"))
        };
        for (name, value) in &order.environment {
            start = start.set(name, value.clone());
        }
        Ok(start)
    }

    fn keep_what_it_left(&self, running: Running) {
        let mut left = self.left.lock().unwrap_or_else(PoisonError::into_inner);
        left.retain(|running| !running.is_gone());
        if !running.is_gone() {
            left.push(running);
        }
        if left.len() > MOST_LEFT {
            drop(left.remove(0));
        }
    }
}

/// Reads one output in a thread of its own, so Git never waits for the other one.
fn listen(
    pipe: Option<wrensmith_process::Pipe>,
    tell: &SyncSender<Heard>,
    what: fn(Vec<u8>) -> Heard,
) -> io::Result<()> {
    let tell = tell.clone();
    thread::Builder::new()
        .name("output of git".into())
        .spawn(move || {
            let mut part = vec![0; 64 * 1024];
            let Some(mut pipe) = pipe else { return };
            loop {
                match pipe.read(&mut part) {
                    Ok(0) => break,
                    Ok(size) => {
                        let bytes = part.get(..size).unwrap_or_default().to_vec();
                        if tell.send(what(bytes)).is_err() {
                            return;
                        }
                    }
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                    Err(_gone) => break,
                }
            }
            // NOTE: our own design; nobody listens any more when the command was stopped.
            drop(tell.send(Heard::OneEnded));
        })
        .map(drop)
}

struct Listening<'a> {
    runner: &'a Runner,
    running: &'a Running,
    told: &'a Receiver<Heard>,
    door: Option<&'a Door>,
    watch: &'a Watch<'a>,
    patience: Duration,
    most: usize,
}

impl Listening<'_> {
    /// Listens until Git ended and everything that it said is here.
    fn to_the_end(&self, output: &mut Vec<u8>, lines: &mut Lines) -> Result<Ended, Break> {
        let mut open = 2_u8;
        let mut last = Instant::now();
        let mut quiet_since_the_end: Option<Instant> = None;
        while open > 0 {
            if self.runner.has_to_stop(self.watch) {
                return Err(Break::Stopped);
            }
            let heard = self.told.recv_timeout(LOOK);
            if heard.is_ok() || self.door.is_some_and(Door::is_waiting) {
                last = Instant::now();
                quiet_since_the_end = None;
            }
            match heard {
                Ok(Heard::Output(bytes)) => {
                    if output.len().saturating_add(bytes.len()) > self.most {
                        return Err(Break::TooMuch);
                    }
                    output.extend(bytes);
                }
                Ok(Heard::Words(bytes)) => {
                    lines.add(&bytes, |progress| self.watch.tell(News::Progress(progress)));
                }
                Ok(Heard::OneEnded) => open = open.saturating_sub(1),
                Ok(Heard::Asked(Asked::Question(question))) => {
                    self.watch.tell(News::Question(question));
                }
                Ok(Heard::Asked(Asked::Notice(words))) => self.watch.tell(News::Notice(words)),
                Err(RecvTimeoutError::Timeout) => {
                    if self.running.ended().is_some() {
                        let since = *quiet_since_the_end.get_or_insert_with(Instant::now);
                        if since.elapsed() > AFTER_THE_END {
                            break;
                        }
                    } else if last.elapsed() > self.patience {
                        return Err(Break::TookTooLong);
                    }
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        loop {
            if let Some(ended) = self.running.wait(LOOK) {
                return Ok(ended);
            }
            if self.runner.has_to_stop(self.watch) {
                return Err(Break::Stopped);
            }
            if last.elapsed() > self.patience {
                return Err(Break::TookTooLong);
            }
        }
    }
}
