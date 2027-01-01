// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The engine of one project: the program beside the app that draws its scenes (ADR 0010).
//!
//! It starts with the first scene that somebody looks at, and ends with the window of the
//! project. When it crashes, it starts again with the same scene, unless that scene was the
//! reason (Q-12, Q-19). Nothing here waits for it on the interface thread.
//!
//! - `blame`: which scene ends it
//! - `ended`: what happens then
//! - `folder`: the folder that it gets, and what happens when that is not there
//! - `problems`: what it says about the scenes
//! - `process`: the program, from its start to its end
//! - `running`: how the app joins it, listens to it and lets it go
//! - `tries`: how often it starts again
//! - `screen`: its pictures
//! - `trusted`: the folder that it may open

mod blame;
mod closed;
mod ended;
mod folder;
mod problems;
mod process;
mod running;
mod screen;
mod tries;
mod trusted;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{AppContext, Context, Entity, Task};
use wrensmith_link::app::{AskError, Engine as Link};
use wrensmith_link::message::{
    CloseScene, Input, Loaded, PathInProject, Refusal, UnsavedEdits, ViewSize,
};
use wrensmith_project::look::Game;
use wrensmith_project::trust::TrustedProject;

use blame::{Ends, Refusals};
use closed::Closed;
use folder::{Misses, is_about_the_folder};
use problems::Problems;
use running::{ANSWERS, Stage};
use tries::Tries;
use trusted::Trusted;

pub(crate) use folder::LacksTheFolder;
pub(crate) use problems::Problem;
pub(crate) use process::Why;
pub(crate) use screen::Screen;

/// The engine of one project, as its window sees it.
pub(crate) struct Engine {
    /// The game, as long as the person trusts it. The engine runs for no other one.
    game: Option<Trusted>,
    stage: Stage,
    misses: Misses,
    /// The scene of the tab in front, which is the only one that the engine draws.
    front: Option<PathInProject>,
    /// Whether anybody sees that tab. Without it, the app takes no pictures.
    is_seen: bool,
    /// Whether the keyboard belongs to that tab.
    has_focus: bool,
    view: Option<ViewSize>,
    scenes: BTreeMap<PathInProject, Scene>,
    /// The scenes that have a tab and were in front once.
    tabs: BTreeSet<PathInProject>,
    closed: Closed,
    /// Whether the scenes are known that ended an engine before the project was opened.
    knows_left_closed: bool,
    /// The scenes that ended an engine and that a person opened again. No picture showed them yet.
    on_trial: BTreeSet<PathInProject>,
    ends: Ends,
    refusals: Refusals,
    problems: Problems,
    tries: Tries,
    screen: Entity<Screen>,
    /// Starts the engine and listens to it. Another one takes its place.
    work: Option<Task<()>>,
    /// Waits for the scene of the tab in front.
    loading: Option<Loading>,
    pictures: Option<Task<()>>,
}

/// A scene on its way into the view.
struct Loading {
    task: Task<()>,
    /// Whether the engine has the question. Before that the app looks at the folder, and a disk can take
    /// very long for that.
    is_asked: bool,
}

/// What became of a scene.
enum Scene {
    Opens,
    IsOpen {
        is_empty: bool,
    },
    Refused(Refusal),
    TookTooLong,
    /// The engine ends because of it, see [`blame`]. It could sometimes say why.
    LeftClosed(Option<Problem>),
}

