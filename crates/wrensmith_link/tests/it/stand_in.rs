// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A small program that plays the engine, in a process of its own.

use std::collections::VecDeque;
use std::io::{self, BufRead as _, BufReader, Write as _};
use std::process::{Child, ExitStatus, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};
use std::{env, thread};

use wrensmith_link::Invitation;
use wrensmith_link::app::{Door, Engine, Expected, News, Pulse};
use wrensmith_link::engine::{Abilities, Drawing, FromApp, Introduction, Link, PixelFormat};
use wrensmith_link::message::{
    Asked, Done, Event, Input, InputNumber, Leaving, Loaded, PathInProject, PixelSize, Refusal,
    Text,
};
use wrensmith_project::{Build, Folders, ProjectRoot};

use crate::{LONG, Outcome};

const PART: &str = "WRENSMITH_TEST_PART";

/// A text after which the engine only listens, until it gets [`GO_ON`].
const HOLD: &str = "hold";
const GO_ON: &str = "go on";

/// The process that the other tests start. On its own it does nothing.
#[test]
#[ignore = "other tests start it"]
fn plays_the_engine() -> Outcome {
    match env::var(PART).as_deref() {
        Ok("engine") => play(),
        // Like an engine that crashes before it gets anywhere.
        Ok("dies at once") => std::process::abort(),
        _ => Ok(()),
    }
}

/// Tells the test that something happened here.
fn tell(what: &str) -> io::Result<()> {
    let mut output = io::stdout().lock();
    writeln!(output, "\nTOLD {what}")?;
    output.flush()
}

fn crash() -> io::Result<()> {
    tell("crashing")?;
    std::process::abort()
}

pub(crate) fn introduction() -> Introduction {
    Introduction {
        engine: "0.1.0".parse().expect("a version"),
        bevy: "0.20.1".parse().expect("a version"),
        abilities: Abilities::all(),
    }
}

/// The main loop of an engine that has no graphics and knows scenes only by name.
fn play() -> Outcome {
    let invitation = Invitation::get(io::stdin().lock())?;
    let link = Link::join(invitation, introduction(), LONG)?;
    let mut project: Option<ProjectRoot> = None;
    let mut scenes: Vec<PathInProject> = Vec::new();
    let mut size = PixelSize::new(4, 4).ok_or("a size")?;
    let mut crashes_later = false;
    let mut held = VecDeque::new();
    loop {
        let message = next(&link, &mut held)?;
        if crashes_later && matches!(message, FromApp::Input { .. }) {
            crash()?;
        }
        match message {
            FromApp::Asked(Asked::OpenProject(question, reply)) => {
                scenes.clear();
                match question.folder.open() {
                    Ok(root) => {
                        project = Some(root);
                        reply.give(Done::new());
                    }
                    Err(error) => reply.refuse(not_readable(&error)),
                }
            }
            FromApp::Asked(Asked::CloseProject(_, reply)) => {
                project = None;
                scenes.clear();
                reply.give(Done::new());
            }
            FromApp::Asked(Asked::KeepWork(_, reply)) => {
                assert!(project.is_none(), "it comes before the scenes");
                tell("keeps work")?;
                reply.give(Done::new());
            }
            FromApp::Asked(Asked::LoadScene(question, reply)) => {
                let Some(project) = &project else {
                    reply.refuse(Refusal::NoProject);
                    continue;
                };
                let file = question.scene.resolve(project)?;
                match question.scene.as_str() {
                    "crash.bsn" => crash()?,
                    "later.bsn" => {
                        reply.give(Loaded::new(false));
                        crashes_later = true;
                    }
                    "hang.bsn" => {
                        tell("hanging")?;
                        loop {
                            thread::park();
                        }
                    }
                    "long.bsn" => {
                        tell("loading")?;
                        let start = Instant::now();
                        while !reply.is_cancelled() {
                            assert!(start.elapsed() < LONG, "nobody took it back");
                            thread::yield_now();
                        }
                        reply.refuse(Refusal::Cancelled);
                        tell("cancelled")?;
                    }
                    _ if !file.absolute().is_file() => reply.refuse(Refusal::SceneNotFound),
                    _ => {
                        scenes.retain(|scene| *scene != question.scene);
                        scenes.push(question.scene);
                        reply.give(Loaded::new(false));
                    }
                }
            }
            FromApp::Asked(Asked::CloseScene(question, reply)) => {
                let before = scenes.len();
                scenes.retain(|scene| *scene != question.scene);
                if scenes.len() < before {
                    reply.give(Done::new());
                } else {
                    reply.refuse(Refusal::SceneNotOpen);
                }
            }
            FromApp::Asked(Asked::End(_, reply)) => {
                reply.give(Done::new());
                return Ok(());
            }
            FromApp::Asked(_) => {}
            FromApp::Input { number, input } => {
                if let Input::View { size: view } = input {
                    size = view.pixels();
                }
                if matches!(&input, Input::Text { text } if text.as_str() == "leave") {
                    link.leave(Leaving::NoGraphics);
                    return Ok(());
                }
                take_input(&link, size, number, input)?;
            }
            FromApp::Gone(how) => return tell(&format!("{how:?}")).map_err(Into::into),
            other => return Err(format!("what is {other:?}").into()),
        }
    }
}

