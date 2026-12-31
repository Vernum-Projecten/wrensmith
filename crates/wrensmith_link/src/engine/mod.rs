// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The side of the engine: it joins the app, answers questions and shows pictures.

mod handle;
mod reply;
mod shared;
#[cfg(test)]
mod tests;
mod threads;

use std::fmt;
use std::io;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use semver::Version;

use crate::channel::{ROOM_FOR_PICTURES, Stream};
pub use crate::handshake::{Abilities, Introduction};
use crate::handshake::{Greeting, Invitation, Protocols, Welcome, WhyNot};
use crate::message::{Asked, Event, Input, InputNumber, Leaving, Refusal, reply_to};
use crate::picture::Numbered;
pub use crate::picture::{Drawing, DrawingError, PixelFormat};
use crate::queue::{Next, NoPlace, Queue};
use crate::wire::{
    Kind, LARGEST_GREETING, ReadError, Reader, Rubbish, WriteError, Writer, read_body,
};
pub use handle::{Ended, Handle, Working};
pub use reply::Reply;
pub(crate) use reply::ReplySlip;
pub use shared::LastPicture;
use shared::{Connection, Incoming, Outgoing, Shared};

/// How long the last messages may take when a [`Link`] is dropped.
const LAST_WORDS: Duration = Duration::from_secs(1);

/// The connection to the app. Dropping it says goodbye.
///
/// All of it can be used from several threads at once.
pub struct Link {
    shared: Arc<Shared>,
}

/// What comes from the app.
#[derive(Debug)]
#[non_exhaustive]
pub enum FromApp {
    /// A question that waits for its answer.
    Asked(Asked),
    /// The user did something in the view.
    Input {
        /// The number, which goes into the pictures that show it.
        number: InputNumber,
        /// What it is.
        input: Input,
    },
    /// An input that this version cannot read.
    UnknownInput {
        /// Its number.
        number: InputNumber,
    },
    /// The app is gone. This is the last message. Save nothing over the files of the user, and
    /// end the process.
    Gone(Gone),
}

/// How the connection to the app ended.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Gone {
    /// It said goodbye.
    Left,
    /// It is gone without a word, so it crashed or something ended it.
    Lost,
    /// It sent something that is no message.
    Rubbish(Rubbish),
}

/// The engine did not get in. End the process.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum JoinError {
    /// The app did not answer in time.
    #[error("the app did not answer in time")]
    TimedOut,
    /// The app is newer than this engine can work with.
    #[error("the app {app} is too new for this engine")]
    AppTooNew {
        /// The version of the app.
        app: Version,
    },
    /// The app is older than this engine can work with.
    #[error("the app {app} is too old for this engine")]
    AppTooOld {
        /// The version of the app.
        app: Version,
    },
    /// The project needs another Bevy than this engine has.
    #[error("the project needs an engine with another Bevy")]
    OtherBevy,
    /// The app does not want this engine, for a reason that this version does not know.
    #[error("the app refuses this engine")]
    Refused,
    /// The app says something that is no welcome.
    #[error("the app gives no answer that an engine can read")]
    NotUnderstood,
    /// The system did not let the two talk, or the app is gone.
    #[error("the app cannot be reached")]
    Connection(#[from] io::Error),
}

/// The app is far behind, or gone, so the event was not sent.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
#[error("the app does not take more events now")]
pub struct NotSent;

impl Link {
    /// Joins the app that gave this invitation.
    ///
    /// # Errors
    ///
    /// Returns an error when the app is gone, or when the two do not fit together.
    pub fn join(
        invitation: Invitation,
        introduction: Introduction,
        limit: Duration,
    ) -> Result<Self, JoinError> {
        // Pipes of Windows have no time limits, so a thread waits for the app.
        let joined = Arc::new(Queue::new(1));
        let result = Arc::clone(&joined);
        thread::Builder::new()
            .name("app door".to_owned())
            .spawn(move || result.put_always(knock(&invitation, introduction)))?;
        match joined.take_within(limit) {
            Next::Item(connection) => {
                let shared = Arc::new(Shared::new(connection?));
                threads::start(&shared).inspect_err(|_| shared.give_up())?;
                Ok(Self { shared })
            }
            Next::Nothing | Next::Closed => {
                joined.close();
                Err(JoinError::TimedOut)
            }
        }
    }

