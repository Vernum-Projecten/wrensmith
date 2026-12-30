// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use semver::Version;
use wrensmith_project::Folders;

use super::shared::Connection;
use super::{Engine, Expected};
use crate::awake::Patience;
use crate::channel::{Listener, ROOM_FOR_PICTURES, Stream, Timed};
use crate::handshake::{Greeting, Invitation, Protocols, Token, Welcome, WhyNot, same_line};
use crate::queue::{Next, Queue};
use crate::wire::{Kind, LARGEST_GREETING, Reader, WriteError, Writer, read_body};

/// Connections that may say who they are at the same time. The engine makes two.
const GUESTS_AT_ONCE: usize = 8;

/// How long a connection may take to say who it is, from its first byte to its last.
const SLOWEST: Duration = Duration::from_secs(3);

/// How long to wait when a connection cannot be accepted. The other side may just be gone.
const PAUSE: Duration = Duration::from_millis(20);

/// The place where one engine can come in. Nobody can come in after it.
///
/// Its socket is gone then. On Windows the name of the pipe stays until the engine is gone,
/// and whoever tries it gets an error after some seconds.
#[derive(Debug)]
pub struct Door {
    invitation: Invitation,
    guests: Arc<Queue<Guest>>,
    places: Arc<Queue<()>>,
    stop: Arc<AtomicBool>,
}

/// A connection that said who it is.
#[derive(Debug)]
struct Guest {
    stream: Stream,
    greeting: Greeting,
}

/// No engine came in.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum MeetError {
    /// It did not come in time.
    #[error("the engine did not come in time")]
    TimedOut,
    /// [`Stopper::stop`] was called, for example because the process of the engine ended.
    #[error("nobody waits for the engine any more")]
    Stopped,
    /// The engine is older than this app can work with. It needs an update.
    #[error("the engine {engine} is too old for this app")]
    EngineTooOld {
        /// The version of the engine.
        engine: Version,
    },
    /// The engine is newer than this app can work with. The app needs an update.
    #[error("the engine {engine} is too new for this app")]
    EngineTooNew {
        /// The version of the engine.
        engine: Version,
    },
    /// The engine has another Bevy than the project.
    #[error("the engine has Bevy {found}, and the project needs {expected}")]
    OtherBevy {
        /// The version that the project needs.
        expected: Version,
        /// The version in the engine.
        found: Version,
    },
    /// The system did not let the two talk.
    #[error("the connection to the engine broke")]
    Connection(#[source] io::Error),
}

/// Stops a [`Door::wait`] from another thread.
#[derive(Clone, Debug)]
pub struct Stopper(Arc<Queue<Guest>>);

impl Stopper {
    /// Ends the wait with [`MeetError::Stopped`]. It does nothing when the engine is in.
    pub fn stop(&self) {
        self.0.close();
    }
}

impl Door {
    /// Opens a door that only the user can come through.
    ///
    /// # Errors
    ///
    /// Returns an error when the system gives no place for a socket or a pipe.
    pub fn open(folders: &Folders) -> io::Result<Self> {
        let listener = Listener::open(folders)?;
        let invitation = Invitation {
            address: listener.address().clone(),
            token: Token::random()?,
        };
        let guests = Arc::new(Queue::new(GUESTS_AT_ONCE));
        let places = Arc::new(Queue::new(GUESTS_AT_ONCE));
        for _ in 0..GUESTS_AT_ONCE {
            places.put_always(());
        }
        let stop = Arc::new(AtomicBool::new(false));
        let door = Self {
            invitation,
            guests: Arc::clone(&guests),
            places: Arc::clone(&places),
            stop: Arc::clone(&stop),
        };
        thread::Builder::new()
            .name("engine door".to_owned())
            .spawn(move || accept_all(&listener, &stop, &guests, &places))?;
        Ok(door)
    }

    /// Returns what the engine needs to come in. Hand it over with [`Invitation::give`].
    #[must_use]
    pub const fn invitation(&self) -> &Invitation {
        &self.invitation
    }

    /// Returns a way to stop [`wait`](Self::wait), for when the process of the engine ends
    /// before it came in.
    #[must_use]
    pub fn stopper(&self) -> Stopper {
        Stopper(Arc::clone(&self.guests))
    }

    /// Waits for the engine, and agrees on a version with it.
    ///
    /// It takes as long as the engine needs to start, so call it on a background thread.
    ///
    /// # Errors
    ///
    /// Returns an error when the engine does not come, or does not fit. The engine hears why,
    /// and ends by itself.
    pub fn wait(self, expected: &Expected, limit: Duration) -> Result<Engine, MeetError> {
        let mut patience = Patience::new(limit);
        let mut welcomed: Option<(Connected, Token)> = None;
        loop {
            let guest = match self.guests.take_patiently(&mut patience) {
                Next::Item(guest) => guest,
                Next::Nothing => return Err(MeetError::TimedOut),
                Next::Closed => return Err(MeetError::Stopped),
            };
            // A guest with a wrong token hears nothing, and the engine can still come.
            match (guest.greeting, welcomed.take()) {
                (
                    Greeting::Messages {
                        token,
                        protocols,
                        introduction,
                    },
                    None,
                ) if token.is(&self.invitation.token) => {
                    let connected = Connected {
                        messages: guest.stream,
                        protocol: 0,
                        introduction,
                    };
                    welcomed = Some(connected.welcome(protocols, expected)?);
                }
                (Greeting::Pictures { token }, Some((connected, pictures)))
                    if token.is(&pictures) =>
                {
                    return connected.with_pictures(guest.stream, expected);
                }
                (_, before) => welcomed = before,
            }
        }
    }
}