fn take_input(link: &Link, size: PixelSize, number: InputNumber, input: Input) -> Outcome {
    let Input::Text { text } = input else {
        link.show(drawing(size, number)?);
        return Ok(());
    };
    link.tell(Event::Problem {
        file: None,
        text,
        reason: None,
    })?;
    Ok(())
}

/// Waits for the next message. After [`HOLD`] it first hears all of them until [`GO_ON`].
fn next(link: &Link, held: &mut VecDeque<FromApp>) -> Result<FromApp, &'static str> {
    let hear = || link.next_within(LONG).ok_or("the test forgot this process");
    if let Some(message) = held.pop_front() {
        return Ok(message);
    }
    let first = hear()?;
    if !is_text(&first, HOLD) {
        return Ok(first);
    }
    loop {
        let message = hear()?;
        if is_text(&message, GO_ON) {
            return next(link, held);
        }
        held.push_back(message);
    }
}

fn is_text(message: &FromApp, wanted: &str) -> bool {
    matches!(message, FromApp::Input { input: Input::Text { text }, .. } if text.as_str() == wanted)
}

/// Asks for several things before the engine begins with the first one.
///
/// Without this, an engine that crashes at one of them can be gone before the last is asked for.
pub(crate) fn all_at_once<T>(engine: &Engine, ask: impl FnOnce() -> T) -> T {
    let say = |text| {
        let text = Text::shortened(text);
        engine.input(Input::Text { text });
    };
    say(HOLD);
    let asked = ask();
    say(GO_ON);
    asked
}

/// Draws every pixel in one colour that comes from the input.
pub(crate) fn drawing(
    size: PixelSize,
    input: InputNumber,
) -> Result<Drawing, Box<dyn std::error::Error>> {
    let step = usize::try_from(size.width())? * 4;
    let pixels = vec![colour(input); step * usize::try_from(size.height())?];
    Ok(Drawing::new(
        size,
        PixelFormat::Bgra8Srgb,
        step,
        pixels,
        input,
    )?)
}

pub(crate) fn colour(input: InputNumber) -> u8 {
    u8::try_from(input.get() % 251).expect("less than 251")
}

/// The process, which ends with this value also when a test fails.
pub(crate) struct Process {
    child: Child,
    told: Receiver<String>,
}

