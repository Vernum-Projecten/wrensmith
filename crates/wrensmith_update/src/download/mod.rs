// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Downloads a package.
//!
//! A file only gets its real name when every byte of it is right. When the connection breaks, the download goes
//! on if the server names the same file by its `ETag`, and otherwise it begins again.

use std::fs::{self, File, OpenOptions};
use std::io::{Read as _, Write as _};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

use ureq::http::{HeaderMap, StatusCode, header};
use ureq::{Agent, Error};

use crate::seal::Seal;
use crate::versions::Package;
use crate::{Problem, web};

/// A stop is heard within this time.
const LOOK: Duration = Duration::from_millis(100);

/// Lets one thread stop the work of another.
#[derive(Clone, Debug, Default)]
pub(crate) struct Stop(Arc<AtomicBool>);

impl Stop {
    pub(crate) fn stop(&self) {
        self.0.store(true, Ordering::Release);
    }

    fn is_stopped(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }

    /// Waits, and returns early when somebody stops.
    fn wait(&self, time: Duration) {
        let begin = Instant::now();
        while !self.is_stopped() && begin.elapsed() < time {
            thread::sleep(LOOK);
        }
    }
}

/// Says how patient a download is.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Patience {
    /// The server may say nothing for so long.
    pub(crate) silent: Duration,
    /// So many tries may come no further.
    pub(crate) tries: u32,
    /// The time between two tries. It grows with each one.
    pub(crate) pause: Duration,
}

impl Patience {
    pub(crate) const USUAL: Self = Self {
        silent: Duration::from_secs(20),
        tries: 4,
        pause: Duration::from_secs(1),
    };
}

/// Says how a download ended that did not fail.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum End {
    /// The file is there, and it is right.
    Whole,
    /// Somebody stopped it, and nothing is left of it.
    Stopped,
}

/// What the thread that listens to the server says.
enum Said {
    /// The bytes from here on come. The tag names the file, if the server has one.
    Begin {
        from: u64,
        tag: Option<String>,
    },
    Bytes(Vec<u8>),
    End(Result<(), Trouble>),
}

/// Why one try ended.
enum Trouble {
    /// It can go better the next time.
    TryAgain(Problem),
    /// The server cannot go on in the middle of the same file.
    BeginAgain(Problem),
    /// Another try gives the same.
    GiveUp(Problem),
}

impl Trouble {
    fn of(error: Error) -> Self {
        let again = match &error {
            Error::StatusCode(code) => *code >= 500 || matches!(code, 408 | 425 | 429),
            Error::Io(_)
            | Error::Timeout(_)
            | Error::HostNotFound
            | Error::ConnectionFailed
            | Error::Protocol(_) => true,
            _ => false,
        };
        let is_other_file = matches!(error, Error::StatusCode(416));
        let problem = web::no_answer(error);
        if is_other_file {
            Self::BeginAgain(problem)
        } else if again {
            Self::TryAgain(problem)
        } else {
            Self::GiveUp(problem)
        }
    }
}

/// Fetches a package to this file, unless the right one is there already. It says how many bytes are there.
pub(crate) fn fetch(
    package: &Package,
    seal: &Seal,
    file: &Path,
    agent: &Agent,
    patience: Patience,
    stop: &Stop,
    mut report: impl FnMut(u64),
) -> Result<End, Problem> {
    if file.is_file() && seal.check(file).is_ok() {
        report(package.size);
        return Ok(End::Whole);
    }
    let refused = Problem::of_downloads(file.parent().unwrap_or(file));
    let part = file.with_extension("part");
    // Somebody else can still have an old one open.
    match fs::remove_file(&part) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(refused(error)),
        _ => {}
    }
    let end = fetch_part(package, &part, agent, patience, stop, &mut report).and_then(|end| {
        if end == End::Whole {
            seal.check(&part)?;
            fs::rename(&part, file).map_err(refused)?;
        }
        Ok(end)
    });
    if !matches!(end, Ok(End::Whole)) {
        // The next download would write over it too.
        let _gone = fs::remove_file(&part);
    }
    end
}

fn fetch_part(
    package: &Package,
    part: &Path,
    agent: &Agent,
    patience: Patience,
    stop: &Stop,
    report: &mut impl FnMut(u64),
) -> Result<End, Problem> {
    let mut one = Part {
        file: new_file(part).map_err(Problem::of_downloads(part.parent().unwrap_or(part)))?,
        done: 0,
        tag: None,
    };
    let (mut furthest, mut tries) = (0, 0);
    loop {
        let listener = one.ask(agent, package)?;
        let Some(end) = one.listen(&listener, stop, report)? else {
            return Ok(End::Stopped);
        };
        let problem = match end {
            Ok(()) => {
                // Some disks only say here that they are full.
                one.file.sync_all().map_err(Problem::of_the_system)?;
                return Ok(End::Whole);
            }
            Err(Trouble::GiveUp(problem)) => return Err(problem),
            Err(Trouble::BeginAgain(problem)) => {
                one.tag = None;
                problem
            }
            Err(Trouble::TryAgain(problem)) => problem,
        };
        // A try that came further does not count.
        if one.done > furthest {
            tries = 0;
        }
        furthest = furthest.max(one.done);
        tries += 1;
        if tries >= patience.tries {
            return Err(problem);
        }
        tracing::info!(
            problem = problem.whole(),
            done = one.done,
            "the download tries again"
        );
        stop.wait(patience.pause * tries);
    }
}