/// An engine whose messages are connected, and its pictures not yet.
struct Connected {
    messages: Stream,
    protocol: u32,
    introduction: crate::handshake::Introduction,
}

impl Connected {
    /// Welcomes the engine, or tells it and the caller why not.
    fn welcome(
        mut self,
        protocols: Protocols,
        expected: &Expected,
    ) -> Result<(Self, Token), MeetError> {
        let fits = Protocols::OURS.in_common(protocols).and_then(|protocol| {
            same_line(&expected.bevy, &self.introduction.bevy)
                .then_some(protocol)
                .ok_or(WhyNot::OtherBevy)
        });
        let app = expected.app.clone();
        match fits {
            Ok(protocol) => {
                let pictures = Token::random().map_err(MeetError::Connection)?;
                let welcome = Welcome::Messages {
                    protocol,
                    app,
                    pictures: pictures.clone(),
                };
                say(&self.messages, &welcome)?;
                self.protocol = protocol;
                Ok((self, pictures))
            }
            Err(why) => {
                let protocols = Protocols::OURS;
                let refused = Welcome::Refused {
                    why,
                    protocols,
                    app,
                };
                // The caller hears the same, also when the engine is gone already.
                drop(say(&self.messages, &refused));
                let engine = self.introduction.engine;
                Err(match why {
                    WhyNot::EngineTooOld => MeetError::EngineTooOld { engine },
                    WhyNot::EngineTooNew => MeetError::EngineTooNew { engine },
                    WhyNot::OtherBevy | WhyNot::Unknown => MeetError::OtherBevy {
                        expected: expected.bevy.clone(),
                        found: self.introduction.bevy,
                    },
                })
            }
        }
    }

    fn with_pictures(self, pictures: Stream, expected: &Expected) -> Result<Engine, MeetError> {
        pictures.make_room(ROOM_FOR_PICTURES);
        say(&pictures, &Welcome::Pictures {})?;
        for stream in [&self.messages, &pictures] {
            stream.limit_waits(None).map_err(MeetError::Connection)?;
        }
        let connection = Connection {
            messages: self.messages,
            pictures,
            protocol: self.protocol,
            introduction: self.introduction,
        };
        Engine::start(connection, expected.pulse).map_err(MeetError::Connection)
    }
}

fn say(stream: &Stream, welcome: &Welcome) -> Result<(), MeetError> {
    let mut writer = Writer::new(stream, LARGEST_GREETING);
    writer
        .write(Kind::Welcome, 0, welcome)
        .map_err(|error| match error {
            WriteError::Gone(error) => MeetError::Connection(error),
            WriteError::DoesNotFit => MeetError::Connection(io::ErrorKind::InvalidData.into()),
        })
}

impl Drop for Door {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.guests.close();
        self.places.close();
        // Accepting waits for a connection, so make one. Without it the thread stays until
        // the process ends, and does nothing. When that thread is gone already, a pipe of
        // Windows can be busy for some seconds, and nobody waits for that here.
        let address = self.invitation.address.clone();
        let thread = thread::Builder::new().name("engine door end".to_owned());
        drop(thread.spawn(move || Stream::connect(&address)));
    }
}

fn accept_all(
    listener: &Listener,
    stop: &AtomicBool,
    guests: &Arc<Queue<Guest>>,
    places: &Arc<Queue<()>>,
) {
    // Without a place the next one waits outside, and is not sent away. It can be the engine.
    while places.take_waiting().is_some() {
        let place = Place(Arc::clone(places));
        if stop.load(Ordering::Acquire) {
            return;
        }
        let accepted = listener.accept();
        if stop.load(Ordering::Acquire) {
            return;
        }
        let Ok(stream) = accepted else {
            thread::sleep(PAUSE);
            continue;
        };
        let guests = Arc::clone(guests);
        let thread = thread::Builder::new().name("engine guest".to_owned());
        // Without a thread the connection closes.
        drop(thread.spawn(move || {
            if let Some(guest) = Guest::listen_to(stream) {
                // Nobody takes it when the wait is over, and the connection closes.
                guests.put_waiting(guest);
            }
            drop(place);
        }));
    }
}

impl Guest {
    /// Hears who it is, or nothing when it says something else.
    fn listen_to(stream: Stream) -> Option<Self> {
        // NOTE: our own design; whoever does not greet as an engine does gets no answer.
        stream.limit_waits(Some(SLOWEST)).ok()?;
        let mut reader = Reader::new(Timed::new(&stream, SLOWEST), LARGEST_GREETING);
        let frame = reader.read().ok()?;
        let greeting = (frame.kind == Kind::Greeting)
            .then(|| read_body(frame.body))
            .flatten()?;
        Some(Self { stream, greeting })
    }
}

/// One of the places for guests at the same time, which comes free when this is dropped.
struct Place(Arc<Queue<()>>);

impl Drop for Place {
    fn drop(&mut self) {
        self.0.put_always(());
    }
}