    /// Returns the version of the app.
    #[must_use]
    pub fn app(&self) -> &Version {
        &self.shared.connection.app
    }

    /// Returns the version of the protocol that both speak.
    #[must_use]
    pub fn protocol(&self) -> u32 {
        self.shared.connection.protocol
    }

    /// Takes the next message, if there is one.
    ///
    /// Call it in the main loop until it returns nothing. The app takes an engine that does
    /// not do that for some seconds for one that hangs.
    #[must_use]
    pub fn next(&self) -> Option<FromApp> {
        loop {
            match self.message(self.shared.inbox.take()) {
                Taken::Message(message) => return Some(message),
                Taken::Handled | Taken::Woken => {}
                Taken::Nothing => return None,
            }
        }
    }

    /// Returns what other threads need to reach this connection.
    #[must_use]
    pub fn handle(&self) -> Handle {
        Handle::new(Arc::clone(&self.shared))
    }

    /// Waits for the next message, at most until the next picture is due. It also ends when
    /// another thread calls [`Handle::wake`].
    #[must_use]
    pub fn next_within(&self, limit: Duration) -> Option<FromApp> {
        let due = Instant::now().checked_add(limit);
        loop {
            let incoming = self.shared.inbox.take_until(due, &self.shared.alarm);
            match self.message(incoming) {
                Taken::Message(message) => return Some(message),
                Taken::Handled => {}
                Taken::Nothing | Taken::Woken => return None,
            }
        }
    }

    /// Handles what the caller never sees.
    fn message(&self, incoming: Next<Incoming>) -> Taken {
        let Next::Item(incoming) = incoming else {
            return Taken::Nothing;
        };
        Taken::Message(match incoming {
            Incoming::Ping(number) => {
                self.shared.outbox.put_always(Outgoing::Pong(number));
                return Taken::Handled;
            }
            Incoming::Woken => {
                self.shared.is_awake();
                return Taken::Woken;
            }
            Incoming::Asked {
                number,
                question,
                cancelled,
            } => {
                let slip = ReplySlip::new(number, &question, cancelled, Arc::clone(&self.shared));
                if slip.is_cancelled() {
                    slip.refuse(Refusal::NotBegun);
                    return Taken::Handled;
                }
                FromApp::Asked(reply_to(question, slip))
            }
            Incoming::Input { number, input } => FromApp::Input { number, input },
            Incoming::UnknownInput { number } => FromApp::UnknownInput { number },
            Incoming::Gone(how) => FromApp::Gone(how),
        })
    }

    /// Tells the app something by itself.
    ///
    /// # Errors
    ///
    /// Returns an error when 256 messages wait already, or the app is gone.
    pub fn tell(&self, event: Event) -> Result<(), NotSent> {
        let sent = self.shared.outbox.put(Outgoing::Event(event));
        sent.map_err(|NoPlace| NotSent)
    }

    /// Shows a picture, and never waits.
    ///
    /// The one that waits to be sent, if any, is dropped here. Call it from one thread, so
    /// that the pictures keep their order.
    pub fn show(&self, drawing: Drawing) {
        let number = {
            let mut last = self.shared.last_picture();
            last.follow(drawing.input());
            last.number
        };
        drop(
            self.shared
                .pictures
                .put_newest(Numbered { number, drawing }),
        );
    }

    /// Returns what is known of the last picture that was shown, also when the app never gets it
    /// because a newer one took its place.
    #[must_use]
    pub fn last_picture(&self) -> LastPicture {
        *self.shared.last_picture()
    }

