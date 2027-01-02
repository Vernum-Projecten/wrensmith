// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The scenes that are open in a window. They live in the app, so an engine that ends takes none of
//! them along (ADR 0048).
//!
//! The desk reads and watches the files on threads of its own, and nothing here waits for it.

mod left;
#[cfg(test)]
pub(crate) mod tests;
mod typed;
mod writes;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use async_channel::{Receiver, Sender};
use gpui_kit::{App, Context, EventEmitter, FutureExt as _, SharedString, Task};
use wrensmith_desk::{
    Ask, Desk, DeskError, DragView, Kept, News, Pending, PersonDecides, Project, ProjectNews,
    ReadsLists, SceneCopy, Unsaved, UnsavedScene, kept_scenes,
};
use wrensmith_desktop::run::LostWork;
use wrensmith_link::app::{AskError, Engine as Link};
use wrensmith_link::message::{
    AnswerFileChange, Event, FileAnswer, InputNumber, LoadScene, LookAtScene, PathInProject,
    ProjectFolder, Refusal, SaveScene, SceneFile, SceneState,
};
use wrensmith_project::ProjectRoot;
use wrensmith_project::trust::identity;
use wrensmith_scene::file::Recovery;

pub(crate) use self::left::LeftWork;
pub(crate) use self::typed::{Sent, send_typed, until_done};
pub(crate) use self::writes::write_the_rest;
use self::writes::{Desks, Writes, until_written};
use super::reasons;
use crate::messages::{self, Topic};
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

/// A save that a person asked for.
pub(crate) enum Saving {
    /// The number of the gesture tells it apart from a later save of the same scene.
    IsOnItsWay {
        number: u64,
    },
    Failed(Rc<NotSaved>),
    Worked {
        /// The state that the file has.
        revision: u64,
    },
}

/// A save begins. Its answer comes also when the tab, the project or the window is gone by then.
pub(crate) struct Saves {
    pub(crate) scene: PathInProject,
    pub(crate) answer: Receiver<Result<(), Rc<NotSaved>>>,
}

impl EventEmitter<Saves> for OpenScenes {}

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

/// The app made, renamed or removed the file of a scene.
pub(crate) struct FilesChanged;

impl EventEmitter<FilesChanged> for OpenScenes {}

/// The open scenes of one project.
#[derive(Default)]
pub(crate) struct OpenScenes {
    // The tasks hold the desk too. They go first, so that the last one of it goes in `let_go`.
    opening: Option<Task<()>>,
    asking: Option<Asking>,
    hears: Option<Task<()>>,
    held: Option<Held>,
    scenes: BTreeMap<PathInProject, Opened>,
    /// How the last save of each scene goes, for its tab.
    saving: BTreeMap<PathInProject, Saving>,
    /// Where things are while a person drags them. No scene has that yet.
    dragged: Option<DragView>,
    /// How many gestures of a person the app counted.
    gestures: u64,
    /// The scenes whose tab is gone. Such a one closes as soon as the disk has it.
    left: BTreeSet<PathInProject>,
    /// The scenes with unsaved edits that an earlier desk left.
    kept: Vec<Kept>,
    /// The scenes that were open since the last look began. The desk says how those stand.
    told: BTreeSet<PathInProject>,
    looks: Option<Task<()>>,
    typed: typed::Typed,
    /// The changes that a scene did not take, with a sentence for each.
    not_taken: Vec<(PathInProject, SharedString)>,
    /// The changes that wait for a file, which the desk knows nothing of.
    coming: Vec<Coming>,
    /// The scene that the desk has in front.
    front: Option<PathInProject>,
    /// The scene that is asked for as soon as the project is open.
    wanted: Option<PathInProject>,
    /// Those who want the project itself as soon as it is open.
    waits: Vec<Sender<Project>>,
    reads_lists: ReadsLists,
}

/// A change that waits for its file.
pub(crate) struct Coming {
    pub(crate) scene: PathInProject,
    pub(crate) sentence: SharedString,
    /// Closes when the desk has it, or when it did not work.
    pub(crate) ends: Receiver<()>,
}

/// The project while a person decides about unsaved work. No agent changes a scene or saves one until this is gone.
///
/// Drop it in the background, because the last one of a desk waits for the disk.
pub(crate) struct Deciding {
    project: Project,
    _decides: PersonDecides,
}