/// What a tab can say about its scene now.
#[derive(Clone, Copy)]
pub(crate) enum Status<'a> {
    /// Nothing of the project may run.
    NotTrusted,
    /// It stays closed until the person wants it, because the engine crashed with it. The engine
    /// could sometimes say why.
    LeftClosed(Option<&'a Problem>),
    Refused(&'a Refusal),
    /// It did not open, and by now the engine gave up too. Starting that one opens the scene anew.
    RefusedAndGaveUp(&'a Refusal, Option<&'a Why>),
    TookTooLong,
    /// The engine does not start by itself any more. There is a reason, or it ended too often.
    GaveUp(Option<&'a Why>),
    /// Another tab beside this one has the engine.
    NotInFront,
    Starts {
        is_again: bool,
    },
    Opens,
    IsOpen {
        is_preparing: bool,
        /// Nothing stands in it.
        is_empty: bool,
    },
    /// The engine does not get to its messages.
    Silent,
}

impl Engine {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        Self {
            game: None,
            stage: Stage::Rests,
            misses: Misses::default(),
            front: None,
            is_seen: false,
            has_focus: false,
            view: None,
            scenes: BTreeMap::new(),
            tabs: BTreeSet::new(),
            closed: Closed::new(),
            knows_left_closed: false,
            on_trial: BTreeSet::new(),
            ends: Ends::default(),
            refusals: Refusals::default(),
            problems: Problems::default(),
            tries: Tries::default(),
            screen: cx.new(|_| Screen::default()),
            work: None,
            loading: None,
            pictures: None,
        }
    }

    /// Returns where the pictures arrive.
    pub(crate) const fn screen(&self) -> &Entity<Screen> {
        &self.screen
    }

    /// Lets the engine run for a game that the person trusts.
    pub(crate) fn allow(&mut self, project: &TrustedProject, game: &Game, cx: &mut Context<Self>) {
        let game = Trusted::new(project, game);
        if self.game != game {
            self.forbid(cx);
            self.game = game;
        }
        self.go_on(cx);
        cx.notify();
    }

    /// Ends the engine, because the person does not trust the project any more.
    pub(crate) fn forbid(&mut self, cx: &mut Context<Self>) {
        self.game = None;
        self.misses = Misses::default();
        self.stop(cx);
        self.scenes.clear();
        self.knows_left_closed = false;
        self.on_trial.clear();
        self.ends = Ends::default();
        self.refusals = Refusals::default();
        self.problems = Problems::default();
        cx.notify();
    }

    /// Draws this scene from now on, and starts the engine when it does not run.
    pub(crate) fn show(&mut self, scene: &PathInProject, cx: &mut Context<Self>) {
        let was_seen = std::mem::replace(&mut self.is_seen, true);
        self.tabs.insert(scene.clone());
        if self.front.as_ref() != Some(scene) {
            self.front = Some(scene.clone());
            self.screen.update(cx, |screen, _| screen.clear());
            self.load(cx);
        } else if !was_seen && let (Stage::Runs(running), Some(size)) = (&self.stage, self.view) {
            // A scene in which nothing moves gets a new picture only when somebody asks.
            running.link.input(Input::View { size });
        }
        self.go_on(cx);
        self.look(cx);
        cx.notify();
    }

    /// Whether a view can have the engine without taking it from another one that is seen.
    pub(crate) const fn is_free(&self) -> bool {
        !self.is_seen
    }

    /// Notes that nobody sees a scene any more, because another tab or window is over it.
    pub(crate) fn hide(&mut self, scene: &PathInProject, cx: &mut Context<Self>) {
        if self.is_seen && self.front.as_ref() == Some(scene) {
            // Nobody hears any more when something goes up.
            self.input(scene, Input::AllReleased {});
            self.set_focus(scene, false);
            self.is_seen = false;
            self.pictures = None;
            cx.notify();
        }
    }

    /// Forgets a scene whose tab closed.
    pub(crate) fn close(&mut self, scene: &PathInProject, cx: &mut Context<Self>) {
        self.ends.forget(scene);
        self.refusals.forget(scene);
        self.tabs.remove(scene);
        self.let_go(scene, cx);
    }

    fn let_go(&mut self, scene: &PathInProject, cx: &mut Context<Self>) {
        self.hide(scene, cx);
        // Only a person can open one that ended the engine, also in a new tab.
        if !matches!(self.scenes.get(scene), Some(Scene::LeftClosed(_))) {
            self.scenes.remove(scene);
            self.problems.forget(scene);
        }
        if self.front.as_ref() == Some(scene) {
            self.front = None;
            self.loading = None;
            self.screen.update(cx, |screen, _| screen.clear());
        }
        if let Stage::Runs(running) = &self.stage {
            let scene = scene.clone();
            running
                .link
                .ask(
                    CloseScene {
                        scene,
                        unsaved: UnsavedEdits::Keep,
                    },
                    ANSWERS,
                )
                .let_go();
        }
        cx.notify();
    }

    /// Whether the engine has to know that the view of this scene has this size. Another view beside
    /// it can have another one, and only the one in use counts.
    pub(crate) fn needs_size(&self, scene: &PathInProject, view: ViewSize) -> bool {
        self.front.as_ref() == Some(scene) && self.view != Some(view)
    }

    /// Tells the engine how large the view in use is.
    pub(crate) fn resize(&mut self, view: ViewSize, cx: &mut Context<Self>) {
        self.view = Some(view);
        if let Stage::Runs(running) = &self.stage {
            let input = running.link.input(Input::View { size: view });
            self.screen.update(cx, |screen, _| screen.begin_with(input));
        }
    }

    /// Hands over what a person does in the view of a scene, when it is the one in use.
    pub(crate) fn input(&self, scene: &PathInProject, input: Input) {
        if let Stage::Runs(running) = &self.stage
            && self.front.as_ref() == Some(scene)
        {
            let number = running.link.input(input);
            tracing::trace!(number = number.get(), "an input goes to the engine");
        }
    }

    /// Notes whether the keyboard belongs to the view of a scene.
    ///
    /// Returns whether that is new.
    pub(crate) fn set_focus(&mut self, scene: &PathInProject, has: bool) -> bool {
        let is_new = self.front.as_ref() == Some(scene) && self.has_focus != has;
        if is_new {
            self.has_focus = has;
            self.input(scene, Input::Focus { has });
        }
        is_new
    }

    /// Opens the file of a scene once more. The person can have changed it, or wants another try.
    pub(crate) fn open_again(&mut self, scene: &PathInProject, cx: &mut Context<Self>) {
        if matches!(self.scenes.remove(scene), Some(Scene::LeftClosed(_))) {
            self.on_trial.insert(scene.clone());
        }
        // The engine shows a scene that is open as it was.
        self.let_go(scene, cx);
        self.show(scene, cx);
    }

    /// Ends the engine when it still runs, and starts it anew.
    pub(crate) fn start_again(&mut self, cx: &mut Context<Self>) {
        self.stop(cx);
        // The new engine gets this one again.
        if let Some(scene) = &self.front
            && matches!(self.scenes.get(scene), Some(Scene::Refused(_)))
        {
            self.scenes.remove(scene);
        }
        self.tries = Tries::default();
        self.ends = Ends::default();
        self.refusals = Refusals::default();
        self.go_on(cx);
        cx.notify();
    }

    /// Returns what the tab of a scene has to say.
    pub(crate) fn status(&self, scene: &PathInProject) -> Status<'_> {
        if self.game.is_none() {
            return Status::NotTrusted;
        }
        let state = self.scenes.get(scene);
        match (state, &self.stage) {
            (Some(Scene::LeftClosed(why)), _) => Status::LeftClosed(why.as_ref()),
            (Some(Scene::Refused(why)), Stage::GaveUp(stopped)) => {
                Status::RefusedAndGaveUp(why, stopped.as_ref())
            }
            (Some(Scene::Refused(why)), _) => Status::Refused(why),
            (Some(Scene::TookTooLong), _) => Status::TookTooLong,
            (_, Stage::GaveUp(why)) => Status::GaveUp(why.as_ref()),
            _ if self.front.as_ref() != Some(scene) => Status::NotInFront,
            (_, Stage::Rests) => Status::Starts { is_again: false },
            (_, Stage::Starts { is_again, .. }) => Status::Starts {
                is_again: *is_again,
            },
            (_, Stage::Runs(running)) if running.is_silent => Status::Silent,
            (Some(Scene::IsOpen { is_empty }), Stage::Runs(running)) => Status::IsOpen {
                is_empty: *is_empty,
                is_preparing: running.is_preparing,
            },
            (_, Stage::Runs(_)) => Status::Opens,
        }
    }

    /// Returns everything that the engine said about the open scenes and about itself.
    pub(crate) fn problems(&self) -> impl Iterator<Item = &Problem> {
        self.problems.of_all(&self.tabs)
    }

    /// Whether the tab in front waits for its scene. One that crashed the engine stays closed.
    fn is_wanted(&self) -> bool {
        self.front
            .as_ref()
            .is_some_and(|scene| !matches!(self.scenes.get(scene), Some(Scene::LeftClosed(_))))
    }

    /// Starts the engine when a scene waits for it.
    fn go_on(&mut self, cx: &mut Context<Self>) {
        if matches!(self.stage, Stage::Rests) && self.is_wanted() {
            self.begin(Duration::ZERO, false, cx);
        }
    }

    /// Leaves these scenes closed, and says whether the engine is still needed.
    fn take_left_closed(&mut self, found: BTreeSet<PathInProject>, cx: &mut Context<Self>) -> bool {
        self.knows_left_closed = true;
        for scene in found {
            self.scenes.entry(scene).or_insert(Scene::LeftClosed(None));
        }
        let is_wanted = self.is_wanted();
        if !is_wanted {
            self.stage = Stage::Rests;
        }
        cx.notify();
        is_wanted
    }

    fn remember(&self, scene: &PathInProject, is_closed: bool, cx: &mut Context<Self>) {
        if let Some(game) = &self.game {
            let place = game.place.clone();
            self.closed.remember(place, scene.clone(), is_closed, cx);
        }
    }

    /// Asks for the scene of the tab in front. One that is open already is shown again.
    fn load(&mut self, cx: &mut Context<Self>) {
        // An older question is taken back.
        self.loading = None;
        if !self.is_wanted() {
            return;
        }
        let (Stage::Runs(running), Some(scene)) = (&self.stage, self.front.clone()) else {
            return;
        };
        let Some(game) = &self.game else {
            return;
        };
        let link = Arc::clone(&running.link);
        let looking = game.folder(cx);
        // The engine says them again.
        self.problems.forget(&scene);
        self.scenes.insert(scene.clone(), Scene::Opens);
        let task = cx.spawn(async move |this, cx| {
            // The window can close at any moment.
            let folder = match looking.await {
                Ok(folder) => folder,
                Err(why) => {
                    drop(this.update(cx, |this, cx| this.has_no_folder(why, cx)));
                    return;
                }
            };
            let asked = this.update(cx, |this, cx| this.hand_over(folder, &scene, cx));
            if let Ok(Some(answer)) = asked {
                let answer = answer.await;
                drop(this.update(cx, |this, cx| this.loaded(scene, answer, &link, cx)));
            }
        });
        self.loading = Some(Loading {
            task,
            is_asked: false,
        });
    }

    fn loaded(
        &mut self,
        scene: PathInProject,
        answer: Result<Loaded, AskError>,
        link: &Link,
        cx: &mut Context<Self>,
    ) {
        let state = match answer {
            Ok(Loaded { is_empty, .. }) => Scene::IsOpen { is_empty },
            // Another answer says so too, and why.
            Err(AskError::Gone | AskError::Refused(Refusal::NoProject)) => return,
            Err(AskError::Refused(why)) if is_about_the_folder(&why) => {
                return self.lack_the_folder(cx);
            }
            Err(AskError::Refused(why)) => Scene::Refused(why),
            Err(AskError::TimedOut) => Scene::TookTooLong,
            Err(_) => Scene::Refused(Refusal::NotAnswered),
        };
        if matches!(state, Scene::IsOpen { .. }) {
            self.misses.count = 0;
            // Every picture after this input shows the scene.
            let from = self.view.map(|size| link.input(Input::View { size }));
            let scene = scene.clone();
            self.screen.update(cx, |screen, _| screen.show(scene, from));
        }
        self.scenes.insert(scene, state);
        cx.notify();
    }
}
