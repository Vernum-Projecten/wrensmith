// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The scenes that are open in a window. They live in the app, so an engine that ends takes none of
//! them along (ADR 0048).
//!
//! The desk reads and watches the files on threads of its own, and nothing here waits for it.

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use async_channel::Receiver;
use gpui_kit::{App, AppContext as _, Context, EventEmitter, FutureExt as _, Global, Task};
use wrensmith_desk::{Desk, DeskError, News, Project, ProjectNews, Unsaved, kept_scenes};
use wrensmith_link::app::{AskError, Engine as Link};
use wrensmith_link::message::{
    Event, LoadScene, LookAtScene, PathInProject, ProjectFolder, Refusal, SaveScene, SceneFile,
    SceneState,
};
use wrensmith_project::ProjectRoot;
use wrensmith_scene::file::Recovery;

use crate::{tasks, tools};

/// How long the disk may take for a scene.
const ANSWERS: Duration = Duration::from_secs(120);

/// What became of a scene.
#[derive(Debug)]
pub(crate) enum Opened {
    /// It is on its way from the disk.
    Opens,
    IsOpen(SceneState),
    Refused(Refusal),
    /// The disk gives no answer.
    TookTooLong,
}

/// Why a scene was not saved.
#[derive(Debug)]
pub(crate) enum NotSaved {
    Said(DeskError),
    /// The disk gives no answer.
    TookTooLong,
}

/// What the scenes tell the engine of their window.
pub(crate) enum Heard {
    /// A scene is open, and it is the one that the desk would give an engine.
    InFront(PathInProject),
    /// The engine has this scene in its view.
    InView(PathInProject),
    /// The engine did not take this scene.
    NotInView {
        scene: PathInProject,
        error: AskError,
    },
    /// Something is wrong with a scene, or not any more.
    Problem(Event),
    /// The folder is not there, or is another one.
    LacksTheFolder,
}

impl EventEmitter<Heard> for OpenScenes {}

/// The open scenes of one project.
#[derive(Default)]
pub(crate) struct OpenScenes {
    // The tasks hold the desk too. They go first, so that the last one of it goes in `let_go`.
    opening: Option<Task<()>>,
    asking: Option<Asking>,
    hears: Option<Task<()>>,
    held: Option<Held>,
    scenes: BTreeMap<PathInProject, Opened>,
    /// The scenes whose tab is gone. Such a one closes as soon as the disk has it.
    left: BTreeSet<PathInProject>,
    /// The scenes with unsaved edits that an earlier desk left.
    kept: BTreeSet<PathInProject>,
    looks: Option<Task<()>>,
    /// The scene that the desk has in front.
    front: Option<PathInProject>,
    /// The scene that is asked for as soon as the project is open.
    wanted: Option<PathInProject>,
}

/// The desks that closed, of every window. Each one still writes what nobody saved.
#[derive(Default)]
struct Closing(Vec<Writes>);

impl Global for Closing {}

#[derive(Clone)]
struct Writes {
    folder: PathBuf,
    /// Nobody sends anything. The end of the channel is the sign.
    ends: Receiver<()>,
}

impl Closing {
    fn now(cx: &mut App) -> Vec<Writes> {
        let Self(all) = cx.default_global();
        all.retain(|writes| !writes.ends.is_closed());
        all.clone()
    }
}

/// Waits until no desk writes for this folder any more.
async fn until_written(all: Vec<Writes>, folder: &Path) {
    for writes in all.iter().filter(|writes| writes.folder == folder) {
        while writes.ends.recv().await.is_ok() {}
    }
}

/// A desk with its project.
struct Held {
    folder: ProjectFolder,
    desk: Desk,
    /// Nothing while the project opens.
    project: Option<Project>,
}

/// A scene that the desk reads.
struct Asking {
    scene: PathInProject,
    _task: Task<()>,
}

