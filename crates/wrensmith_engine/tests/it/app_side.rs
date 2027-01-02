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
    Event, Input, InputNumber, Key, Loaded, NamedKey, OpenProject, PixelSize, Point, Question,
    ReadView, ShowScene, ViewSize,
};
use wrensmith_project::{Build, Folders, ProjectRoot};
use wrensmith_scene::file;
use wrensmith_scene::{Mistake, OpenScene};

use crate::project::{Project, scene};
use crate::second_try;

pub(crate) type Outcome<T = ()> = Result<T, Box<dyn Error>>;

/// How many pictures follow the one that shows an input. The engine draws them for what Bevy
/// brings in a little later, see `pace::redraw`.
pub(crate) const AFTERWARDS: u64 = 2;

/// Longer than a still engine is silent, which has a round each second.
pub(crate) const QUIET: Duration = Duration::from_secs(4);

/// Longer than the slowest computer shows no sign of its work, when it draws with its processor.
pub(crate) const LONG: Duration = Duration::from_secs(120);

/// A process that ends with this value, also when a test fails.
pub(crate) struct Process {
    pub(crate) child: RefCell<Child>,
    log: Receiver<String>,
    /// What was read of the log while something else was looked for.
    read: RefCell<VecDeque<String>>,
}

/// What an engine logs while it gets the graphics card ready. No picture comes meanwhile.
const WORKS: [&str; 3] = [
    "a pipeline is ready",
    "a new pipeline",
    "the graphics card is slow",
];

/// How often a still view is drawn at most before a test gives up.
const MOST_TOUCHES: usize = 20;