    /// Waits until the app has everything that was said so far, at most for this time. Returns
    /// whether it has. Call it before the process ends without a goodbye.
    #[must_use]
    pub fn flush(&self, limit: Duration) -> bool {
        self.shared.flush(limit)
    }

    /// Says goodbye with a reason, and waits up to a second until the app has it.
    pub fn leave(self, why: Leaving) {
        self.shared.leave(why, LAST_WORDS);
    }
}

/// What became of something in the inbox.
enum Taken {
    Message(FromApp),
    Handled,
    Woken,
    Nothing,
}

impl Drop for Link {
    fn drop(&mut self) {
        self.shared.leave(Leaving::Asked, LAST_WORDS);
    }
}

impl fmt::Debug for Link {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Link")
            .field("app", self.app())
            .finish_non_exhaustive()
    }
}

/// Makes both connections and shows the tokens.
fn knock(invitation: &Invitation, introduction: Introduction) -> Result<Connection, JoinError> {
    let messages = Stream::connect(&invitation.address)?;
    let greeting = Greeting::Messages {
        token: invitation.token.clone(),
        protocols: Protocols::OURS,
        introduction,
    };
    greet(&messages, &greeting)?;
    let Welcome::Messages {
        protocol,
        app,
        pictures: token,
    } = hear_welcome(&messages)?
    else {
        return Err(JoinError::NotUnderstood);
    };
    let pictures = Stream::connect(&invitation.address)?;
    pictures.make_room(ROOM_FOR_PICTURES);
    greet(&pictures, &Greeting::Pictures { token })?;
    match hear_welcome(&pictures)? {
        Welcome::Pictures {} => Ok(Connection {
            messages,
            pictures,
            protocol,
            app,
        }),
        Welcome::Messages { .. } | Welcome::Refused { .. } => Err(JoinError::NotUnderstood),
    }
}

fn greet(stream: &Stream, greeting: &Greeting) -> Result<(), JoinError> {
    let mut writer = Writer::new(stream, LARGEST_GREETING);
    writer
        .write(Kind::Greeting, 0, greeting)
        .map_err(|error| match error {
            WriteError::Gone(error) => JoinError::Connection(error),
            WriteError::DoesNotFit => JoinError::Connection(io::ErrorKind::InvalidInput.into()),
        })
}

/// Reads what the app says to a greeting. A refusal is an error.
fn hear_welcome(stream: &Stream) -> Result<Welcome, JoinError> {
    let mut reader = Reader::new(stream, LARGEST_GREETING);
    let frame = reader.read().map_err(|error| match error {
        ReadError::Gone(error) => JoinError::Connection(error),
        ReadError::Rubbish(_) => JoinError::NotUnderstood,
    })?;
    let welcome = Some(frame)
        .filter(|frame| frame.kind == Kind::Welcome)
        .and_then(|frame| read_body(frame.body))
        .ok_or(JoinError::NotUnderstood)?;
    match welcome {
        Welcome::Refused { why, app, .. } => Err(match why {
            WhyNot::EngineTooOld => JoinError::AppTooNew { app },
            WhyNot::EngineTooNew => JoinError::AppTooOld { app },
            WhyNot::OtherBevy => JoinError::OtherBevy,
            WhyNot::Unknown => JoinError::Refused,
        }),
        welcome => Ok(welcome),
    }
}

#[cfg(test)]
pub(crate) fn hear_welcome_for_tests(stream: &Stream) -> Result<(), JoinError> {
    hear_welcome(stream).map(|_| ())
}

/// Joins as an engine does, and gives the test both connections.
#[cfg(test)]
pub(crate) fn knock_for_tests(
    invitation: &Invitation,
    introduction: Introduction,
) -> Result<(Stream, Stream), JoinError> {
    knock(invitation, introduction).map(|connection| (connection.messages, connection.pictures))
}
