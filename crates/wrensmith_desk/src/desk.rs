// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use wrensmith_link::app::{AskError, Engine};
use wrensmith_link::message::{Event, InputNumber, PathInProject, ProjectFolder};

use crate::ask::{DeskError, Reply};
use crate::bell::Bell;
use crate::closing::{Closing, Writes};
use crate::copy::SceneCopy;
use crate::drag::END;
use crate::project::{Asker, Opening, ProjectNumber, ReadsLists, Unsaved, UnsavedScene};
use crate::questions::{Order, Wish};
use crate::room::Room;

/// The stack of the thread. Reading a scene calls itself for each bracket.
const STACK: usize = 16 * 1024 * 1024;

/// The most questions that wait. After that the answer is [`DeskError::TooMany`].
const MOST_QUESTIONS: usize = 256;

/// The most questions that wait when an agent asks one more. The rest of the row is for the person.
const MOST_WITH_AGENTS: usize = 192;

/// The most that waits for the thread. Beside the questions there is room for the mouse and for bells.
const MOST_WAITING: usize = 4 * MOST_QUESTIONS;

/// How long the desk rests at most while it does the last things that somebody asked for.
const LAST_REST: Duration = Duration::from_millis(10);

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
    /// [`ProjectNews::dragged`](crate::ProjectNews::dragged) has something new. This comes once until somebody
    /// looks.
    Dragged,
    /// The scene did not take what the person dragged, so the things are back. [`News::DragOver`] comes after it.
    DragRefused(DeskError),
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
    ReadsLists(ProjectNumber, ReadsLists),
    DragBegins {
        project: ProjectNumber,
        press: InputNumber,
        with_copies: bool,
    },
    LetGo(ProjectNumber, InputNumber),
    OtherScenesChanged(ProjectNumber),
    ListUnsaved(ProjectNumber, Reply<Vec<UnsavedScene>>),
    Copy(ProjectNumber, PathInProject, Reply<Option<SceneCopy>>),
    /// Something is done on another thread.
    LookRound,
    Close(Writes),
    #[cfg(test)]
    Test(Look),
    /// Ends as in a crash, without a last write.
    #[cfg(test)]
    Crash,
}

/// The open scenes of the app, on a thread of their own.
///
/// Close it with [`Desk::close`] before the app ends, which says what could not be written down. When the last one of
/// its clones and of its projects is dropped, it closes too, and waits as long as the disk takes.
#[derive(Clone, Debug)]
pub struct Desk {
    inner: Arc<Inner>,
}

#[derive(Debug)]
pub(crate) struct Inner {
    to: SyncSender<Message>,
    /// How many questions wait.
    questions: Arc<AtomicUsize>,
    /// How many agents there were.
    agents: AtomicU64,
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
        let (to, inbox) = mpsc::sync_channel(MOST_WAITING);
        let bell = Bell::new(to.clone());
        let thread = thread::Builder::new()
            .name("scenes".to_owned())
            .stack_size(STACK)
            .spawn(move || work(Room::new(recovery, bell), &inbox))?;
        let thread = Mutex::new(Some(thread));
        Ok(Self {
            inner: Arc::new(Inner {
                to,
                questions: Arc::default(),
                agents: AtomicU64::default(),
                thread,
            }),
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
        self.inner.order(None, Asker::Person, wish);
        Opening {
            desk: Arc::clone(&self.inner),
            pending,
        }
    }

    /// Closes the desk, and writes the unsaved edits down for the next start. What was asked before that is still
    /// done. Questions get [`DeskError::Closed`] from now on.
    ///
    /// Only the disk decides how long that takes. The answer says what is still to be written, so the app can go on
    /// waiting or ask the person.
    pub fn close(&self) -> Closing {
        self.inner.close()
    }

    #[cfg(test)]
    pub(crate) fn send(&self, message: Message) {
        self.inner.send(message);
    }
}

impl Inner {
    pub(crate) fn send(&self, message: Message) {
        // A closed desk drops the question, and whoever waits hears that.
        if let Err(TrySendError::Full(message)) = self.to.try_send(message) {
            tracing::error!("the scenes are too busy");
            if let Message::Order(order) = message {
                order.wish.refuse(DeskError::TooMany);
            }
        }
    }

