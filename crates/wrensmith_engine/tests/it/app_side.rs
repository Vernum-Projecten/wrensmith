// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The side of the app, with the real engine in a process of its own.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::error::Error;
use std::io::{self, BufRead as _, BufReader};
use std::process::{Child, ExitStatus, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::thread;
use std::time::{Duration, Instant};

use wrensmith_link::app::{AskError, Door, Engine, Expected, News, Picture, Pulse};
use wrensmith_link::message::{
    Button, Event, Input, InputNumber, LoadScene, Loaded, OpenProject, PixelSize, Point, ViewSize,
};
use wrensmith_project::{Build, Folders};

use crate::project::{Project, scene};

pub(crate) type Outcome<T = ()> = Result<T, Box<dyn Error>>;

/// How long no picture comes when the view is still.
pub(crate) const SETTLES: Duration = Duration::from_millis(500);

/// The longest time until a view that nobody touches is still.
const SETTLED: Duration = Duration::from_secs(20);

/// More than the slowest computer needs that draws with its processor.
pub(crate) const LONG: Duration = Duration::from_secs(120);

/// A process that ends with this value, also when a test fails.
pub(crate) struct Process {
    pub(crate) child: Child,
    log: Receiver<String>,
}

impl Process {
    /// Starts the engine, or another program that plays it.
    #[expect(
        clippy::disallowed_types,
        reason = "a test starts the engine by itself"
    )]
    pub(crate) fn start(
        program: &str,
        prepare: impl FnOnce(&mut std::process::Command),
    ) -> io::Result<Self> {
        let mut command = std::process::Command::new(program);
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        prepare(&mut command);
        let mut child = command.spawn()?;
        let (tell, log) = channel();
        // There are no lines when the test gave the process another place for them.
        if let Some(lines) = child.stderr.take() {
            thread::spawn(move || {
                for line in BufReader::new(lines).lines().map_while(Result::ok) {
                    if tell.send(line).is_err() {
                        return;
                    }
                }
            });
        }
        Ok(Self { child, log })
    }

    pub(crate) fn invite(&mut self, door: &Door) -> io::Result<()> {
        let input = self.child.stdin.take().ok_or(io::ErrorKind::BrokenPipe)?;
        door.invitation().give(input)
    }

    /// Closes the input without a word, as an app does that is gone.
    pub(crate) fn close_input(&mut self) {
        drop(self.child.stdin.take());
    }

    pub(crate) fn kill(&mut self) -> io::Result<()> {
        self.child.kill()?;
        self.child.wait().map(|_| ())
    }

    /// Waits until the process writes a line with this, and returns it.
    pub(crate) fn wait_for_line(&self, part: &str) -> Outcome<String> {
        loop {
            let line = self.log.recv_timeout(LONG)?;
            if line.contains(part) {
                return Ok(line);
            }
        }
    }

    /// Waits until the process ended by itself, and returns what it logged.
    pub(crate) fn finish(mut self) -> Outcome<(ExitStatus, Vec<String>)> {
        let mut log = Vec::new();
        loop {
            // The output of the process closes when it ends.
            match self.log.recv_timeout(LONG) {
                Ok(line) => log.push(line),
                Err(RecvTimeoutError::Disconnected) => return Ok((self.child.wait()?, log)),
                Err(RecvTimeoutError::Timeout) => {
                    return Err(format!("the engine does not end: {log:#?}").into());
                }
            }
        }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        // It fails when the process has ended already.
        drop(self.child.kill());
        drop(self.child.wait());
        if thread::panicking() {
            for line in self.log.try_iter() {
                println!("engine: {line}");
            }
        }
    }
}

/// An engine that is in, and its process.
pub(crate) struct Running {
    pub(crate) engine: Engine,
    pub(crate) process: Process,
    /// The news that nobody took yet.
    waiting: RefCell<VecDeque<News>>,
    /// Whether the graphics card still gets ready.
    preparing: Cell<bool>,
}

pub(crate) fn expected() -> Expected {
    Expected {
        app: "0.1.0".parse().expect("a version"),
        bevy: wrensmith_engine::BEVY.parse().expect("a version"),
        pulse: Pulse::default(),
    }
}

/// Starts the real engine and lets it in.
pub(crate) fn start(program: &str) -> Outcome<Running> {
    let_in(Process::start(program, |_| {})?)
}

pub(crate) fn let_in(mut process: Process) -> Outcome<Running> {
    let around = tempfile::tempdir()?;
    let door = Door::open(&Folders::inside(around.path(), Build::Release))?;
    process.invite(&door)?;
    let engine = door.wait(&expected(), LONG)?;
    Ok(Running {
        engine,
        process,
        waiting: RefCell::default(),
        preparing: Cell::new(false),
    })
}

pub(crate) fn view(width: u32, height: u32, scale: f32) -> Input {
    let size = PixelSize::new(width, height).and_then(|pixels| ViewSize::new(pixels, scale));
    Input::View {
        size: size.expect("a size"),
    }
}