/// So many pictures without a rest come from a view that never rests.
const MOST_PICTURES: u64 = 1000;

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
        second_try::check()?;
        let mut command = std::process::Command::new(program);
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        // A release build says only then when the view is still.
        if std::env::var_os("WRENSMITH_ENGINE_LOG").is_none() {
            command.env("WRENSMITH_ENGINE_LOG", "own");
        }
        prepare(&mut command);
        let mut child = command.spawn()?;
        let (tell, log) = channel();
        // There are no lines when the test gave the process another place for them.
        if let Some(lines) = child.stderr.take() {
            thread::spawn(move || {
                for line in BufReader::new(lines).lines().map_while(Result::ok) {
                    second_try::note(&line);
                    if tell.send(line).is_err() {
                        return;
                    }
                }
            });
        }
        Ok(Self {
            child: RefCell::new(child),
            log,
            read: RefCell::default(),
        })
    }

    /// Returns the next line, when one comes in this time.
    fn next_line(&self, limit: Duration) -> Result<String, RecvTimeoutError> {
        let read = self.read.borrow_mut().pop_front();
        read.map_or_else(|| self.log.recv_timeout(limit), Ok)
    }

    pub(crate) fn invite(&mut self, door: &Door) -> io::Result<()> {
        let input = self
            .child
            .get_mut()
            .stdin
            .take()
            .ok_or(io::ErrorKind::BrokenPipe)?;
        door.invitation().give(input)
    }

    /// Closes the input without a word, as an app does that is gone.
    pub(crate) fn close_input(&mut self) {
        drop(self.child.get_mut().stdin.take());
    }

    pub(crate) fn kill(&mut self) -> io::Result<()> {
        let child = self.child.get_mut();
        child.kill()?;
        child.wait().map(|_| ())
    }

    /// Waits until the process writes a line with this, and returns it.
    pub(crate) fn wait_for_line(&self, part: &str) -> Outcome<String> {
        loop {
            let line = self.next_line(LONG)?;
            if line.contains(part) {
                return Ok(line);
            }
        }
    }

    /// Returns what the process wrote since the last time.
    pub(crate) fn new_lines(&self) -> Vec<String> {
        let mut lines: Vec<String> = self.read.take().into();
        lines.extend(self.log.try_iter());
        lines
    }

    /// Returns the rest of the log, and how the process ended when it did. A process that goes on can write a line in
    /// each round, so this listens only for a while.
    fn last_words(&self) -> (Vec<String>, Option<ExitStatus>) {
        let (mut log, start) = (Vec::new(), Instant::now());
        loop {
            match self.next_line(QUIET.saturating_sub(start.elapsed())) {
                Ok(line) => log.push(line),
                Err(RecvTimeoutError::Timeout) => return (log, None),
                Err(RecvTimeoutError::Disconnected) => {
                    return (log, self.child.borrow_mut().wait().ok());
                }
            }
        }
    }

    /// Waits until the process ended by itself, and returns what it logged.
    pub(crate) fn finish(mut self) -> Outcome<(ExitStatus, Vec<String>)> {
        let mut log = Vec::new();
        loop {
            // The output of the process closes when it ends.
            match self.next_line(LONG) {
                Ok(line) => log.push(line),
                Err(RecvTimeoutError::Disconnected) => {
                    return Ok((self.child.get_mut().wait()?, log));
                }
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
        let child = self.child.get_mut();
        drop(child.kill());
        drop(child.wait());
        // `second_try` reads each line before it comes here, so this waits for the last one.
        let (lines, _) = self.last_words();
        if thread::panicking() {
            for line in lines {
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
    /// Whether the button of the pointer is down, as far as `touch` knows.
    pressed: Cell<bool>,
    /// The number of the last picture when the view was still.
    still_at: Cell<u64>,
    /// The project that the test opened, from which it reads the scenes as the app does.
    project: RefCell<Option<ProjectRoot>>,
}

/// The pictures around one input, also those that a newer one overtook.
pub(crate) struct Touch {
    /// The ones between the last time that the view was still and the first that shows this input.
    pub(crate) before: u64,
    /// The ones after that, until the view was still.
    pub(crate) after: u64,
    last: Picture,
}

/// What the engine says when nothing goes on: the last picture, the last input that it shows, and the
/// first picture that showed that one.
#[derive(Clone, Copy, Debug)]
struct Still {
    last: u64,
    first: u64,
    shows: u64,
}

impl Still {
    fn read(line: &str) -> Option<Self> {
        let (_, about) = line.split_once("the view is still last=")?;
        let (last, about) = about.split_once(" first=")?;
        let (first, shows) = about.split_once(" shows=")?;
        Some(Self {
            last: last.parse().ok()?,
            first: first.parse().ok()?,
            shows: shows.parse().ok()?,
        })
    }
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
    let engine = door.wait(&expected(), LONG).map_err(|error| {
        let (log, ended) = process.last_words();
        format!("{error}. The process ended: {ended:?}, with {log:#?}")
    })?;
    Ok(Running {
        engine,
        process,
        waiting: RefCell::default(),
        preparing: Cell::new(false),
        pressed: Cell::new(false),
        still_at: Cell::new(0),
        project: RefCell::default(),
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

/// A key that no tool of the view uses, so that a picture comes and nothing else happens. A button
/// of the pointer would select something.
pub(crate) const fn press(down: bool) -> Input {
    let key = Key::Named(NamedKey::Space);
    let again = false;
    Input::Key { key, down, again }
}

/// Returns what the app sends of a scene.
pub(crate) fn pieces_of(path: &str, text: &str) -> Result<Vec<ShowScene>, Mistake> {
    let pieces = OpenScene::from_file(text)?.document().hand_over();
    let count = u32::try_from(pieces.len()).expect("few pieces");
    let pieces = (0..count).zip(pieces);
    let pieces = pieces.map(|(at, piece)| ShowScene {
        scene: scene(path),
        version: 1,
        at,
        more: count - at - 1,
        piece: piece.into_bytes().into(),
    });
    Ok(pieces.collect())
}

impl Running {
    pub(crate) fn open(&self, project: &Project) -> Outcome {
        self.reads_from(project.root()?);
        let folder = project.trusted()?;
        let answer = self.engine.ask(OpenProject { folder }, LONG).wait();
        self.explain("open the project", answer).map(|_| ())
    }

    /// Takes the scenes from this project from now on.
    pub(crate) fn reads_from(&self, project: ProjectRoot) {
        *self.project.borrow_mut() = Some(project);
    }

    pub(crate) fn ask<Q: Question>(&self, question: Q) -> Result<Q::Answer, AskError> {
        self.engine.ask(question, LONG).wait()
    }

    /// Reads a scene as the app does, and puts it in the view.
    pub(crate) fn load(&self, path: &str) -> Outcome<Loaded> {
        let mut loaded = Loaded::default();
        for piece in self.pieces(path)? {
            loaded = self.explain(&format!("show {path}"), self.ask(piece))?;
        }
        Ok(loaded)
    }

    /// Reads a scene, and returns what the app sends of it.
    pub(crate) fn pieces(&self, path: &str) -> Outcome<Vec<ShowScene>> {
        let project = self.project.borrow();
        let project = project.as_ref().ok_or("no project is open")?;
        let text = file::read(&project.resolve(path)?)?;
        Ok(pieces_of(path, &text)?)
    }

    /// Adds to an error what was asked, and what this engine told and logged.
    pub(crate) fn explain<T>(&self, step: &str, answer: Result<T, AskError>) -> Outcome<T> {
        answer.map_err(|error| {
            let (log, ended) = self.process.last_words();
            let news: Vec<News> = std::iter::from_fn(|| self.news()).collect();
            format!(
                "{error:?} to \"{step}\". The process ended: {ended:?}. The engine told {news:?}, \
                 with {log:#?}"
            )
            .into()
        })
    }

    /// Waits for a picture that shows this input and is as expected. It gives up when the engine shows
    /// no sign of its work for a long time, however long all of it takes.
    pub(crate) fn wait_for_picture(
        &self,
        shows: InputNumber,
        fits: impl Fn(&Picture) -> bool,
    ) -> Outcome<Picture> {
        let mut last = None;
        // Another picture is no sign, because something that moves draws them without an end.
        let mut works = Instant::now();
        while works.elapsed() < LONG {
            match self.engine.picture() {
                Some(picture) if picture.input() >= shows && fits(&picture) => return Ok(picture),
                Some(picture) => last = Some(picture),
                None => thread::sleep(Duration::from_millis(1)),
            }
            self.read_log(|line| {
                if WORKS.iter().any(|sign| line.contains(sign)) {
                    works = Instant::now();
                }
            });
        }
        Err(self.explain_no_picture(last.as_ref()).into())
    }

    /// Looks at each new line of the log, and keeps it for others.
    fn read_log(&self, mut look: impl FnMut(&str)) {
        for line in self.process.log.try_iter() {
            look(&line);
            self.process.read.borrow_mut().push_back(line);
        }
    }

    /// Says what the engine told, and what it draws when it is made to draw once more. That parts
    /// a view that was not drawn again from a scene that lacks something.
    fn explain_no_picture(&self, last: Option<&Picture>) -> String {
        let about = |picture: &Picture| (picture.size(), picture.input(), middle(picture));
        let last = last.map(about);
        let input = self.engine.input(press(!self.pressed.get()));
        let (start, mut next) = (Instant::now(), None);
        while start.elapsed() < QUIET {
            next = self.engine.picture().or(next);
            thread::sleep(Duration::from_millis(1));
        }
        let next = next.as_ref().map(about);
        let preparing = self.is_preparing();
        let news: Vec<News> = std::iter::from_fn(|| self.news()).collect();
        let log = self.process.new_lines();
        format!(
            "no such picture, and the last one is {last:?}. After {input:?} it is {next:?}. The \
             graphics card gets ready: {preparing}. The engine told {news:?}, with {log:#?}"
        )
    }

    /// Returns the next news, and keeps to itself that the graphics card gets ready.
    pub(crate) fn news(&self) -> Option<News> {
        self.listen();
        self.waiting.borrow_mut().pop_front()
    }

    /// Returns all news about what went on until now, for a test that wants to see that something is not
    /// among it. Let the view come to rest first.
    pub(crate) fn all_news(&self) -> Outcome<Vec<News>> {
        // The messages of the engine keep their order, so this answer comes after the news.
        self.explain(
            "look at the view",
            self.engine.ask(ReadView {}, LONG).wait(),
        )?;
        Ok(std::iter::from_fn(|| self.news()).collect())
    }

    fn listen(&self) {
        while let Some(news) = self.engine.news() {
            match news {
                News::Event(Event::Preparing { goes_on }) => self.preparing.set(goes_on),
                news => self.waiting.borrow_mut().push_back(news),
            }
        }
    }

    /// Whether the engine says that the graphics card gets ready.
    pub(crate) fn is_preparing(&self) -> bool {
        self.listen();
        self.preparing.get()
    }

    /// Presses or releases a key, waits until the view is still, and counts the pictures around that.
    ///
    /// The engine says in its log which pictures it drew, so nothing here depends on how long anything
    /// takes, or on which of them this test sees.
    pub(crate) fn touch(&self) -> Outcome<Touch> {
        let down = !self.pressed.replace(!self.pressed.get());
        let input = self.engine.input(press(down));
        let (mut last, mut still) = (None::<Picture>, None::<Still>);
        let mut works = Instant::now();
        let (mut begin, mut count) = (None, 0);
        while works.elapsed() < LONG && count < MOST_PICTURES {
            if let Some(picture) = self.engine.picture() {
                count = picture.number() - *begin.get_or_insert(picture.number());
                last = Some(picture);
                works = Instant::now();
            } else {
                thread::sleep(Duration::from_millis(1));
            }
            self.read_log(|line| {
                if WORKS.iter().any(|sign| line.contains(sign)) {
                    works = Instant::now();
                }
                let new = Still::read(line).filter(|new| new.shows >= input.get());
                still = new.or(still);
            });
            if let Some(still) = still
                && let Some(last) = last.take_if(|last| last.number() >= still.last)
            {
                let before = still.first - self.still_at.replace(still.last) - 1;
                let after = still.last - still.first;
                return Ok(Touch {
                    before,
                    after,
                    last,
                });
            }
        }
        let last = last.map(|last| (last.number(), last.input()));
        let log = self.process.new_lines();
        Err(format!(
            "the view never rests after {input:?}: {count} pictures came, and the last one is {last:?}. \
             The engine says {still:?}, with {log:#?}"
        )
        .into())
    }

    /// Waits until the view is at rest, and returns the last picture. It fails when that does not
    /// happen.
    pub(crate) fn settle(&self) -> Outcome<Picture> {
        let mut pictures = Vec::new();
        for _ in 0..MOST_TOUCHES {
            let touch = self.touch()?;
            if touch.after <= AFTERWARDS && !self.is_preparing() {
                return Ok(touch.last);
            }
            pictures.push(touch.after);
        }
        Err(format!("the view never rests, and {pictures:?} pictures came after a key").into())
    }

    /// Waits for a problem that has this in its text.
    pub(crate) fn hear_problem(&self, part: &str) -> Outcome<Event> {
        let start = Instant::now();
        let mut others = Vec::new();
        while start.elapsed() < LONG {
            match self.news() {
                Some(News::Event(event @ Event::Problem { .. })) if says(&event, part) => {
                    return Ok(event);
                }
                Some(News::Event(Event::Problem { text, .. })) => {
                    others.push(text.as_str().to_owned());
                }
                Some(News::Gone { how, .. }) => {
                    let log = self.process.last_words().0;
                    return Err(format!("{how:?} after {others:?}, with {log:#?}").into());
                }
                Some(news) => others.push(format!("{news:?}")),
                None => thread::sleep(Duration::from_millis(1)),
            }
        }
        let log = self.process.new_lines();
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

/// Asks again and again until it is so.
pub(crate) fn wait_until(what: &str, is_so: impl Fn() -> Outcome<bool>) -> Outcome {
    let start = Instant::now();
    while !is_so()? {
        if start.elapsed() > LONG {
            return Err(format!("{what} never comes").into());
        }
        thread::sleep(Duration::from_millis(20));
    }
    Ok(())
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

fn says(event: &Event, part: &str) -> bool {
    matches!(event, Event::Problem { text, .. } if text.as_str().contains(part))
}