    pub(crate) fn next_agent(&self) -> Asker {
        Asker::Agent(self.agents.fetch_add(1, Ordering::Relaxed))
    }

    pub(crate) fn order(&self, project: Option<ProjectNumber>, asker: Asker, wish: Wish) {
        let most = match asker {
            Asker::Person => MOST_QUESTIONS,
            Asker::Agent(_) => MOST_WITH_AGENTS,
        };
        let seat = Seat::take(&self.questions, most);
        let Some(seat) = seat else {
            return wish.refuse(DeskError::TooMany);
        };
        self.send(Message::Order(Order {
            project,
            asker,
            wish,
            seat,
        }));
    }

    fn close(&self) -> Closing {
        let (writes, closing) = Writes::new();
        // It waits for a place in the row, because this may not get lost. A closed desk has nothing to write.
        let _is_open = self.to.send(Message::Close(writes));
        closing
    }
}

/// The place of a question in the row. It is free again when somebody begins with the question.
#[derive(Debug)]
pub(crate) struct Seat(Arc<AtomicUsize>);

impl Seat {
    fn take(taken: &Arc<AtomicUsize>, most: usize) -> Option<Self> {
        let seat = Self(Arc::clone(taken));
        (taken.fetch_add(1, Ordering::Relaxed) < most).then_some(seat)
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        // After `Desk::close` there is nothing left to write, and this comes back at once.
        drop(self.close());
        let mut thread = self.thread.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(thread) = thread.take()
            && thread.join().is_err()
        {
            tracing::error!("the thread of the scenes has a mistake");
        }
    }
}

fn work(mut room: Room, inbox: &mpsc::Receiver<Message>) {
    loop {
        let mut next = inbox.recv_timeout(room.rest());
        // Everything that is there comes before the work, which is the same for one and for many.
        loop {
            match next {
                Ok(Message::Order(order)) => room.add_question(order),
                Ok(Message::Engine(project, engine)) => room.draw_with(project, engine),
                Ok(Message::ReadsLists(project, now)) => room.game_reads_lists(project, now),
                Ok(Message::DragBegins {
                    project,
                    press,
                    with_copies,
                }) => room.drag_begins(project, press, with_copies),
                Ok(Message::LetGo(project, press)) => room.drag_let_go(project, press),
                Ok(Message::OtherScenesChanged(project)) => room.other_scenes_changed(project),
                Ok(Message::ListUnsaved(project, reply)) => room.list_unsaved(project, reply),
                Ok(Message::Copy(project, scene, reply)) => room.copy(project, &scene, reply),
                Ok(Message::LookRound) | Err(RecvTimeoutError::Timeout) => {}
                Ok(Message::Close(writes)) => return finish(room, inbox, writes),
                // Whoever holds the other end sends the message above first.
                Err(RecvTimeoutError::Disconnected) => {
                    return finish(room, inbox, Writes::new().0);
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

/// Does the last things before the thread ends.
fn finish(mut room: Room, inbox: &mpsc::Receiver<Message>, writes: Writes) {
    room.questions.is_the_end = true;
    room.questions.until_the_end = Instant::now().checked_add(END);
    room.work();
    // Somebody asked before this, for example for a save.
    while room.waits_for_a_drag() || room.questions.are_left() {
        writes.are_left(room.unsaved_scenes());
        // The engine and the disk ring. Whoever asks something now hears that the desk is closed.
        drop(inbox.recv_timeout(room.rest().min(LAST_REST)));
        room.work();
    }
    room.end_drag();
    room.finish_with_the_disk(writes);
}