impl OpenScenes {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        cx.on_release(Self::write_and_close).detach();
        Self::default()
    }

    /// Whether an engine would get this scene now.
    pub(crate) fn is_in_front(&self, scene: &PathInProject) -> bool {
        self.front.as_ref() == Some(scene)
    }

    /// Returns what became of a scene, once somebody wanted it.
    pub(crate) fn get(&self, scene: &PathInProject) -> Option<&Opened> {
        self.scenes.get(scene)
    }

    /// Returns how every open scene stands, also those without a tab.
    pub(crate) fn all_open(&self) -> impl Iterator<Item = (&PathInProject, &SceneState)> {
        self.scenes
            .iter()
            .filter_map(|(scene, opened)| match opened {
                Opened::IsOpen(state) => Some((scene, state)),
                _ => None,
            })
    }

    /// Returns the scenes that are not open and have unsaved edits from an earlier time.
    pub(crate) fn kept(&self) -> impl Iterator<Item = &PathInProject> {
        let is_open = |scene: &&PathInProject| matches!(self.get(scene), Some(Opened::IsOpen(_)));
        self.kept.iter().filter(move |scene| !is_open(scene))
    }

    /// Looks for the unsaved edits that an earlier desk left for this folder.
    pub(crate) fn look_for_kept(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        self.kept.clear();
        let Some(recovery) = tools::folders(cx).map(|folders| Recovery::folder(&folders)) else {
            return;
        };
        let writes = Closing::now(cx);
        let look = cx.background_spawn(async move {
            let game = ProjectRoot::open(&folder).ok()?;
            until_written(writes, game.folder()).await;
            kept_scenes(&recovery, &game)
                .inspect_err(|error| tracing::warn!(%error, "nobody knows which edits were kept"))
                .ok()
        });
        self.looks = Some(cx.spawn(async move |this, cx| {
            let Some(kept) = look.await else { return };
            // Fails when the window closed in the meantime.
            drop(this.update(cx, |this, cx| {
                this.kept = kept.into_iter().collect();
                cx.notify();
            }));
        }));
        cx.notify();
    }

    /// Returns a scene that only the app still has, the one in front before the others.
    pub(crate) fn not_on_the_disk(&self) -> Option<&PathInProject> {
        let gone = || {
            self.all_open()
                .filter(|(_, state)| state.file == SceneFile::Gone)
        };
        let front = gone().find(|(scene, _)| self.is_in_front(scene));
        front.or_else(|| gone().next()).map(|(scene, _)| scene)
    }

    /// Opens a scene of this folder and puts it in front. One that is open already is not read again.
    ///
    /// Look at the folder right before. Another folder than the last one gets a desk of its own.
    pub(crate) fn load(
        &mut self,
        folder: ProjectFolder,
        scene: &PathInProject,
        cx: &mut Context<Self>,
    ) {
        if self.held.as_ref().is_some_and(|held| held.folder != folder) {
            self.let_go(cx);
        }
        if self.asking.as_ref().is_some_and(|it| it.scene == *scene) {
            return;
        }
        self.left.remove(scene);
        // The question about another scene is taken back.
        self.asking = None;
        // What was wrong with it stands until there is another answer.
        if matches!(self.scenes.get(scene), None | Some(Opened::TookTooLong)) {
            self.scenes.insert(scene.clone(), Opened::Opens);
        }
        self.wanted = Some(scene.clone());
        match &self.held {
            Some(held) if held.project.is_some() => self.ask(cx),
            Some(_) => {}
            None => self.open(folder, cx),
        }
        cx.notify();
    }

    fn open(&mut self, folder: ProjectFolder, cx: &mut Context<Self>) {
        let recovery = tools::folders(cx).map(|folders| Recovery::folder(&folders));
        let desk = match Desk::open(recovery) {
            Ok(desk) => desk,
            Err(error) => {
                tracing::error!(%error, "the system gives no thread for the scenes");
                self.wanted_did_not_open(Opened::Refused(Refusal::NotAnswered), cx);
                return;
            }
        };
        self.held = Some(Held {
            folder: folder.clone(),
            desk: desk.clone(),
            project: None,
        });
        let writes = Closing::now(cx);
        self.opening = Some(cx.spawn(async move |this, cx| {
            let clock = cx.background_executor().clone();
            let opens = async move {
                until_written(writes, folder.path()).await;
                desk.open_project(folder, Unsaved::Keep).answer().await
            };
            let opened = opens.with_timeout(ANSWERS, &clock).await;
            // Fails when the window closed in the meantime.
            drop(this.update(cx, |this, cx| match opened {
                Ok(Ok((project, news))) => this.opened(project, news, cx),
                Ok(Err(error)) => {
                    let wanted = this.wanted.take();
                    this.let_go(cx);
                    if let Some(scene) = wanted {
                        this.refused(scene, error, cx);
                    }
                }
                Err(_timeout) => {
                    let wanted = this.wanted.take();
                    this.let_go(cx);
                    this.wanted = wanted;
                    this.wanted_did_not_open(Opened::TookTooLong, cx);
                }
            }));
        }));
    }

    fn opened(&mut self, project: Project, news: ProjectNews, cx: &mut Context<Self>) {
        let Some(held) = &mut self.held else {
            return;
        };
        held.project = Some(project);
        self.hears = Some(cx.spawn(async move |this, cx| {
            while let Some(news) = news.next().await {
                if this.update(cx, |this, cx| this.hear(news, cx)).is_err() {
                    return;
                }
            }
        }));
        self.ask(cx);
    }

    /// Asks for the scene that somebody wants.
    fn ask(&mut self, cx: &mut Context<Self>) {
        let project = self.held.as_ref().and_then(|held| held.project.clone());
        let (Some(project), Some(scene)) = (project, self.wanted.take()) else {
            return;
        };
        let question = LoadScene {
            scene: scene.clone(),
        };
        // One whose tab closed can still be open, and then the news says nothing about it.
        let look = LookAtScene {
            scene: scene.clone(),
        };
        let path = scene.clone();
        let task = cx.spawn(async move |this, cx| {
            let clock = cx.background_executor().clone();
            let answer = async move {
                project.ask(question).answer().await?;
                project.ask(look).answer().await
            };
            let answer = answer.with_timeout(ANSWERS, &clock).await;
            // Fails when the window closed in the meantime.
            drop(this.update(cx, |this, cx| {
                this.asking = None;
                match answer {
                    Ok(Ok(state)) => {
                        // From now on the desk says what is not saved.
                        this.kept.remove(&path);
                        this.scenes.insert(path.clone(), Opened::IsOpen(state));
                        this.front = Some(path.clone());
                        cx.emit(Heard::InFront(path));
                        cx.notify();
                    }
                    Ok(Err(error)) => this.refused(path, error, cx),
                    Err(_timeout) => this.did_not_open(path, Opened::TookTooLong, cx),
                }
            }));
        });
        self.asking = Some(Asking { scene, _task: task });
    }

    fn refused(&mut self, scene: PathInProject, error: DeskError, cx: &mut Context<Self>) {
        match error {
            DeskError::Refused(Refusal::FolderAway | Refusal::NotTheTrustedFolder) => {
                cx.emit(Heard::LacksTheFolder);
            }
            DeskError::Refused(why) => self.did_not_open(scene, Opened::Refused(why), cx),
            error => {
                tracing::error!(%error, "a scene did not open");
                self.did_not_open(scene, Opened::Refused(Refusal::NotAnswered), cx);
            }
        }
    }

    fn did_not_open(&mut self, scene: PathInProject, how: Opened, cx: &mut Context<Self>) {
        self.scenes.insert(scene, how);
        cx.notify();
    }

    fn wanted_did_not_open(&mut self, how: Opened, cx: &mut Context<Self>) {
        if let Some(scene) = self.wanted.take() {
            self.did_not_open(scene, how, cx);
        }
    }

    fn hear(&mut self, news: News, cx: &mut Context<Self>) {
        match news {
            News::Event(Event::SceneChanged { scene, state, .. }) => {
                // One that closed can still be told about.
                if let Some(opened) = self.scenes.get_mut(&scene) {
                    *opened = Opened::IsOpen(state);
                    cx.notify();
                    if !state.is_unsaved && self.left.contains(&scene) {
                        self.close(&scene, cx);
                    }
                }
            }
            News::Event(Event::FolderMissing { .. }) => cx.emit(Heard::LacksTheFolder),
            News::Event(event) => cx.emit(Heard::Problem(event)),
            // Whether something stands in it is in how it stands.
            News::InView { scene, .. } => cx.emit(Heard::InView(scene)),
            News::NotInView { scene, error } => cx.emit(Heard::NotInView { scene, error }),
            // No part of the app shows a drag yet.
            _ => {}
        }
    }

    /// Gives the scene in front to an engine, or to none.
    pub(crate) fn draw_with(&self, engine: Option<Arc<Link>>) {
        let project = self.held.as_ref().and_then(|held| held.project.as_ref());
        if let Some(project) = project {
            project.draw_with(engine);
        }
    }

    /// Forgets that a scene did not open, so that it can open now.
    pub(crate) fn forget_failure(&mut self, scene: &PathInProject) {
        if !matches!(self.scenes.get(scene), Some(Opened::IsOpen(_))) {
            self.scenes.remove(scene);
        }
    }

    /// Writes a scene to its file, also when that is gone. Without an answer of the disk it says so, and the save
    /// can still come.
    pub(crate) fn save(
        &self,
        scene: &PathInProject,
        cx: &App,
    ) -> Task<Result<SceneState, NotSaved>> {
        let project = self.held.as_ref().and_then(|held| held.project.as_ref());
        let Some(project) = project else {
            return Task::ready(Err(NotSaved::Said(DeskError::OtherProject)));
        };
        let saved = project.ask(SaveScene {
            scene: scene.clone(),
        });
        let clock = cx.background_executor().clone();
        cx.background_spawn(async move {
            let saved = saved.answer().with_timeout(ANSWERS, &clock).await;
            saved
                .map_err(|_timeout| NotSaved::TookTooLong)?
                .map_err(NotSaved::Said)
        })
    }

    /// Closes a scene whose tab is gone. One that is not on the disk as it is stays open, because nobody else has
    /// it, and opens with it the next time.
    pub(crate) fn close(&mut self, scene: &PathInProject, cx: &mut Context<Self>) {
        if self.asking.as_ref().is_some_and(|it| it.scene == *scene) {
            self.asking = None;
        }
        self.wanted.take_if(|wanted| wanted == scene);
        self.front.take_if(|front| front == scene);
        // The desk has the last word, and until then one with work stays in the list.
        if !matches!(self.scenes.get(scene), Some(Opened::IsOpen(state)) if state.is_unsaved) {
            self.scenes.remove(scene);
        }
        cx.notify();
        let project = self.held.as_ref().and_then(|held| held.project.as_ref());
        let Some(project) = project else {
            return;
        };
        self.left.insert(scene.clone());
        // The desk answers in the order of the questions, so the scene can open again right behind this.
        let closing = project.close_scene(scene.clone(), Unsaved::Keep);
        let state = project.ask(LookAtScene {
            scene: scene.clone(),
        });
        let scene = scene.clone();
        cx.spawn(async move |this, cx| {
            let closed = closing.answer().await;
            let state = state.answer().await.ok();
            // Fails when the window closed in the meantime.
            drop(this.update(cx, |this, cx| this.closed(scene, closed, state, cx)));
        })
        .detach();
    }

    /// Takes what the desk says about a scene whose tab is gone.
    fn closed(
        &mut self,
        scene: PathInProject,
        closed: Result<(), DeskError>,
        state: Option<SceneState>,
        cx: &mut Context<Self>,
    ) {
        // Somebody opened it again.
        if !self.left.contains(&scene) {
            return;
        }
        match (closed, state) {
            (Err(DeskError::UnsavedEdits(_)), Some(state)) => {
                self.scenes.insert(scene, Opened::IsOpen(state));
            }
            (closed, _) => {
                if let Err(error) = closed {
                    tracing::warn!(%error, "a scene did not close");
                }
                self.scenes.remove(&scene);
                self.left.remove(&scene);
            }
        }
        cx.notify();
    }

    /// Closes everything. What nobody saved is kept for the next time.
    pub(crate) fn let_go(&mut self, cx: &mut Context<Self>) {
        self.write_and_close(cx);
        self.scenes.clear();
        self.left.clear();
        cx.notify();
    }

    fn write_and_close(&mut self, cx: &mut App) {
        (self.wanted, self.front) = (None, None);
        (self.opening, self.asking, self.hears) = (None, None, None);
        let Some(held) = self.held.take() else {
            return;
        };
        let (until_then, ends) = async_channel::bounded::<()>(1);
        let folder = held.folder.path().to_owned();
        let Closing(all) = cx.default_global();
        all.push(Writes { folder, ends });
        let closing = held.desk.close();
        let work = cx.background_spawn(async move {
            match closing.written().await {
                Ok(missing) if missing.is_empty() => {}
                Ok(missing) => tracing::error!(count = missing.len(), "edits were not kept"),
                Err(error) => tracing::warn!(%error, "the scenes closed in another way"),
            }
            // The last one of the desk waits for its thread, so it never goes in the window.
            drop(held);
            drop(until_then);
        });
        tasks::keep(work, cx);
    }
}
