// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use async_channel::Receiver;
use wrensmith_link::app::Engine;
use wrensmith_link::message::{InputNumber, PathInProject};

use crate::ask::{Ask, DeskError, Pending, Reply};
use crate::copy::SceneCopy;
use crate::desk::{Inner, Message, News};
use crate::drag::DragView;
use crate::questions::Wish;

/// Tells one open project from the next, also when both have the same folder.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ProjectNumber(pub(crate) u64);

/// Who asks. The questions of each one are answered in their order.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Asker {
    Person,
    /// An agent, with a number that tells it from others.
    Agent(u64),
}

/// What the desk gives for a project that opened.
#[derive(Debug)]
pub(crate) struct Opened {
    pub(crate) number: ProjectNumber,
    pub(crate) news: Receiver<News>,
    pub(crate) dragged: DragSlot,
    pub(crate) asks: Arc<AtomicUsize>,
    pub(crate) refusals: Arc<AtomicUsize>,
}

/// The newest places of a drag. Older ones are of no use, so they do not wait in a row.
pub(crate) type DragSlot = Arc<Mutex<Option<DragView>>>;

/// A project that opened.
///
/// Every question about a scene goes through it, so it never reaches the scene of another project with the
/// same name. When another project opened since, each question gets [`DeskError::OtherProject`].
#[derive(Clone)]
pub struct Project {
    desk: Arc<Inner>,
    number: ProjectNumber,
    asker: Asker,
    /// How many windows ask the person about unsaved edits.
    asks: Arc<AtomicUsize>,
    /// How many edits of the person no scene took.
    refusals: Arc<AtomicUsize>,
}

impl Project {
    /// Returns the project for an agent. Call it once for each one.
    ///
    /// What the person drags belongs to nobody else. So a save, undo and everything else that would end the drag waits
    /// until the person lets go. After two seconds the agent gets [`DeskError::PersonIsMoving`]. Edits do not
    /// wait.
    #[must_use]
    pub fn for_agent(&self) -> Self {
        Self {
            asker: self.desk.next_agent(),
            ..self.clone()
        }
    }

    /// Says that the person decides about unsaved edits, until the answer is dropped.
    ///
    /// Take it before the first question to close with [`Unsaved::Keep`], and keep it until the last one is answered
    /// or the person goes on with the work. Meanwhile no agent changes a scene or writes a file, so a person who throws
    /// edits away does not find them saved. An agent waits two seconds, and then gets [`DeskError::PersonIsAsked`].
    pub fn person_decides(&self) -> PersonDecides {
        self.asks.fetch_add(1, Ordering::SeqCst);
        PersonDecides(self.clone())
    }

    /// Asks something. The questions are answered in their order.
    pub fn ask<Q: Ask>(&self, question: Q) -> Pending<Q::Answer> {
        let (asked, pending) = question.begin();
        self.send(Wish::Ask(asked));
        pending
    }

    /// Makes an edit of what the person still drags, and is answered when everything that was asked before is done. Wait
    /// for it before [`Project::unsaved`], which has no edit that is still on its way.
    pub fn finish_edits(&self) -> Pending<()> {
        let (reply, pending) = Reply::new();
        self.send(Wish::FinishEdits(reply));
        pending
    }

    /// Returns how many edits of the person no scene took since the project opened. It is another number after
    /// [`Project::finish_edits`] when one that was on its way is lost.
    #[must_use]
    pub fn refused_edits(&self) -> usize {
        self.refusals.load(Ordering::SeqCst)
    }

    /// Names the scenes with unsaved edits, and closes nothing. Ask the person about these, and hand them back with
    /// [`Unsaved::ThrowAway`]. One that is still being saved is among them.
    ///
    /// The answer comes at once, also while other questions wait for the disk.
    pub fn unsaved(&self) -> Pending<Vec<UnsavedScene>> {
        let (reply, pending) = Reply::new();
        self.desk.send(Message::ListUnsaved(self.number, reply));
        pending
    }

    /// Takes a scene with its unsaved edits as it is now, to write it somewhere else. Nothing comes when it has none any
    /// more. The answer comes at once, as with [`Project::unsaved`].
    pub fn copy(&self, scene: PathInProject) -> Pending<Option<SceneCopy>> {
        let (reply, pending) = Reply::new();
        self.desk.send(Message::Copy(self.number, scene, reply));
        pending
    }

