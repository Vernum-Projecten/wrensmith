// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;
use std::sync::Arc;

use async_channel::Receiver;
use wrensmith_link::app::Engine;
use wrensmith_link::message::PathInProject;

use crate::ask::{Ask, DeskError, Pending, Reply};
use crate::desk::{Inner, Message, News};
use crate::questions::{Order, Wish};

/// Tells one open project from the next, also when both have the same folder.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ProjectNumber(pub(crate) u64);

/// What the desk gives for a project that opened.
#[derive(Debug)]
pub(crate) struct Opened {
    pub(crate) number: ProjectNumber,
    pub(crate) news: Receiver<News>,
}

/// A project that opened.
///
/// Every question about a scene goes through it, so it never reaches the scene of another project with the
/// same name. When another project opened since, each question gets [`DeskError::OtherProject`].
#[derive(Clone)]
pub struct Project {
    desk: Arc<Inner>,
    number: ProjectNumber,
    news: Receiver<News>,
}

impl Project {
    /// Asks something. The questions are answered in their order.
    pub fn ask<Q: Ask>(&self, question: Q) -> Pending<Q::Answer> {
        let (asked, pending) = question.begin();
        self.send(Wish::Ask(asked));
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

    /// Closes the project with its scenes. Saves on their way end first.
    pub fn close(&self, unsaved: Unsaved) -> Pending<()> {
        let (reply, pending) = Reply::new();
        self.send(Wish::CloseProject { unsaved, reply });
        pending
    }

    /// Gives the scenes an engine that draws the one in front, or none.
    ///
    /// The engine has to have this project open. A new one gets the scene as it is now. When the project
    /// closes, its engine gets no more scenes.
    pub fn draw_with(&self, engine: Option<Arc<Engine>>) {
        self.desk.send(Message::Engine(self.number, engine));
    }

    /// Waits for the next news. Returns nothing when the project is closed.
    pub async fn next_news(&self) -> Option<News> {
        self.news.recv().await.ok()
    }

    /// Returns the next news, when there is some.
    #[must_use]
    pub fn news(&self) -> Option<News> {
        self.news.try_recv().ok()
    }

    fn send(&self, wish: Wish) {
        let project = Some(self.number);
        self.desk.send(Message::Order(Order { project, wish }));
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
    pub async fn answer(self) -> Result<Project, DeskError> {
        let opened = self.pending.answer().await?;
        Ok(project(self.desk, opened))
    }

    /// Waits for the project. Never call it on the interface thread.
    ///
    /// # Errors
    ///
    /// Returns an error when it does not open.
    pub fn wait(self) -> Result<Project, DeskError> {
        let opened = self.pending.wait()?;
        Ok(project(self.desk, opened))
    }
}

fn project(desk: Arc<Inner>, opened: Opened) -> Project {
    Project {
        desk,
        number: opened.number,
        news: opened.news,
    }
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