pub(crate) fn pointer(x: f32, y: f32) -> Input {
    let to = Point::new(x, y).expect("a place");
    Input::PointerMoved { to }
}

pub(crate) const fn press(down: bool) -> Input {
    let button = Button::Left;
    Input::Button { button, down }
}

impl Running {
    pub(crate) fn open(&self, project: &Project) -> Outcome {
        let folder = (&project.root()?).into();
        Ok(self
            .engine
            .ask(OpenProject { folder }, LONG)
            .wait()
            .map(|_| ())?)
    }

    pub(crate) fn load(&self, path: &str) -> Result<Loaded, AskError> {
        let question = LoadScene { scene: scene(path) };
        self.engine.ask(question, LONG).wait()
    }

    /// Waits for a picture that shows this input and is as expected.
    pub(crate) fn wait_for_picture(
        &self,
        shows: InputNumber,
        fits: impl Fn(&Picture) -> bool,
    ) -> Outcome<Picture> {
        let start = Instant::now();
        let mut last = None;
        while start.elapsed() < LONG {
            match self.engine.picture() {
                Some(picture) if picture.input() >= shows && fits(&picture) => return Ok(picture),
                Some(picture) => last = Some(picture),
                None => thread::sleep(Duration::from_millis(1)),
            }
        }
        let last = last.map(|picture| (picture.size(), picture.input(), middle(&picture)));
        let log: Vec<String> = self.process.log.try_iter().collect();
        Err(format!("no such picture, and the last one is {last:?}, with {log:#?}").into())
    }

    /// Returns the next news, and keeps to itself that the graphics card gets ready.
    pub(crate) fn news(&self) -> Option<News> {
        self.listen();
        self.waiting.borrow_mut().pop_front()
    }

    fn listen(&self) {
        while let Some(news) = self.engine.news() {
            match news {
                News::Event(Event::Preparing { goes_on }) => self.preparing.set(goes_on),
                news => self.waiting.borrow_mut().push_back(news),
            }
        }
    }

    /// Counts the pictures until none came for half a second and the graphics card is ready, and
    /// returns the last one. It gives up after some seconds, so an engine that never rests is
    /// found by its number.
    pub(crate) fn settle(&self) -> (usize, Option<Picture>) {
        let (mut count, mut last, mut since) = (0, None, Instant::now());
        let (first, mut start) = (Instant::now(), Instant::now());
        while since.elapsed() < SETTLES && start.elapsed() < SETTLED {
            self.listen();
            if self.preparing.get() && first.elapsed() < LONG {
                (start, since) = (Instant::now(), Instant::now());
            }
            if let Some(picture) = self.engine.picture() {
                (count, last, since) = (count + 1, Some(picture), Instant::now());
            }
            thread::sleep(Duration::from_millis(1));
        }
        (count, last)
    }

    /// Waits for a problem that has this in its text.
    pub(crate) fn hear_problem(&self, part: &str) -> Outcome<Event> {
        let start = Instant::now();
        let mut others = Vec::new();
        while start.elapsed() < LONG {
            match self.news() {
                Some(News::Event(Event::Problem { file, text, reason }))
                    if text.as_str().contains(part) =>
                {
                    return Ok(Event::Problem { file, text, reason });
                }
                Some(News::Event(Event::Problem { text, .. })) => {
                    others.push(text.as_str().to_owned());
                }
                Some(News::Gone { how, .. }) => {
                    let log: Vec<String> = self.process.log.iter().collect();
                    return Err(format!("{how:?} after {others:?}, with {log:#?}").into());
                }
                Some(news) => others.push(format!("{news:?}")),
                None => thread::sleep(Duration::from_millis(1)),
            }
        }
        let log: Vec<String> = self.process.log.try_iter().collect();
        Err(format!("no problem with {part:?}, only {others:?}, with {log:#?}").into())
    }

    /// Waits until the connection is over.
    pub(crate) fn hear_end(&self) -> Outcome<News> {
        let start = Instant::now();
        while start.elapsed() < LONG {
            match self.news() {
                Some(news @ News::Gone { .. }) => return Ok(news),
                Some(_) => {}
                None => thread::sleep(Duration::from_millis(1)),
            }
        }
        Err("the engine stays".into())
    }
}

/// Returns a pixel as red, green and blue.
pub(crate) fn pixel(picture: &Picture, x: u32, y: u32) -> [u8; 3] {
    let at = usize::try_from(y * picture.size().width() + x).expect("a place") * 4;
    let pixels = picture.pixels();
    [pixels[at + 2], pixels[at + 1], pixels[at]]
}

pub(crate) fn middle(picture: &Picture) -> [u8; 3] {
    let size = picture.size();
    pixel(picture, size.width() >> 1, size.height() >> 1)
}

/// Whether a colour is mostly this one.
pub(crate) fn is_red([red, green, blue]: [u8; 3]) -> bool {
    red > 100 && red > green.saturating_mul(2) && red > blue.saturating_mul(2)
}

pub(crate) fn is_green([red, green, blue]: [u8; 3]) -> bool {
    green > 100 && green > red.saturating_mul(2) && green > blue.saturating_mul(2)
}