/// Makes a file that only this user can open, whatever the umask is.
fn new_file(path: &Path) -> std::io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}

/// The bytes that are here.
struct Part {
    file: File,
    done: u64,
    /// Names the file at the server from which they came.
    tag: Option<String>,
}

impl Part {
    /// Lets a thread of its own ask for what is missing, because a silent server can hold it for a while. It
    /// touches no file, and ends when nobody listens any more.
    fn ask(&self, agent: &Agent, package: &Package) -> Result<Receiver<Said>, Problem> {
        let (sender, receiver) = sync_channel(4);
        let (agent, url, size) = (agent.clone(), package.url.clone(), package.size);
        let known = self.tag.clone().filter(|_| self.done > 0);
        let known = known.map(|tag| (self.done, tag));
        thread::Builder::new()
            .name("download".into())
            .spawn(move || {
                let end = speak(&agent, &url, size, known.as_ref(), &sender);
                let _heard = sender.send(Said::End(end));
            })
            .map_err(Problem::of_the_system)?;
        Ok(receiver)
    }

    /// Writes what the server says, and returns how that ended, or nothing when somebody stopped it.
    fn listen(
        &mut self,
        said: &Receiver<Said>,
        stop: &Stop,
        report: &mut impl FnMut(u64),
    ) -> Result<Option<Result<(), Trouble>>, Problem> {
        loop {
            if stop.is_stopped() {
                return Ok(None);
            }
            match said.recv_timeout(LOOK) {
                Ok(Said::Begin { from, tag }) => {
                    // The place in the file is `done` already, or else the server begins again.
                    if from != self.done {
                        self.empty().map_err(Problem::of_the_system)?;
                    }
                    self.tag = tag;
                    report(self.done);
                }
                Ok(Said::Bytes(bytes)) => {
                    self.file
                        .write_all(&bytes)
                        .map_err(Problem::of_the_system)?;
                    self.done += amount(&bytes);
                    report(self.done);
                }
                Ok(Said::End(end)) => return Ok(Some(end)),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(Problem::Other("the download ended without a word".into()));
                }
            }
        }
    }

    fn empty(&mut self) -> std::io::Result<()> {
        use std::io::Seek as _;
        self.file.set_len(0)?;
        self.file.rewind()?;
        self.done = 0;
        Ok(())
    }
}

/// Asks the server for the file, or for what is missing of the one with this tag, and passes on what it says.
///
/// <https://www.rfc-editor.org/rfc/rfc9110.html#name-if-range>
fn speak(
    agent: &Agent,
    url: &str,
    size: u64,
    known: Option<&(u64, String)>,
    listener: &SyncSender<Said>,
) -> Result<(), Trouble> {
    let mut ask = agent.get(url);
    if let Some((from, tag)) = known {
        ask = ask
            .header(header::RANGE, format!("bytes={from}-"))
            .header(header::IF_RANGE, tag);
    }
    let answer = ask.call().map_err(Trouble::of)?;
    let from = match (answer.status(), known) {
        (StatusCode::OK, _) => 0,
        (StatusCode::PARTIAL_CONTENT, Some((from, _)))
            if text(answer.headers(), header::CONTENT_RANGE)
                == Some(&*format!("bytes {from}-{}/{size}", size.saturating_sub(1))) =>
        {
            *from
        }
        (StatusCode::PARTIAL_CONTENT, _) => {
            return Err(Trouble::BeginAgain(web::no_answer(
                "the server gives another part of the file",
            )));
        }
        (status, _) => {
            return Err(Trouble::GiveUp(web::no_answer(format!(
                "the server answers {status}"
            ))));
        }
    };
    let other_size = |found: u64| {
        let why = format!("the server gives {found} bytes or more, and not {size}");
        Trouble::GiveUp(Problem::NotTrusted(why.into()))
    };
    if from == 0
        && let Some(length) = text(answer.headers(), header::CONTENT_LENGTH)
        && let Ok(length) = length.parse::<u64>()
        && length != size
    {
        return Err(other_size(length));
    }
    // A weak one, with `W/`, does not promise the same bytes.
    let tag = text(answer.headers(), header::ETAG).filter(|tag| tag.starts_with('"'));
    let begin = Said::Begin {
        from,
        tag: tag.map(str::to_owned),
    };
    // Nobody listens any more after a stop.
    if listener.send(begin).is_err() {
        return Ok(());
    }
    let mut body = answer.into_body().into_reader();
    let mut there = from;
    let mut piece = vec![0; 64 * 1024];
    loop {
        let length = body
            .read(&mut piece)
            .map_err(|error| Trouble::TryAgain(web::no_answer(error)))?;
        if length == 0 {
            break;
        }
        let bytes = piece.get(..length).unwrap_or_default().to_vec();
        there += amount(&bytes);
        if there > size {
            return Err(other_size(there));
        }
        if listener.send(Said::Bytes(bytes)).is_err() {
            return Ok(());
        }
    }
    if there == size {
        Ok(())
    } else {
        Err(Trouble::TryAgain(web::no_answer(format!(
            "the server ended after {there} of {size} bytes"
        ))))
    }
}

fn amount(bytes: &[u8]) -> u64 {
    u64::try_from(bytes.len()).unwrap_or(u64::MAX)
}

fn text(headers: &HeaderMap, name: header::HeaderName) -> Option<&str> {
    headers.get(name)?.to_str().ok()
}

#[cfg(test)]
mod tests;