impl Process {
    #[expect(clippy::disallowed_types, reason = "a test starts itself again")]
    pub(crate) fn start(part: &str) -> io::Result<Self> {
        let mut child = std::process::Command::new(env::current_exe()?)
            .args(["stand_in::plays_the_engine", "--exact", "--ignored"])
            .arg("--nocapture")
            .env(PART, part)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let output = child.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
        let (tell, told) = channel();
        thread::spawn(move || {
            // It ends with the process, or when the test does not listen any more.
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                if let Some(what) = line.strip_prefix("TOLD ")
                    && tell.send(what.to_owned()).is_err()
                {
                    return;
                }
            }
        });
        Ok(Self { child, told })
    }

    pub(crate) fn invite(&mut self, door: &Door) -> io::Result<()> {
        let input = self.child.stdin.take().ok_or(io::ErrorKind::BrokenPipe)?;
        door.invitation().give(input)
    }

    /// Waits for the next thing that the process tells.
    pub(crate) fn hear(&self) -> Result<String, RecvTimeoutError> {
        self.told.recv_timeout(LONG)
    }

    pub(crate) fn kill(&mut self) -> io::Result<ExitStatus> {
        self.child.kill()?;
        self.child.wait()
    }

    /// Waits until the process ended by itself.
    pub(crate) fn finish(mut self) -> io::Result<ExitStatus> {
        // Its output closes when it ends, and nothing more can be told then.
        loop {
            match self.hear() {
                Ok(_) => {}
                Err(RecvTimeoutError::Disconnected) => return self.child.wait(),
                Err(RecvTimeoutError::Timeout) => return Err(io::ErrorKind::TimedOut.into()),
            }
        }
    }

    #[cfg(unix)]
    pub(crate) fn signal(&self, signal: rustix::process::Signal) -> io::Result<()> {
        let process = rustix::process::Pid::from_child(&self.child);
        Ok(rustix::process::kill_process(process, signal)?)
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        // It fails when the process has ended already.
        drop(self.child.kill());
        drop(self.child.wait());
    }
}

pub(crate) fn expected(pulse: Pulse) -> Expected {
    Expected {
        app: "0.1.0".parse().expect("a version"),
        bevy: "0.20.0".parse().expect("a version"),
        pulse,
    }
}

/// Starts an engine in a process of its own, and lets it in.
pub(crate) fn meet(pulse: Pulse) -> Result<(Engine, Process), Box<dyn std::error::Error>> {
    let around = tempfile::tempdir()?;
    let door = Door::open(&Folders::inside(around.path(), Build::Release))?;
    let mut process = Process::start("engine")?;
    process.invite(&door)?;
    let engine = door.wait(&expected(pulse), LONG)?;
    // The way in is gone, and leaves nothing behind.
    let start = Instant::now();
    while std::fs::read_dir(around.path())?.next().is_some() {
        assert!(start.elapsed() < LONG, "the folder of the socket stays");
        thread::yield_now();
    }
    Ok((engine, process))
}

/// Waits for the next news.
pub(crate) fn hear(engine: &Engine) -> Result<News, &'static str> {
    within(LONG, engine.next_news())
        .ok_or("no news in time")?
        .ok_or("the news are over")
}

/// Waits for something at most this long.
pub(crate) fn within<T>(limit: Duration, wait: impl Future<Output = T>) -> Option<T> {
    struct Unpark(thread::Thread);
    impl std::task::Wake for Unpark {
        fn wake(self: std::sync::Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = std::sync::Arc::new(Unpark(thread::current())).into();
    let mut context = std::task::Context::from_waker(&waker);
    let mut wait = std::pin::pin!(wait);
    let start = Instant::now();
    loop {
        if let std::task::Poll::Ready(value) = wait.as_mut().poll(&mut context) {
            return Some(value);
        }
        let left = limit.checked_sub(start.elapsed())?;
        thread::park_timeout(left);
    }
}

fn not_readable(error: &dyn std::error::Error) -> Refusal {
    Refusal::ProjectNotReadable {
        problem: Text::shortened(&error.to_string()),
        reason: None,
    }
}
