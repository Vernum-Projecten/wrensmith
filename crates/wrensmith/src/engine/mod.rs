// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The engine of one project: the program beside the app that draws its scenes (ADR 0010).
//!
//! It starts with the first scene that somebody looks at, and ends with the window of the
//! project. When it crashes, it starts again with the same scene, unless that scene was the
//! reason (Q-12, Q-19). Nothing here waits for it on the interface thread.
//!
//! - `blame`: which scene ends it
//! - `folder`: the folder that it gets, after a look whether it is still the trusted one
//! - `problems`: what it says about the scenes
//! - `process`: the program, from its start to its end
//! - `tries`: how often it starts again
//! - `screen`: its pictures
//! - `trusted`: the folder that it may open

mod blame;
mod closed;
mod problems;
mod process;
mod screen;
mod tries;
mod trusted;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::{AppContext, Context, Entity, EventEmitter, Task};
use wrensmith_link::app::{AskError, Engine as Link, Gone, LastState, News, Pending};
use wrensmith_link::message::{
    CloseScene, End, Event, Input, Leaving, LoadScene, Loaded, OpenProject, PathInProject,
    ProjectFolder, Refusal, UnsavedEdits, ViewSize,
};
use wrensmith_project::look::Game;
use wrensmith_project::trust::TrustedProject;

use crate::tools;
use blame::{Ends, Refusals, With};
use closed::Closed;
use problems::Problems;
use process::Process;
use tries::Tries;
use trusted::Trusted;

pub(crate) use problems::Problem;
pub(crate) use process::Why;
pub(crate) use screen::Screen;

/// How long the engine may take for a question. A large scene waits for the disk.
const ANSWERS: Duration = Duration::from_secs(120);

/// How often the engine may miss a folder that is right, before another one starts.
const MOST_MISSES: u8 = 3;

/// Told when the engine did not find the folder that the person trusted. It can be back already, so
/// whoever hears this asks the disk, and then tells [`Engine::folder_is_right`].
pub(crate) struct LacksTheFolder;

/// The folder that the engine did not find.
#[derive(Default)]
struct Misses {
    /// Nothing is asked of the engine until somebody looked at the folder.
    waits: bool,
    /// How often it was right after all, since a scene opened.
    count: u8,
}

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
    loading: Option<Task<()>>,
    pictures: Option<Task<()>>,
}

impl EventEmitter<LacksTheFolder> for Engine {}

/// How far the engine is.
enum Stage {
    /// Nobody needs it yet.
    Rests,
    /// It starts, for the first time or after a crash.
    Starts {
        /// Nothing during the pause before the start. Dropping it ends the process.
        process: Option<Process>,
        is_again: bool,
    },
    Runs(Running),
    /// It cannot start, or it ended too often. Only a person starts it again.
    GaveUp(Option<Why>),
}

struct Running {
    link: Arc<Link>,
    since: Instant,
    /// It does not get to its messages.
    is_silent: bool,
    /// The graphics card gets its programs ready, so the picture lacks something.
    is_preparing: bool,
    /// The folder that it got, and what waits until it is open. Nothing before the first scene.
    opens: Option<(ProjectFolder, Task<()>)>,
    /// Dropping it ends the process.
    _process: Process,
}

impl Drop for Running {
    fn drop(&mut self) {
        // Then it ends in good order. Its process has a time limit in any case.
        self.link.ask(End {}, ANSWERS).let_go();
    }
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
            running.link.input(input);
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

    fn stop(&mut self, cx: &mut Context<Self>) {
        self.work = None;
        self.loading = None;
        self.pictures = None;
        self.stage = Stage::Rests;
        // The next engine opens them anew. What was wrong with a file stays wrong.
        self.scenes
            .retain(|_, scene| matches!(scene, Scene::Refused(_) | Scene::LeftClosed(_)));
        self.screen.update(cx, |screen, _| screen.clear());
    }

