// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The app against an engine that sends whatever a test wants.

mod door;
mod hostile;
mod last_state;

use std::error::Error;
use std::io::Write as _;
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use wrensmith_project::{Build, Folders};

use super::shared::{Connection, Shared};
use super::{Door, Engine, Expected, Gone, News, Pulse};
use crate::channel::{Listener, Stream};
use crate::engine::knock_for_tests;
use crate::handshake::{Abilities, Introduction};
use crate::in_time::finish;
use crate::wire::{Kind, LARGEST_MESSAGE, Reader, Writer};

pub(crate) type Outcome = Result<(), Box<dyn Error>>;

/// Much longer than anything here takes, so a slow computer does not fail the tests.
pub(crate) const LONG: Duration = Duration::from_secs(30);

/// Never asks whether the engine is there.
pub(crate) const NO_PULSE: Pulse = Pulse {
    every: LONG,
    patience: LONG,
};

pub(crate) fn expected(pulse: Pulse) -> Expected {
    Expected {
        app: "0.1.0".parse().expect("a version"),
        bevy: "0.20.1".parse().expect("a version"),
        pulse,
    }
}

pub(crate) fn introduction() -> Introduction {
    Introduction {
        engine: "0.1.0".parse().expect("a version"),
        bevy: "0.20.3".parse().expect("a version"),
        abilities: Abilities::all(),
    }
}

/// An engine that says what a test wants.
struct Puppet {
    messages: Stream,
    pictures: Stream,
}

impl Puppet {
    fn say(&self, kind: Kind, number: u64, body: &impl Serialize) -> Outcome {
        Writer::new(&self.messages, LARGEST_MESSAGE).write(kind, number, body)?;
        Ok(())
    }

    fn say_bytes(&self, bytes: &[u8]) -> Outcome {
        (&self.messages).write_all(bytes)?;
        Ok(())
    }

    /// Reads until a message of this kind comes, and returns its number.
    fn hear(&self, kind: Kind) -> Result<u64, Box<dyn Error>> {
        // Each message stands alone here, because the app waits after it.
        let mut reader = Reader::new(&self.messages, LARGEST_MESSAGE);
        loop {
            let frame = reader.read()?;
            if frame.kind == kind {
                return Ok(frame.number);
            }
        }
    }
}

fn meet(pulse: Pulse) -> Result<(Engine, Puppet), Box<dyn Error>> {
    let around = tempfile::tempdir()?;
    let door = Door::open(&Folders::inside(around.path(), Build::Release))?;
    let invitation = door.invitation().clone();
    let engine = thread::spawn(move || knock_for_tests(&invitation, introduction()));
    let app = door.wait(&expected(pulse), LONG)?;
    let (messages, pictures) = finish("the engine joins", engine)?;
    Ok((app, Puppet { messages, pictures }))
}

/// Both sides of nothing, for a test that plays the threads itself.
fn shared_without_threads(pulse: Pulse) -> Result<Shared, Box<dyn Error>> {
    let around = tempfile::tempdir()?;
    let listener = Listener::open(&Folders::inside(around.path(), Build::Release))?;
    // Windows has room for the next one only after this one is accepted.
    let connect = || {
        let ours = Stream::connect(listener.address())?;
        listener.accept().map(|_| ours)
    };
    let connection = Connection {
        messages: connect()?,
        pictures: connect()?,
        protocol: 1,
        introduction: introduction(),
    };
    Ok(Shared::new(connection, pulse))
}

/// Waits for the next news.
fn hear(engine: &Engine) -> Option<News> {
    match engine.shared.news.take_within(LONG) {
        crate::queue::Next::Item(news) => Some(news),
        _ => None,
    }
}

/// Waits until the engine is gone, and returns how it went.
fn end_of(engine: &Engine) -> Option<Gone> {
    let start = Instant::now();
    while start.elapsed() < LONG {
        if let News::Gone { how, .. } = hear(engine)? {
            return Some(how);
        }
    }
    None
}