impl Deciding {
    /// Is answered when every edit that the person made before is in its scene, also what they still drag.
    pub(crate) fn finish_edits(&self) -> Pending<()> {
        self.project.finish_edits()
    }

    /// Returns how many edits of the person no scene took so far.
    pub(crate) fn refused_edits(&self) -> usize {
        self.project.refused_edits()
    }

    pub(crate) fn unsaved(&self) -> Pending<Vec<UnsavedScene>> {
        self.project.unsaved()
    }

    /// Takes the work of a scene as it is now. Nothing comes when there is none any more.
    pub(crate) fn copy(&self, scene: PathInProject) -> Pending<Option<SceneCopy>> {
        self.project.copy(scene)
    }

    /// Closes a scene without its work, unless it has other work by now.
    pub(crate) fn throw_away(&self, seen: UnsavedScene) -> Pending<()> {
        let scene = seen.scene().clone();
        self.project
            .close_scene(scene, Unsaved::ThrowAway(vec![seen]))
    }
}

/// Whether the app has something of a scene that its file does not have.
pub(crate) fn has_work(state: &SceneState) -> bool {
    state.is_unsaved || state.file == SceneFile::Gone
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
        let own = cx.weak_entity();
        let windows = &mut cx.default_global::<Desks>().scenes;
        windows.retain(|scenes| scenes.upgrade().is_some());
        windows.push(own);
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

    /// Returns the scene that somebody asked for and that has no answer yet.
    pub(crate) fn asked_for(&self) -> Option<&PathInProject> {
        let asking = self.asking.as_ref().map(|asking| &asking.scene);
        asking.or(self.wanted.as_ref())
    }

    pub(crate) fn saving(&self, scene: &PathInProject) -> Option<&Saving> {
        self.saving.get(scene)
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

    /// Returns the scenes that did not open yet and have unsaved edits from an earlier time.
    pub(crate) fn kept(&self) -> impl Iterator<Item = &Kept> {
        self.kept.iter()
    }

    /// Looks for the unsaved edits that an earlier desk left for this folder.
    pub(crate) fn look_for_kept(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        self.kept.clear();
        self.told = self.all_open().map(|(scene, _)| scene.clone()).collect();
        let Some(recovery) = tools::folders(cx).map(|folders| Recovery::folder(&folders)) else {
            return;
        };
        let writes = Desks::writes(cx);
        let look = move || {
            let game = ProjectRoot::open(&folder).ok()?;
            let identity = identity(&game);
            let is_it = |writes: &&Writes| writes.is_for(game.folder(), identity.as_deref());
            for writes in writes.iter().filter(is_it) {
                while writes.ends.recv_blocking().is_ok() {}
            }
            kept_scenes(&recovery, &game)
                .inspect_err(|error| tracing::warn!(%error, "nobody knows which edits were kept"))
                .ok()
        };
        let look = tasks::on_own_thread("the kept scenes", look, cx);
        self.looks = Some(cx.spawn(async move |this, cx| {
            let Some(kept) = look.await else { return };
            // Fails when the window closed in the meantime.
            drop(this.update(cx, |this, cx| {
                this.kept = kept;
                this.kept.retain(|kept| !this.told.contains(&kept.scene));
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
        self.leave_another_folder(&folder, cx);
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
            Some(held) if held.project.is_some() => self.ask_for_the_wanted(cx),
            Some(_) => {}
            None => self.open(folder, cx),
        }
        cx.notify();
    }

    /// Lets the next [`Self::load`] ask again, also when the last question has no answer yet.
    ///
    /// The engine can say that it misses the folder before that answer comes. Then nobody would show it the scene again.
    pub(crate) fn ask_anew(&mut self) {
        self.asking = None;
    }

    fn leave_another_folder(&mut self, folder: &ProjectFolder, cx: &mut Context<Self>) {
        if self
            .held
            .as_ref()
            .is_some_and(|held| held.folder != *folder)
        {
            self.let_go(cx);
            self.look_for_kept(folder.path().to_owned(), cx);
        }
    }

    /// Gives the scenes of this folder as soon as they are there, also when none is open. The channel closes without
    /// them when they do not open.
    ///
    /// Look at the folder right before, as for [`Self::load`].
    pub(crate) fn desk(
        &mut self,
        folder: ProjectFolder,
        cx: &mut Context<Self>,
    ) -> Receiver<Project> {
        self.leave_another_folder(&folder, cx);
        let (give, take) = async_channel::bounded(1);
        match self.held.as_ref().map(|held| held.project.clone()) {
            Some(Some(project)) => drop(give.try_send(project)),
            Some(None) => self.waits.push(give),
            None => {
                self.waits.push(give);
                self.open(folder, cx);
            }
        }
        take
    }

    /// Returns the folder that the scenes are from, as the person trusted it.
    pub(crate) fn folder(&self) -> Option<ProjectFolder> {
        self.held.as_ref().map(|held| held.folder.clone())
    }

    /// Lets an open scene go on under another name, as the desk does.
    pub(crate) fn is_renamed(
        &mut self,
        from: &PathInProject,
        to: &PathInProject,
        cx: &mut Context<Self>,
    ) {
        if let Some(opened) = self.scenes.remove(from) {
            self.scenes.insert(to.clone(), opened);
        }
        if let Some(saving) = self.saving.remove(from) {
            self.saving.insert(to.clone(), saving);
        }
        if self.left.remove(from) {
            self.left.insert(to.clone());
        }
        for (scene, _) in &mut self.not_taken {
            if scene == from {
                scene.clone_from(to);
            }
        }
        if self.front.as_ref() == Some(from) {
            self.front = Some(to.clone());
        }
        cx.emit(FilesChanged);
        cx.notify();
    }

    fn open(&mut self, folder: ProjectFolder, cx: &mut Context<Self>) {
        let recovery = tools::folders(cx).map(|folders| Recovery::folder(&folders));
        let desk = match Desk::open(recovery) {
            Ok(desk) => desk,
            Err(error) => {
                tracing::error!(%error, "the system gives no thread for the scenes");
                self.waits.clear();
                self.wanted_did_not_open(Opened::Refused(Refusal::NotAnswered), cx);
                return;
            }
        };
        self.held = Some(Held {
            folder: folder.clone(),
            desk: desk.clone(),
            project: None,
        });
        let writes = Desks::writes(cx);
        self.opening = Some(cx.spawn(async move |this, cx| {
            let clock = cx.background_executor().clone();
            let opens = async move {
                until_written(writes, &folder).await;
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
        project.game_reads_lists(self.reads_lists);
        for waits in self.waits.drain(..) {
            drop(waits.try_send(project.clone()));
        }
        held.project = Some(project);
        self.hears = Some(cx.spawn(async move |this, cx| {
            while let Some(new) = news.next().await {
                let goes_on = this.update(cx, |this, cx| {
                    if matches!(new, News::Dragged | News::DragOver) {
                        // Only after a look the desk says that there is more.
                        let now = news.dragged();
                        // Every click is a drag for the desk, and mostly one that moved nothing.
                        if this.dragged != now {
                            this.dragged = now;
                            if this.dragged.is_some() {
                                // The next try goes on, and it says again what does not work.
                                messages::withdraw(Topic::NotChanged, cx);
                            }
                            cx.notify();
                        }
                    } else {
                        this.hear(new, cx);
                    }
                });
                if goes_on.is_err() {
                    return;
                }
            }
        }));
        self.ask_for_the_wanted(cx);
    }

    /// Asks for the scene that somebody wants.
    fn ask_for_the_wanted(&mut self, cx: &mut Context<Self>) {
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
                        this.kept.retain(|kept| kept.scene != path);
                        this.told.insert(path.clone());
                        this.stands(&path, state);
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
                    self.forget_the_save(&scene, &state);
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
            News::DragRefused(error) => reasons::tell_not_changed(&error, cx),
            News::NotInView { scene, error } => cx.emit(Heard::NotInView { scene, error }),
            _ => {}
        }
    }

    /// Takes from an answer how a scene stands. The news of a later edit can be here already, and then that counts.
    fn stands(&mut self, scene: &PathInProject, state: SceneState) {
        let now = self.scenes.get(scene);
        let is_old = matches!(now, Some(Opened::IsOpen(now)) if now.revision > state.revision);
        if !is_old {
            self.scenes.insert(scene.clone(), Opened::IsOpen(state));
        }
    }

    /// Keeps whether the game reads the lists of values in a scene.
    pub(crate) fn game_reads_lists(&mut self, now: ReadsLists) {
        self.reads_lists = now;
        if let Some(project) = self.held.as_ref().and_then(|held| held.project.as_ref()) {
            project.game_reads_lists(now);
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
    /// can still come. Dropping the task changes nothing about the save.
    pub(crate) fn save(
        &self,
        scene: &PathInProject,
        cx: &Context<Self>,
    ) -> Task<Result<SceneState, NotSaved>> {
        let project = self.held.as_ref().and_then(|held| held.project.as_ref());
        let Some(project) = project else {
            return Task::ready(Err(NotSaved::Said(DeskError::OtherProject)));
        };
        let saved = project.ask(SaveScene {
            scene: scene.clone(),
        });
        let clock = cx.background_executor().clone();
        let scene = scene.clone();
        cx.spawn(async move |this, cx| {
            let saved = saved.answer().with_timeout(ANSWERS, &clock).await;
            let state = saved
                .map_err(|_timeout| NotSaved::TookTooLong)?
                .map_err(NotSaved::Said)?;
            // The news can come later than this answer. It fails when the window closed in the meantime.
            drop(this.update(cx, |this, cx| {
                if this.scenes.contains_key(&scene) {
                    this.stands(&scene, state);
                    cx.notify();
                }
            }));
            Ok(state)
        })
    }

    /// Returns the number of a new gesture. All edits with one number are one step of undo.
    pub(crate) const fn new_gesture(&mut self) -> u64 {
        self.gestures = self.gestures.wrapping_add(1);
        self.gestures
    }

    /// Takes all edits with this gesture back. The answer is false when it is over already, such as after a save.
    pub(crate) fn call_off(&self, scene: PathInProject, gesture: u64) -> Option<Pending<bool>> {
        let project = self.held.as_ref().and_then(|held| held.project.as_ref());
        project.map(|project| project.call_off(scene, gesture))
    }

    /// Returns where things are while a person drags them in this scene.
    pub(crate) fn dragged(&self, scene: &PathInProject) -> Option<&DragView> {
        self.dragged.as_ref().filter(|drag| drag.scene == *scene)
    }

    /// Lets the desk follow a press in the view, which can be a drag. The engine has to have the press already. With
    /// copies, the things stay where they are and copies of them move.
    pub(crate) fn drag_begins(&self, press: InputNumber, with_copies: bool) {
        if let Some(project) = self.held.as_ref().and_then(|held| held.project.as_ref()) {
            project.drag_begins(press, with_copies);
        }
    }

    /// Says that the person let go, after the engine heard it.
    pub(crate) fn drag_ends(&self, press: InputNumber) {
        if let Some(project) = self.held.as_ref().and_then(|held| held.project.as_ref()) {
            project.let_go(press);
        }
    }

    /// Saves a scene as [`Self::save`] does, and keeps how that goes for its tab.
    pub(crate) fn save_shown(&mut self, scene: &PathInProject, cx: &mut Context<Self>) {
        if matches!(self.saving.get(scene), Some(Saving::IsOnItsWay { .. })) {
            return;
        }
        drop(self.save_newest(scene, cx));
    }

    /// Does the same also while an older save is on its way, which can have been too early for the last edit.
    pub(crate) fn save_newest(
        &mut self,
        scene: &PathInProject,
        cx: &mut Context<Self>,
    ) -> Receiver<Result<(), Rc<NotSaved>>> {
        let saved = self.save(scene, cx);
        self.follow_the_save(scene, saved, cx)
    }

    fn follow_the_save(
        &mut self,
        scene: &PathInProject,
        saved: Task<Result<SceneState, NotSaved>>,
        cx: &mut Context<Self>,
    ) -> Receiver<Result<(), Rc<NotSaved>>> {
        let number = self.new_gesture();
        let (tells, answer) = async_channel::bounded(1);
        let (tells_too, for_the_caller) = async_channel::bounded(1);
        let path = scene.clone();
        cx.spawn(async move |this, cx| {
            let saved = saved.await.map(|state| state.revision).map_err(Rc::new);
            // Fails when nobody wants to know it.
            drop(tells.try_send(saved.clone().map(|_revision| ())));
            drop(tells_too.try_send(saved.clone().map(|_revision| ())));
            // Fails when the window closed in the meantime.
            drop(this.update(cx, |this, cx| {
                let now = this.saving.get(&path);
                // The tab can be gone, or the scene is another one of the same name.
                if matches!(now, Some(Saving::IsOnItsWay { number: it }) if *it == number) {
                    let worked = |revision| Saving::Worked { revision };
                    let how = saved.map_or_else(Saving::Failed, worked);
                    this.saving.insert(path, how);
                    cx.notify();
                }
            }));
        })
        .detach();
        self.saving
            .insert(scene.clone(), Saving::IsOnItsWay { number });
        let scene = scene.clone();
        cx.emit(Saves { scene, answer });
        cx.notify();
        for_the_caller
    }

    /// Writes a scene over what another program made of its file.
    pub(crate) fn save_over(&mut self, scene: &PathInProject, cx: &mut Context<Self>) {
        // The desk answers in the order of the questions.
        self.answer(scene, FileAnswer::KeepScene, cx);
        self.save_shown(scene, cx);
    }

    /// Takes what another program made of the file. That is a step, so undo brings the scene back.
    pub(crate) fn take_file(&mut self, scene: &PathInProject, cx: &mut Context<Self>) {
        self.answer(scene, FileAnswer::TakeFile, cx);
    }

    fn answer(&self, scene: &PathInProject, answer: FileAnswer, cx: &Context<Self>) {
        let scene = scene.clone();
        let question = AnswerFileChange {
            scene,
            answer,
            seen: None,
        };
        self.change(question, cx);
    }

    /// Asks the desk something, or nothing while no project is open. Hold the answer until it is there, because
    /// dropping it can take the question back.
    pub(crate) fn ask<Q: Ask>(&self, question: Q) -> Option<Pending<Q::Answer>> {
        let project = self.held.as_ref().and_then(|held| held.project.as_ref());
        project.map(|project| project.ask(question))
    }

    /// Asks the desk for a change. Its news says how the scene stands then, and a message says why it did not work.
    pub(crate) fn change<Q: Ask>(&self, question: Q, cx: &Context<Self>)
    where
        Q::Answer: Send + 'static,
    {
        let Some(changed) = self.ask(question) else {
            return;
        };
        cx.spawn(async move |_, cx| {
            let changed = changed.answer().await;
            cx.update(|cx| match changed {
                Ok(_) => messages::withdraw(Topic::NotChanged, cx),
                Err(error) => reasons::tell_not_changed(&error, cx),
            });
        })
        .detach();
    }

    /// Says that another program can have changed scenes that are not open.
    pub(crate) fn other_scenes_changed(&self) {
        if let Some(project) = self.held.as_ref().and_then(|held| held.project.as_ref()) {
            project.other_scenes_changed();
        }
    }

    /// Returns the scenes whose unsaved edits the app knows of, and the one that a text in a field is for.
    pub(crate) fn unsaved_now(&self) -> impl Iterator<Item = &PathInProject> {
        let is_unsaved = |scene, state| has_work(state) || self.has_typed(scene);
        let unsaved = self.all_open();
        unsaved.filter_map(move |(scene, state)| is_unsaved(scene, state).then_some(scene))
    }

    pub(crate) const fn has_desk(&self) -> bool {
        self.held.is_some()
    }

    /// Returns what a question about unsaved work needs, or nothing while no project is open.
    pub(crate) fn deciding(&self) -> Option<Deciding> {
        let project = self.held.as_ref()?.project.clone()?;
        Some(Deciding {
            _decides: project.person_decides(),
            project,
        })
    }

    pub(crate) fn refused_edits(&self) -> usize {
        let project = self.held.as_ref().and_then(|held| held.project.as_ref());
        project.map_or(0, Project::refused_edits)
    }

    /// Notes a change that comes to the desk only after its file. It is there or refused when the sender is dropped. The
    /// sentence names it in the question before something closes.
    pub(crate) fn comes_later(
        &mut self,
        scene: PathInProject,
        sentence: SharedString,
    ) -> Sender<()> {
        let (until, ends) = async_channel::bounded(1);
        self.coming.retain(|it| !it.ends.is_closed());
        self.coming.push(Coming {
            scene,
            sentence,
            ends,
        });
        until
    }

    /// Returns what waits for its file now.
    pub(crate) fn coming(&self) -> impl Iterator<Item = &Coming> {
        self.coming.iter().filter(|it| !it.ends.is_closed())
    }

    /// Forgets what waits for its file in these scenes, because the person gave it up.
    pub(crate) fn give_up_what_comes(&mut self, is_given_up: impl Fn(&PathInProject) -> bool) {
        self.coming.retain(|it| !is_given_up(&it.scene));
    }

    /// Notes which change the scene did not take, for the question before something closes.
    pub(crate) fn did_not_take(&mut self, scene: PathInProject, sentence: SharedString) {
        let lost = (scene, sentence);
        // What stands behind one in the row has the same reason.
        if !self.not_taken.contains(&lost) {
            self.not_taken.push(lost);
        }
    }

    /// Returns the scenes of these changes.
    pub(crate) fn not_taken_in(&self) -> impl Iterator<Item = &PathInProject> {
        self.not_taken.iter().map(|(scene, _)| scene)
    }

    /// Takes the sentences about these scenes.
    pub(crate) fn take_not_taken(
        &mut self,
        is_asked: impl Fn(&PathInProject) -> bool,
    ) -> Vec<SharedString> {
        let taken = self.not_taken.extract_if(.., |(scene, _)| is_asked(scene));
        taken.map(|(_, sentence)| sentence).collect()
    }

    /// Forgets how the last save went when that does not count any more.
    fn forget_the_save(&mut self, scene: &PathInProject, state: &SceneState) {
        let has_work = has_work(state);
        let is_over = match self.saving.get(scene) {
            Some(Saving::Failed(_)) => !has_work,
            // The news of an edit can come after the answer of the save that has it.
            Some(Saving::Worked { revision }) => {
                state.file == SceneFile::Gone || (has_work && state.revision > *revision)
            }
            Some(Saving::IsOnItsWay { .. }) | None => false,
        };
        if is_over {
            self.saving.remove(scene);
        }
    }

    /// Closes a scene whose tab is gone. One that is not on the disk as it is stays open, because nobody else has
    /// it, and opens with it the next time.
    pub(crate) fn close(&mut self, scene: &PathInProject, cx: &mut Context<Self>) {
        if self.asking.as_ref().is_some_and(|it| it.scene == *scene) {
            self.asking = None;
        }
        self.wanted.take_if(|wanted| wanted == scene);
        self.front.take_if(|front| front == scene);
        self.saving.remove(scene);
        // It can have another name since, or be in the trash.
        if !self.scenes.contains_key(scene) {
            return;
        }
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

    /// Closes everything. What nobody saved is kept for the next time, and the list goes on to name it. Returns the
    /// way to that work, when a scene can have some.
    pub(crate) fn let_go(&mut self, cx: &mut Context<Self>) -> Option<LeftWork> {
        let folder = self.held.as_ref().map(|held| held.folder.path().to_owned());
        let left = self.close_the_desk(cx).map(LeftWork::new);
        self.scenes.clear();
        self.saving.clear();
        self.left.clear();
        if let Some(folder) = folder {
            self.look_for_kept(folder, cx);
        }
        cx.notify();
        left
    }

    /// Returns the files of the scenes with a change that waits for a file, for the next start.
    fn lost_on_the_way(&self) -> Vec<LostWork> {
        let folder = self.held.as_ref().map(|held| held.folder.path());
        let lost = self.coming().filter_map(|it| {
            Some(LostWork {
                file: folder?.join(it.scene.as_str()).display().to_string(),
                is_sure: true,
            })
        });
        lost.collect()
    }

    fn write_and_close(&mut self, cx: &mut App) {
        self.close_the_desk(cx);
    }

    fn close_the_desk(&mut self, cx: &mut App) -> Option<Writes> {
        (self.wanted, self.front) = (None, None);
        self.waits.clear();
        (self.opening, self.asking, self.hears) = (None, None, None);
        self.dragged = None;
        let held = self.held.take()?;
        let (until_then, ends) = async_channel::bounded::<()>(1);
        let writes = Writes {
            folder: held.folder.clone(),
            closing: Arc::new(held.desk.close()),
            missing: Arc::default(),
            settled: Arc::default(),
            ends,
        };
        cx.default_global::<Desks>().writes.push(writes.clone());
        let left = writes.clone();
        // The background threads of GPUI can all be busy when the app ends.
        let work = move || {
            match writes.closing.wait() {
                Ok(missing) => {
                    if !missing.is_empty() {
                        tracing::error!(count = missing.len(), "edits were not kept");
                    }
                    let missing = missing.into_iter().map(|one| one.scene).collect();
                    // Nobody else says it.
                    drop(writes.missing.set(missing));
                }
                Err(error) => tracing::warn!(%error, "the scenes closed in another way"),
            }
            // The last one of the desk waits for its thread, so it never goes in the window.
            drop(held);
            drop(until_then);
        };
        let work = tasks::on_own_thread("the last edits", work, cx);
        tasks::keep(work, cx);
        Some(left)
    }
}