    fn begin(&mut self, pause: Duration, is_again: bool, cx: &mut Context<Self>) {
        let Some(game) = self.game.clone() else {
            return;
        };
        let bevy = game.bevy.clone();
        let looking = game.folder(cx);
        self.stage = Stage::Starts {
            process: None,
            is_again,
        };
        let programs = tools::programs(cx);
        let folders = tools::folders(cx);
        let game = self.game.as_ref().filter(|_| !self.knows_left_closed);
        let left_closed = game.and_then(|game| Closed::find(game.place.clone(), cx));
        self.work = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(pause).await;
            if let Some(left_closed) = left_closed {
                let found = left_closed.await;
                let goes_on = this.update(cx, |this, cx| this.take_left_closed(found, cx));
                if !goes_on.unwrap_or(false) {
                    return;
                }
            }
            // The window can close at any moment, and the engine ends with it.
            let (Some(programs), Some(folders)) = (programs.await, folders) else {
                drop(this.update(cx, |this, cx| this.gave_up(Some(Why::NoPrograms), cx)));
                return;
            };
            if let Err(why) = looking.await {
                drop(this.update(cx, |this, cx| {
                    this.stage = Stage::Rests;
                    this.has_no_folder(why, cx);
                }));
                return;
            }
            let begun = this.update(cx, |this, _| {
                let own = Process::start(programs, folders, bevy);
                let joined = own.joined();
                if let Stage::Starts { process, .. } = &mut this.stage {
                    *process = Some(own);
                }
                joined
            });
            let Ok(joined) = begun else {
                return;
            };
            let link = match joined.await {
                Ok(link) => Arc::new(link),
                Err(why) => {
                    drop(this.update(cx, |this, cx| this.did_not_join(why, cx)));
                    return;
                }
            };
            let own = Arc::clone(&link);
            if this.update(cx, |this, cx| this.joined(own, cx)).is_err() {
                return;
            }
            while let Some(news) = link.next_news().await {
                if matches!(news, News::Gone { .. }) {
                    // The link ends each question before it says this, so what the engine still told about
                    // the scene comes first, such as a mistake in it.
                    let loading = this.update(cx, |this, _| this.loading.take());
                    if let Ok(Some(loading)) = loading {
                        loading.await;
                    }
                }
                if this.update(cx, |this, cx| this.hear(news, cx)).is_err() {
                    return;
                }
            }
        }));
        cx.notify();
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

    fn did_not_join(&mut self, why: Why, cx: &mut Context<Self>) {
        tracing::warn!(?why, "the engine did not come");
        if why.can_pass() {
            self.begin_after_a_pause(Some(why), cx);
        } else {
            self.gave_up(Some(why), cx);
        }
    }

    fn gave_up(&mut self, why: Option<Why>, cx: &mut Context<Self>) {
        self.stop(cx);
        self.stage = Stage::GaveUp(why);
        cx.notify();
    }

    fn begin_after_a_pause(&mut self, why: Option<Why>, cx: &mut Context<Self>) {
        match self.tries.next() {
            Some(pause) => self.begin(pause, true, cx),
            None => self.gave_up(why, cx),
        }
    }

    fn joined(&mut self, link: Arc<Link>, cx: &mut Context<Self>) {
        let Stage::Starts { process, .. } = &mut self.stage else {
            return;
        };
        let Some(process) = process.take() else {
            return;
        };
        if let Some(size) = self.view {
            link.input(Input::View { size });
        }
        let has = self.has_focus;
        link.input(Input::Focus { has });
        self.stage = Stage::Runs(Running {
            link,
            since: cx.background_executor().now(),
            is_silent: false,
            is_preparing: false,
            opens: None,
            _process: process,
        });
        self.problems.forget_the_engine();
        self.load(cx);
        self.look(cx);
        cx.notify();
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
        self.loading = Some(cx.spawn(async move |this, cx| {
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
        }));
    }

    /// Asks the engine for a scene, right after a look at the folder. The first time it opens
    /// the project too.
    fn hand_over(
        &mut self,
        folder: ProjectFolder,
        scene: &PathInProject,
        cx: &mut Context<Self>,
    ) -> Option<Pending<Loaded>> {
        let Stage::Runs(running) = &mut self.stage else {
            return None;
        };
        match &running.opens {
            Some((given, _)) if *given != folder => {
                self.begin_with_another_mark(cx);
                return None;
            }
            Some(_) => {}
            None => {
                let question = OpenProject {
                    folder: folder.clone(),
                    unsaved: UnsavedEdits::Keep,
                };
                let opened = running.link.ask(question, ANSWERS);
                let opens = cx.spawn(async move |this, cx| {
                    let answer = opened.await;
                    drop(this.update(cx, |this, cx| match answer {
                        Err(AskError::Refused(why)) if is_about_the_folder(&why) => {
                            this.lack_the_folder(cx);
                        }
                        Err(AskError::Refused(_) | AskError::TimedOut) => {
                            this.gave_up(Some(Why::Project), cx);
                        }
                        // A lost engine says so by itself.
                        _ => {}
                    }));
                });
                running.opens = Some((folder, opens));
            }
        }
        let scene = scene.clone();
        let answer = running.link.ask(LoadScene { scene }, ANSWERS);
        // What went down over the scene before never goes up over this one.
        running.link.input(Input::AllReleased {});
        Some(answer)
    }

    /// Takes over why a look gave no folder.
    fn has_no_folder(&mut self, why: Why, cx: &mut Context<Self>) {
        match why {
            // The project says it, and possibly asks.
            Why::Trust(_) => self.lack_the_folder(cx),
            Why::SilentDisk => {
                self.did_not_join(why, cx);
                // The next look ends when the disk answers.
                self.lack_the_folder(cx);
            }
            _ => self.did_not_join(why, cx),
        }
    }

    /// Waits for somebody who looks at the folder.
    fn lack_the_folder(&mut self, cx: &mut Context<Self>) {
        self.misses.waits = true;
        cx.emit(LacksTheFolder);
        cx.notify();
    }

    /// Goes on, because somebody looked and the folder is the trusted one.
    pub(crate) fn folder_is_right(&mut self, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.misses.waits) {
            return;
        }
        self.misses.count += 1;
        match &self.stage {
            Stage::Rests if self.misses.count > MOST_MISSES => {
                self.misses.count = 0;
                self.gave_up(Some(Why::Project), cx);
            }
            Stage::Rests => self.go_on(cx),
            Stage::Runs(_) if self.misses.count > MOST_MISSES => {
                self.misses.count = 0;
                self.begin_with_another_mark(cx);
            }
            // The scene in front asks for the folder, and that shows whether its mark is still the same.
            Stage::Runs(_) => self.load(cx),
            Stage::GaveUp(Some(Why::SilentDisk)) => {
                self.stage = Stage::Rests;
                self.go_on(cx);
            }
            Stage::Starts { .. } | Stage::GaveUp(_) => {}
        }
        cx.notify();
    }

    /// Ends the engine and starts it with the new mark. It refuses every file with the old one, for
    /// example when Git made the folder of the game anew.
    fn begin_with_another_mark(&mut self, cx: &mut Context<Self>) {
        self.stop(cx);
        self.begin_after_a_pause(Some(Why::Project), cx);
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

    /// Takes the pictures of the engine, as long as somebody sees them.
    fn look(&mut self, cx: &mut Context<Self>) {
        let Stage::Runs(running) = &self.stage else {
            return;
        };
        if !self.is_seen || self.pictures.is_some() {
            return;
        }
        let link = Arc::clone(&running.link);
        let screen = self.screen.downgrade();
        self.pictures = Some(cx.spawn(async move |this, cx| {
            while let Some(picture) = link.next_picture().await {
                let Ok(is_shown) = screen.update(cx, |screen, _| screen.take(picture)) else {
                    return;
                };
                if !is_shown {
                    continue;
                }
                let told = this.update(cx, |this, cx| {
                    this.ends.works();
                    this.refusals.works();
                    if let Some(scene) = &this.front
                        && let Some(scene) = this.on_trial.take(scene)
                    {
                        this.remember(&scene, false, cx);
                    }
                    this.screen.update(cx, |_, cx| cx.notify());
                });
                if told.is_err() {
                    return;
                }
            }
        }));
    }

    fn hear(&mut self, news: News, cx: &mut Context<Self>) {
        let Stage::Runs(running) = &mut self.stage else {
            return;
        };
        match news {
            News::Event(Event::Preparing { goes_on }) => running.is_preparing = goes_on,
            // One can come late, and the folder is back since then. So it is not said here which it is.
            News::Event(Event::FolderMissing { .. }) => return self.lack_the_folder(cx),
            News::Silent => running.is_silent = true,
            News::Answering => running.is_silent = false,
            News::Event(Event::Problem {
                file,
                scene,
                text,
                reason,
            }) => {
                let problem = Problem { file, text, reason };
                // The engine can still tell about a scene whose tab closed. The card of one that
                // ends the engine says why.
                let is_open = scene.as_ref().is_none_or(|scene| self.tabs.contains(scene));
                if !is_open && !problem.is_fatal() {
                    return;
                }
                if !self.problems.add(scene, problem) {
                    return;
                }
            }
            News::Gone { how, state } => return self.gone(how, &state, cx),
            _ => return,
        }
        cx.notify();
    }

    /// Leaves a scene closed when the engine ends because of it.
    fn find_the_guilty(&mut self, state: &LastState, worked: Duration, cx: &mut Context<Self>) {
        let mut suspects = state.suspects();
        let with = match (state.blamed(), suspects.next(), suspects.next()) {
            (Some(scene), ..) => With::Named(scene),
            (None, Some(scene), None) => With::Opening(scene),
            // The next start opens only one of them, and then it is clear.
            (None, Some(_), Some(_)) => return,
            // The one in front can be one that did not open.
            (None, None, _) => match state.reached() {
                Some(scene) => With::Drawing(scene),
                None => return,
            },
        };
        if self.ends.add(with, worked) {
            let (With::Named(scene) | With::Opening(scene) | With::Drawing(scene)) = with;
            let why = self.problems.why_it_ended(scene).cloned();
            // Without a reason only the scene is left as one.
            if why.as_ref().is_none_or(Problem::can_be_the_scene) {
                self.remember(scene, true, cx);
            }
            self.scenes.insert(scene.clone(), Scene::LeftClosed(why));
            // The others get all their tries.
            self.tries = Tries::default();
        }
    }

    /// Goes on after the engine ended without being asked.
    fn gone(&mut self, how: Gone, state: &LastState, cx: &mut Context<Self>) {
        tracing::warn!(?how, "the engine is gone");
        let mut worked = Duration::ZERO;
        if let Stage::Runs(running) = &self.stage {
            let now = cx.background_executor().now();
            worked = now.saturating_duration_since(running.since);
            self.tries.worked_for(worked);
        }
        if how == Gone::Left(Leaving::NoGraphics) {
            self.gave_up(Some(Why::NoGraphics), cx);
            return;
        }
        if let Some(fault) = self.problems.of_the_card().cloned() {
            self.met_a_fault_of_the_card(fault, state, worked, cx);
        } else {
            self.find_the_guilty(state, worked, cx);
            self.stop(cx);
            if self.is_wanted() {
                self.begin_after_a_pause(None, cx);
            }
        }
        cx.notify();
    }

    /// Starts the engine again after a fault that can go away by itself, and blames no scene for it.
    ///
    /// When no try helps, a shader can still be one that only this scene needs. Then it stays closed,
    /// and the others open. That is not remembered, because a new driver can change it.
    fn met_a_fault_of_the_card(
        &mut self,
        fault: Problem,
        state: &LastState,
        worked: Duration,
        cx: &mut Context<Self>,
    ) {
        self.stop(cx);
        if !self.is_wanted() {
            return;
        }
        let scene = state.reached();
        let scene = scene.filter(|_| fault.is_a_refused_shader());
        // A late one gives the engine all its tries again, so it has a count of its own.
        let is_too_often = Tries::is_steady(worked) && self.refusals.add_late(scene, worked);
        if !is_too_often && let Some(pause) = self.tries.next() {
            return self.begin(pause, true, cx);
        }
        match scene.filter(|scene| self.refusals.closes(scene)) {
            Some(scene) => {
                self.scenes
                    .insert(scene.clone(), Scene::LeftClosed(Some(fault)));
                self.tries = Tries::default();
            }
            None => self.gave_up(Some(Why::Card(fault)), cx),
        }
    }
}

/// Whether the engine says that the folder is not the one that it got.
const fn is_about_the_folder(why: &Refusal) -> bool {
    matches!(why, Refusal::FolderAway | Refusal::NotTheTrustedFolder)
}
