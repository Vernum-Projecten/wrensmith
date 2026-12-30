// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;
use std::path::PathBuf;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};

use async_channel::Receiver;
use wrensmith_link::app::Engine;
use wrensmith_link::message::{Event, PathInProject};

use crate::ask::{Ask, Asked, Pending};
use crate::bell::Bell;
use crate::room::Room;

/// The most news that the app has not looked at.
const MOST_NEWS: usize = 64;

/// The stack of the thread. Reading a scene calls itself for each bracket.
const STACK: usize = 16 * 1024 * 1024;

/// What the desk tells the app by itself.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum News {
    /// A scene changed, or something is wrong with one.
    Event(Event),
    /// The engine has the scene in front in its view.
    InView {
        /// The file of the scene.
        scene: PathInProject,
        /// Nothing stands in it, so its picture shows nothing.
        is_empty: bool,
    },
}

/// Looks at everything, for a test.
#[cfg(test)]
pub(crate) struct Look(pub(crate) Box<dyn FnOnce(&mut Room) + Send>);

#[cfg(test)]
impl std::fmt::Debug for Look {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Look")
    }
}

/// What comes to the thread of the desk.
#[derive(Debug)]
pub(crate) enum Message {
    Asked(Asked),
    Engine(Option<Arc<Engine>>),
    /// Something is done on another thread.
    LookRound,
    Close,
    #[cfg(test)]
    Test(Look),
    /// Ends as in a crash, without a last write.
    #[cfg(test)]
    Crash,
}

/// The open scenes of the app, on a thread of their own.
///
/// It closes when the last one of its clones is dropped, and writes unsaved edits down for the next
/// start.
#[derive(Clone, Debug)]
pub struct Desk {
    inner: Arc<Inner>,
    news: Receiver<News>,
}

#[derive(Debug)]
struct Inner {
    to: Sender<Message>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl Desk {
    /// Starts the thread. `recovery` is the folder for unsaved edits, from
    /// [`Recovery::folder`](wrensmith_scene::file::Recovery::folder). Without one nothing is kept for a
    /// crash.
    ///
    /// # Errors
    ///
    /// Returns an error when the system gives no thread.
    pub fn open(recovery: Option<PathBuf>) -> io::Result<Self> {
        let (to, inbox) = mpsc::channel();
        let (tell, news) = async_channel::bounded(MOST_NEWS);
        let bell = Bell::new(to.clone());
        let thread = thread::Builder::new()
            .name("scenes".to_owned())
            .stack_size(STACK)
            .spawn(move || work(Room::new(recovery, bell, tell), &inbox))?;
        let thread = Mutex::new(Some(thread));
        Ok(Self {
            inner: Arc::new(Inner { to, thread }),
            news,
        })
    }

    /// Asks something. The questions are answered in their order.
    pub fn ask<Q: Ask>(&self, question: Q) -> Pending<Q::Answer> {
        let (asked, pending) = question.begin();
        self.inner.send(Message::Asked(asked));
        pending
    }

    /// Gives the scenes an engine that draws the one in front, or none.
    ///
    /// Ask the engine to open the project before. A new engine gets the scene as it is now.
    pub fn draw_with(&self, engine: Option<Arc<Engine>>) {
        self.inner.send(Message::Engine(engine));
    }

    /// Waits for the next news. Returns nothing when the desk is closed.
    pub async fn next_news(&self) -> Option<News> {
        self.news.recv().await.ok()
    }

    /// Returns the next news, when there is some.
    #[must_use]
    pub fn news(&self) -> Option<News> {
        self.news.try_recv().ok()
    }

    /// Closes the desk and waits until the unsaved edits are written down, for less than a second.
    pub fn close(&self) {
        self.inner.close();
    }

    #[cfg(test)]
    pub(crate) fn send(&self, message: Message) {
        self.inner.send(message);
    }
}

impl Inner {
    fn send(&self, message: Message) {
        // A closed desk drops the question, and whoever waits hears that.
        let _is_open = self.to.send(message);
    }

    fn close(&self) {
        self.send(Message::Close);
        let mut thread = self.thread.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(thread) = thread.take()
            && thread.join().is_err()
        {
            tracing::error!("the thread of the scenes has a mistake");
        }
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        self.close();
    }
}

fn work(mut room: Room, inbox: &mpsc::Receiver<Message>) {
    loop {
        let mut next = inbox.recv_timeout(room.rest());
        // Everything that is there comes before the work, which is the same for one and for many.
        loop {
            match next {
                Ok(Message::Asked(asked)) => room.questions.add(asked),
                Ok(Message::Engine(engine)) => room.view.set_engine(engine),
                Ok(Message::LookRound) | Err(RecvTimeoutError::Timeout) => {}
                Ok(Message::Close) | Err(RecvTimeoutError::Disconnected) => {
                    room.work();
                    room.finish_with_the_disk();
                    return;
                }
                #[cfg(test)]
                Ok(Message::Test(look)) => (look.0)(&mut room),
                #[cfg(test)]
                Ok(Message::Crash) => return,
            }
            match inbox.try_recv() {
                Ok(message) => next = Ok(message),
                Err(_) => break,
            }
        }
        room.work();
    }
}