    /// Closes a scene. A save on its way ends first.
    pub fn close_scene(&self, scene: PathInProject, unsaved: Unsaved) -> Pending<()> {
        let (reply, pending) = Reply::new();
        self.send(Wish::CloseScene {
            scene,
            unsaved,
            reply,
        });
        pending
    }

    /// Finds the scenes that start from this one, as they are now, also when that is not saved. It reads every scene of
    /// the project.
    pub fn who_uses(&self, scene: PathInProject) -> Pending<SceneUses> {
        let (reply, pending) = Reply::new();
        self.send(Wish::WhoUses(scene, reply));
        pending
    }

    /// Writes a copy of a scene as it is now, also with what is not saved. It gets the first of these names that is free,
    /// and never goes over a file that is there.
    pub fn copy_scene(&self, from: PathInProject, to: Vec<PathInProject>) -> Pending<()> {
        let (reply, pending) = Reply::new();
        self.send(Wish::CopyScene { from, to, reply });
        pending
    }

    /// Gives the file of a scene another name, and never goes over a file that is there. An open one keeps its steps of
    /// undo and its unsaved edits.
    ///
    /// With `follow`, the scenes that start from it get the new name too, or nothing is renamed when one of their files
    /// cannot be written. In an open one that is a step of undo.
    pub fn rename_scene(
        &self,
        from: PathInProject,
        to: PathInProject,
        follow: bool,
    ) -> Pending<()> {
        let (reply, pending) = Reply::new();
        self.send(Wish::RenameScene {
            from,
            to,
            follow,
            reply,
        });
        pending
    }

    /// Closes the project with its scenes. Saves on their way end first. Before the person is asked about unsaved edits,
    /// take [`Project::person_decides`].
    pub fn close(&self, unsaved: Unsaved) -> Pending<()> {
        let (reply, pending) = Reply::new();
        self.send(Wish::CloseProject { unsaved, reply });
        pending
    }

    /// Takes back what the person changed with this [gesture](wrensmith_link::message::SceneCommand::gesture), such as a
    /// value that was dragged until somebody pressed Escape. It is as if it had never begun, so nobody can do it again,
    /// and what could be done again before it can be so now.
    ///
    /// The answer is false when nothing was taken back, because the gesture is over: somebody else edited the scene
    /// since, or it was saved. The change stays then, and an ordinary edit has to bring the old value back.
    pub fn call_off(&self, scene: PathInProject, gesture: u64) -> Pending<bool> {
        let (reply, pending) = Reply::new();
        self.send(Wish::CallOff {
            scene,
            gesture,
            reply,
        });
        pending
    }

    /// Gives the scenes an engine that draws the one in front, or none.
    ///
    /// The engine has to have this project open. A new one gets the scene as it is now. When the project
    /// closes, its engine gets no more scenes.
    pub fn draw_with(&self, engine: Option<Arc<Engine>>) {
        self.desk.send(Message::Engine(self.number, engine));
    }

    /// Says whether the game reads the lists of values in a scene. The app knows it from the version of the library.
    pub fn game_reads_lists(&self, now: ReadsLists) {
        self.desk.send(Message::ReadsLists(self.number, now));
    }

    /// Says that the person pressed the button of the mouse in the view of the scene in front. Pass the
    /// press on to the engine first, which gives its number.
    ///
    /// Without it the engine cannot move anything. `with_copies` is whether Shift was down.
    pub fn drag_begins(&self, press: InputNumber, with_copies: bool) {
        self.desk.send(Message::DragBegins {
            project: self.number,
            press,
            with_copies,
        });
    }

    /// Says that the person let go, after the engine got that too. An engine that hangs then has two
    /// seconds.
    pub fn let_go(&self, press: InputNumber) {
        self.desk.send(Message::LetGo(self.number, press));
    }

    /// Says that another program can have changed scenes that are not open. The desk then looks again whether an open one
    /// is inside itself through them, and its news says so.
    pub fn other_scenes_changed(&self) {
        self.desk.send(Message::OtherScenesChanged(self.number));
    }

    fn send(&self, wish: Wish) {
        self.desk.order(Some(self.number), self.asker, wish);
    }
}

