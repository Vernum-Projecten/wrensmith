// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;
use std::path::PathBuf;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};

use wrensmith_link::app::{AskError, Engine};
use wrensmith_link::message::{Event, InputNumber, PathInProject, ProjectFolder};

use crate::ask::Reply;
use crate::bell::Bell;
use crate::project::{Opening, ProjectNumber, Unsaved};
use crate::questions::{Order, Wish};
use crate::room::Room;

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
    /// [`Project::dragged`](crate::Project::dragged) has something new. This comes once until somebody
    /// looks.
    Dragged,
    /// The drag is over. Its edit came before this, when there is one.
    DragOver,
    /// The engine did not take the scene in front. It runs, so the scene is the likely reason. The scene is
    /// still open, and it comes into the view when it is loaded once more.
    NotInView {
        /// The file of the scene.
        scene: PathInProject,
        /// What the engine said.
        error: AskError,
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
    Order(Order),
    Engine(ProjectNumber, Option<Arc<Engine>>),
    DragBegins {
        project: ProjectNumber,
        press: InputNumber,
        with_copies: bool,
    },
    LetGo(ProjectNumber, InputNumber),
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
/// It closes when the last one of its clones and of its projects is dropped, and writes unsaved edits down for the next
/// start.
#[derive(Clone, Debug)]
pub struct Desk {
    inner: Arc<Inner>,
}

#[derive(Debug)]
pub(crate) struct Inner {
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
        let bell = Bell::new(to.clone());
        let thread = thread::Builder::new()
            .name("scenes".to_owned())
            .stack_size(STACK)
            .spawn(move || work(Room::new(recovery, bell), &inbox))?;
        let thread = Mutex::new(Some(thread));
        Ok(Self {
            inner: Arc::new(Inner { to, thread }),
        })
    }

    /// Opens a project. The one that is open closes first with its scenes, also when the new one cannot
    /// be opened. Saves on their way end before that.
    pub fn open_project(&self, folder: ProjectFolder, unsaved: Unsaved) -> Opening {
        let (reply, pending) = Reply::new();
        let wish = Wish::OpenProject {
            folder,
            unsaved,
            reply,
        };
        let project = None;
        self.inner.send(Message::Order(Order { project, wish }));
        Opening {
            desk: Arc::clone(&self.inner),
            pending,
        }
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
    pub(crate) fn send(&self, message: Message) {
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
                Ok(Message::Order(order)) => room.questions.add(order),
                Ok(Message::Engine(project, engine)) => room.draw_with(project, engine),
                Ok(Message::DragBegins {
                    project,
                    press,
                    with_copies,
                }) => room.drag_begins(project, press, with_copies),
                Ok(Message::LetGo(project, press)) => room.drag_let_go(project, press),
                Ok(Message::LookRound) | Err(RecvTimeoutError::Timeout) => {}
                Ok(Message::Close) | Err(RecvTimeoutError::Disconnected) => {
                    room.work();
                    room.end_drag();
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