/// The person decides about unsaved edits as long as this is there.
///
/// Drop it after the answer to [`Unsaved::ThrowAway`], and not before, or a save that waits can come first. It keeps the
/// desk open as a [`Project`] does. The last one of them closes the desk and waits for the disk, so that must never
/// happen on the thread of a window.
#[must_use = "agents go on as soon as it is dropped"]
#[derive(Debug)]
pub struct PersonDecides(Project);

impl Drop for PersonDecides {
    fn drop(&mut self) {
        self.0.asks.fetch_sub(1, Ordering::SeqCst);
        // Agents may wait for this.
        self.0.desk.send(Message::LookRound);
    }
}

/// What the desk tells about a project by itself.
///
/// There is one for each project that opens, and it cannot be copied. Two would take the news from each other.
#[derive(Debug)]
pub struct ProjectNews {
    news: Receiver<News>,
    dragged: DragSlot,
}

impl ProjectNews {
    /// Waits for the next news. Returns nothing when the project is closed.
    pub async fn next(&self) -> Option<News> {
        self.news.recv().await.ok()
    }

    /// Returns the next news, when there is some.
    #[must_use]
    pub fn now(&self) -> Option<News> {
        self.news.try_recv().ok()
    }

    /// Takes the newest places of the drag that goes on.
    #[must_use]
    pub fn dragged(&self) -> Option<DragView> {
        let mut slot = self.dragged.lock().unwrap_or_else(PoisonError::into_inner);
        slot.take()
    }
}

impl fmt::Debug for Project {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Project").field(&self.number.0).finish()
    }
}

/// A project on its way. Dropping it can take the question back.
#[must_use = "dropping it can take the question back"]
#[derive(Debug)]
pub struct Opening {
    pub(crate) desk: Arc<Inner>,
    pub(crate) pending: Pending<Opened>,
}

impl Opening {
    /// Waits for the project in a task.
    ///
    /// # Errors
    ///
    /// Returns an error when it does not open.
    pub async fn answer(self) -> Result<(Project, ProjectNews), DeskError> {
        let opened = self.pending.answer().await?;
        Ok(project(self.desk, opened))
    }

    /// Waits for the project. Never call it on the interface thread.
    ///
    /// # Errors
    ///
    /// Returns an error when it does not open.
    pub fn wait(self) -> Result<(Project, ProjectNews), DeskError> {
        let opened = self.pending.wait()?;
        Ok(project(self.desk, opened))
    }
}

fn project(desk: Arc<Inner>, opened: Opened) -> (Project, ProjectNews) {
    let project = Project {
        desk,
        number: opened.number,
        asker: Asker::Person,
        asks: opened.asks,
        refusals: opened.refusals,
    };
    let news = ProjectNews {
        news: opened.news,
        dragged: opened.dragged,
    };
    (project, news)
}

/// The scenes that start from a scene.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SceneUses {
    /// Their files, in the order of their names.
    pub scenes: Vec<PathInProject>,
    /// Whether a folder could not be read, so that one can be missing.
    pub is_incomplete: bool,
}

/// Whether the game reads the lists of values in a scene. An older library leaves them out (ADR 0062).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[non_exhaustive]
pub enum ReadsLists {
    /// It does.
    Yes,
    /// Its library is too old, so no command writes the first one of a scene.
    No,
    /// Nobody knows the version of its library.
    #[default]
    Unknown,
}

/// What happens to edits that are not saved.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[non_exhaustive]
pub enum Unsaved {
    /// Nothing closes when there are some, and [`DeskError::UnsavedEdits`] names them.
    #[default]
    Keep,
    /// These go, because the person said so. When a scene has other edits by then, nothing closes, and
    /// [`DeskError::UnsavedEdits`] names all of them again.
    ThrowAway(Vec<UnsavedScene>),
}

/// A scene with unsaved edits, as it was when somebody was asked about it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UnsavedScene {
    pub(crate) scene: PathInProject,
    /// The scene can be closed and opened again, and then its revisions count from the start.
    pub(crate) opened: u64,
    pub(crate) revision: u64,
}

impl UnsavedScene {
    /// Returns the file of the scene.
    #[must_use]
    pub const fn scene(&self) -> &PathInProject {
        &self.scene
    }
}
