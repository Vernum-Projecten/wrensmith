// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The engine of one project: the program beside the app that draws its scenes (ADR 0010).
//!
//! It starts with the first scene that somebody looks at, and ends with the window of the
//! project. When it crashes, it starts again with the same scene, unless that scene was the
//! reason (Q-12, Q-19). The scenes themselves are in [`OpenScenes`], and stay when it ends.
//! Nothing here waits for it on the interface thread.
//!
//! - `blame`: which scene ends it
//! - `ended`: what happens then
//! - `folder`: the folder that it gets, and what happens when that is not there
//! - `order`: what waits until it says what a click chose
//! - `problems`: what it says about the scenes
//! - `process`: the program, from its start to its end
//! - `running`: how the app joins it, listens to it and lets it go
//! - `showing`: the scene on its way into the view
//! - `small`: small pictures of files, from an engine of their own
//! - `tries`: how often it starts again
//! - `screen`: its pictures
//! - `trusted`: the folder that it may open
//! - `viewing`: the tool in its view, and what is selected
//! - `values`: what the inspector asks it

mod apart;
mod blame;
mod closed;
mod ended;
mod folder;
mod order;
mod pointing;
mod problems;
mod process;
mod running;
mod screen;
mod showing;
mod small;
mod through;
mod tries;
mod trusted;
mod values;
mod viewing;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::{App, AppContext, Context, Entity, Pixels, Point, Subscription, Task, Window};
use wrensmith_desk::Project as Desk;
use wrensmith_link::app::Engine as Link;
use wrensmith_link::message::{
    Aims, CameraMove, CameraPlace, Input, InputNumber, PathInProject, PixelArea, Reason, Refusal,
    ThingNumber, ViewSize, WhyUnseen,
};
use wrensmith_project::look::Game;
use wrensmith_project::scenes::HiddenOrLocked;
use wrensmith_project::trust::TrustedProject;

use crate::preferences::Preferences;
use crate::scenes::open::{LeftWork, OpenScenes, Opened};
use apart::{OfScene, Unsaved};
use blame::{Ends, Refusals};
use closed::{Closed, Known};
use folder::Misses;
use pointing::Pointing;
use problems::Problems;
use running::Stage;
use showing::NotTaken;
use small::Painter;
use tries::Tries;
use trusted::Trusted;
use viewing::Viewing;

pub(crate) use apart::Apart;
pub(crate) use folder::LacksTheFolder;
pub(crate) use order::{Needs, in_order, in_order_with, refuse, when_all_went};
pub(crate) use problems::Problem;
pub(crate) use process::Why;
pub(crate) use screen::{Screen, Seen};
pub use small::small_picture;
pub(crate) use small::{NoPicture, picture_from};
pub(crate) use through::SeenThrough;
pub(crate) use viewing::{Aim, Eye, Looks, Sight, Tools, steps_of};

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
    scenes: Entity<OpenScenes>,
    /// The scene that the engine has in its view.
    in_view: Option<PathInProject>,
    viewing: Viewing,
    /// The field that the next click in the view is for.
    pointing: Option<Pointing>,
    /// Where the camera of the view stands.
    camera: Entity<Eye>,
    /// Where it stood last in each scene with a tab, for an engine that starts again.
    places: BTreeMap<PathInProject, CameraPlace>,
    /// The scenes that the engine of now looks at from there.
    placed: BTreeSet<PathInProject>,
    /// How a key moved the camera last, in which gesture, and when.
    moved: Option<(u64, CameraMove, Instant)>,
    /// The number of the last question that changes the view.
    views_asked: u64,
    /// What is selected in each scene with a tab. It stays while the engine starts again.
    selected: BTreeMap<PathInProject, Vec<ThingNumber>>,
    /// The selections that a person lost with a click since the last edit of each scene.
    lost: BTreeMap<PathInProject, Vec<viewing::Lost>>,
    /// The last choice from here in each scene, until the engine answered it.
    own_selects: BTreeMap<PathInProject, viewing::OwnSelect>,
    /// What is hidden or locked in each scene with a tab, once that is known.
    apart: BTreeMap<PathInProject, OfScene>,
    /// What the data folder has of that, for every scene.
    kept_apart: BTreeMap<PathInProject, HiddenOrLocked>,
    unsaved_apart: Unsaved,
    row: order::Row,
    /// Why nobody can see the thing that was selected last, as the engine said it last.
    unseen: Option<(PathInProject, ThingNumber, WhyUnseen)>,
    /// The camera that the view looks through.
    through: through::Through,
    /// The cameras and lights of the scene that the engine has in its view.
    aims: Option<(PathInProject, Aims)>,
    /// How often something new came from the scenes in a scene.
    other_scenes_read: u64,
    /// The scenes that are open and that the engine did not take.
    not_taken: BTreeMap<PathInProject, NotTaken>,
    /// The scenes that ended the engine, see [`blame`]. It could sometimes say why.
    left_closed: BTreeMap<PathInProject, Option<Problem>>,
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
    /// What is wrong with the scenes themselves, whatever the engine does.
    of_scenes: Problems,
    tries: Tries,
    screen: Entity<Screen>,
    painter: Painter,
    /// Starts the engine and listens to it. Another one takes its place.
    work: Option<Task<()>>,
    /// Looks at the folder before the scene of the tab in front opens.
    looking: Option<Task<()>>,
    pictures: Option<Task<()>>,
    _changes: [Subscription; 3],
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
        let scenes = cx.new(OpenScenes::new);
        Self {
            game: None,
            stage: Stage::Rests,
            misses: Misses::default(),
            front: None,
            is_seen: false,
            has_focus: false,
            view: None,
            pointing: None,
            in_view: None,
            viewing: Viewing::new(cx),
            camera: cx.new(|_| Eye::default()),
            places: BTreeMap::new(),
            placed: BTreeSet::new(),
            moved: None,
            views_asked: 0,
            selected: BTreeMap::new(),
            lost: BTreeMap::new(),
            own_selects: BTreeMap::new(),
            apart: BTreeMap::new(),
            kept_apart: BTreeMap::new(),
            unsaved_apart: Unsaved::new(),
            row: order::Row::default(),
            unseen: None,
            aims: None,
            through: through::Through::default(),
            other_scenes_read: 0,
            not_taken: BTreeMap::new(),
            left_closed: BTreeMap::new(),
            tabs: BTreeSet::new(),
            closed: Closed::new(),
            knows_left_closed: false,
            on_trial: BTreeSet::new(),
            ends: Ends::default(),
            refusals: Refusals::default(),
            problems: Problems::default(),
            of_scenes: Problems::default(),
            tries: Tries::default(),
            screen: cx.new(|_| Screen::default()),
            painter: Painter::default(),
            work: None,
            looking: None,
            pictures: None,
            _changes: [
                cx.subscribe(&scenes, |this, _, heard, cx| this.hear_of_scenes(heard, cx)),
                cx.observe(&scenes, |this, _, cx| {
                    this.follow_apart(cx);
                    cx.notify();
                }),
                cx.observe_global::<Preferences>(Self::use_preferences),
            ],
            scenes,
        }
    }

    /// Returns the scenes that are open in the app.
    pub(crate) const fn scenes(&self) -> &Entity<OpenScenes> {
        &self.scenes
    }

    /// Returns red, green and blue at a place of the window, when nothing is over the scene there.
    pub(crate) fn colour_at(
        &self,
        at: Point<Pixels>,
        window: &Window,
        cx: &App,
    ) -> Option<[u8; 3]> {
        self.shows_a_scene()
            .then(|| self.screen.read(cx).colour_at(at, window))?
    }

    /// Whether a person sees a scene in the view.
    pub(crate) fn shows_a_scene(&self) -> bool {
        self.scene_in_view()
            .is_some_and(|scene| self.has_in_view(scene))
    }

    /// Returns where the pictures arrive.
    pub(crate) const fn screen(&self) -> &Entity<Screen> {
        &self.screen
    }

    /// Lets the engine run for a game that the person trusts.
    pub(crate) fn allow(&mut self, project: &TrustedProject, game: &Game, cx: &mut Context<Self>) {
        let game = Trusted::new(project, game);
        let is_another = self.game != game;
        if is_another {
            self.forbid(cx);
        }
        // The same one can have more time for its looks now.
        self.game = game;
        if is_another {
            self.load(cx);
        }
        self.go_on(cx);
        cx.notify();
    }

    /// Takes a later proof for the game that it has. The scenes stay open, unless it is about another folder.
    pub(crate) fn follow(&mut self, project: &TrustedProject, game: &Game, cx: &mut Context<Self>) {
        match &mut self.game {
            Some(own) if own.project.has_the_folder_of(project) => own.project = project.clone(),
            _ => self.allow(project, game, cx),
        }
    }

    /// Returns how long it may look at the folder.
    #[cfg(test)]
    pub(crate) fn time_to_look(&self) -> Option<Duration> {
        Some(self.game.as_ref()?.project.time_to_look())
    }

    /// Ends the engine, because the person does not trust the project any more. Returns the unsaved work of its scenes.
    pub(crate) fn forbid(&mut self, cx: &mut Context<Self>) -> Option<LeftWork> {
        self.game = None;
        self.painter = Painter::default();
        self.misses = Misses::default();
        self.stop(cx);
        self.looking = None;
        let left = self.scenes.update(cx, OpenScenes::let_go);
        self.not_taken.clear();
        self.left_closed.clear();
        self.knows_left_closed = false;
        self.on_trial.clear();
        self.ends = Ends::default();
        self.refusals = Refusals::default();
        self.problems = Problems::default();
        self.of_scenes = Problems::default();
        self.selected.clear();
        self.lost.clear();
        cx.notify();
        left
    }

    /// Draws this scene from now on, and starts the engine when it does not run.
    pub(crate) fn show(&mut self, scene: &PathInProject, cx: &mut Context<Self>) {
        let was_seen = std::mem::replace(&mut self.is_seen, true);
        self.tabs.insert(scene.clone());
        if self.front.as_ref() != Some(scene) {
            self.front = Some(scene.clone());
            self.clear_the_view(cx);
            self.load(cx);
        } else if !was_seen {
            // A scene in which nothing moves gets a new picture only when somebody asks.
            self.give_view(cx);
        }
        self.go_on(cx);
        self.look(cx);
        cx.notify();
    }

    /// Returns the scene that a person sees and works in.
    pub(crate) fn scene_in_view(&self) -> Option<&PathInProject> {
        self.front.as_ref().filter(|_| self.is_seen)
    }

    /// Whether a scene has a tab that was in front once.
    pub(crate) fn has_tabs(&self) -> bool {
        !self.tabs.is_empty()
    }

    /// Whether the scene of the last tab in front could not be read.
    pub(crate) fn lacks_its_scene(&self, cx: &App) -> bool {
        let front = self.front.as_ref();
        let opened = front.and_then(|front| self.scenes.read(cx).get(front));
        matches!(opened, Some(Opened::Refused(_) | Opened::TookTooLong))
    }

    /// Returns the way to the engine, for questions about what is in the view.
    pub(crate) fn link(&self) -> Option<Arc<Link>> {
        match &self.stage {
            Stage::Runs(running) => Some(Arc::clone(&running.link)),
            _ => None,
        }
    }

    /// Returns the scene that a person waits for, from the look at the folder until the app has it.
    pub(crate) fn opening<'a>(&'a self, cx: &'a App) -> Option<&'a PathInProject> {
        let scenes = self.scenes.read(cx);
        let front = self.front.as_ref().filter(|_| self.looking.is_some());
        let scene = front.or_else(|| scenes.asked_for())?;
        // One that is open is only shown again.
        (!matches!(scenes.get(scene), Some(Opened::IsOpen(_)))).then_some(scene)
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
            self.set_busy(false);
            self.is_seen = false;
            self.pictures = None;
            cx.notify();
        }
    }

    /// Returns the open scenes of the project, also when there is none yet, for work with their files.
    pub(crate) fn desk(&self, cx: &Context<Self>) -> Task<Option<Desk>> {
        let Some(game) = &self.game else {
            return Task::ready(None);
        };
        let looking = game.folder(cx);
        cx.spawn(async move |this, cx| {
            let folder = looking.await.ok()?;
            let desk = this.update(cx, |this, cx| {
                this.scenes.update(cx, |scenes, cx| scenes.desk(folder, cx))
            });
            desk.ok()?.recv().await.ok()
        })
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
        if !self.left_closed.contains_key(scene) {
            self.problems.forget(scene);
        }
        self.not_taken.remove(scene);
        self.of_scenes.forget(scene);
        self.selected.remove(scene);
        self.places.remove(scene);
        self.placed.remove(scene);
        self.lost.remove(scene);
        self.apart.remove(scene);
        if self.front.as_ref() == Some(scene) {
            self.front = None;
            self.looking = None;
            self.clear_the_view(cx);
        }
        self.scenes.update(cx, |scenes, cx| scenes.close(scene, cx));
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
        if let Some(input) = self.give_view(cx) {
            self.screen.update(cx, |screen, _| screen.begin_with(input));
        }
    }

    /// Hands the size of the view over to the engine that runs.
    pub(super) fn give_view(&self, cx: &mut Context<Self>) -> Option<InputNumber> {
        let Stage::Runs(running) = &self.stage else {
            return None;
        };
        let size = self.view?;
        let input = running.link.input(Input::View { size });
        let small = size.camera();
        self.screen
            .update(cx, |screen, _| screen.note_small(input, small));
        Some(input)
    }

    /// Returns where the small picture of the selected camera is in the view.
    pub(crate) fn small_at(&self) -> Option<PixelArea> {
        self.view?.camera()
    }

    /// Whether the engine has to know another place for it in the view of this scene.
    pub(crate) fn needs_small(&self, scene: &PathInProject, at: Option<PixelArea>) -> bool {
        self.front.as_ref() == Some(scene) && self.view.is_some() && self.small_at() != at
    }

    /// Tells the engine where it goes, or that there is no room for it.
    pub(crate) fn place_small(&mut self, at: Option<PixelArea>, cx: &mut Context<Self>) {
        if let Some(view) = self.view {
            self.resize(view.with_camera(at), cx);
        }
    }

    /// Hands over what a person does in the view of a scene, when it is the one in use. Returns its number then.
    pub(crate) fn input(&self, scene: &PathInProject, input: Input) -> Option<InputNumber> {
        if let Stage::Runs(running) = &self.stage
            && self.front.as_ref() == Some(scene)
        {
            let number = running.link.input(input);
            tracing::trace!(number = number.get(), "an input goes to the engine");
            return Some(number);
        }
        None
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
        if self.left_closed.remove(scene).is_some() {
            self.on_trial.insert(scene.clone());
        }
        // The engine shows a scene that is open as it was.
        self.let_go(scene, cx);
        self.show(scene, cx);
    }

    /// Ends the engine when it still runs, and starts it anew.
    pub(crate) fn start_again(&mut self, cx: &mut Context<Self>) {
        self.stop(cx);
        // This one gets another try too.
        if let Some(scene) = &self.front {
            self.not_taken.remove(scene);
            self.scenes
                .update(cx, |scenes, _| scenes.forget_failure(scene));
        }
        self.tries = Tries::default();
        self.ends = Ends::default();
        self.refusals = Refusals::default();
        self.load(cx);
        self.go_on(cx);
        cx.notify();
    }

    /// Returns what the tab of a scene has to say.
    pub(crate) fn status<'a>(&'a self, scene: &PathInProject, cx: &'a App) -> Status<'a> {
        if self.game.is_none() {
            return Status::NotTrusted;
        }
        if let Some(why) = self.left_closed.get(scene) {
            return Status::LeftClosed(why.as_ref());
        }
        let opened = self.scenes.read(cx).get(scene);
        let refusal = match (opened, self.not_taken.get(scene)) {
            (Some(Opened::Refused(why)), _) | (_, Some(NotTaken::Refused(why))) => Some(why),
            _ => None,
        };
        let is_too_long = matches!(opened, Some(Opened::TookTooLong))
            || matches!(self.not_taken.get(scene), Some(NotTaken::TookTooLong));
        match (refusal, &self.stage) {
            (Some(why), Stage::GaveUp(stopped)) => Status::RefusedAndGaveUp(why, stopped.as_ref()),
            (Some(why), _) => Status::Refused(why),
            _ if is_too_long => Status::TookTooLong,
            (_, Stage::GaveUp(why)) => Status::GaveUp(why.as_ref()),
            _ if self.front.as_ref() != Some(scene) => Status::NotInFront,
            (_, Stage::Rests) => Status::Starts { is_again: false },
            (_, Stage::Starts { is_again, .. }) => Status::Starts {
                is_again: *is_again,
            },
            (_, Stage::Runs(running)) if running.is_silent => Status::Silent,
            (_, Stage::Runs(running)) => match opened {
                Some(Opened::IsOpen(state)) if self.in_view.as_ref() == Some(scene) => {
                    Status::IsOpen {
                        is_empty: state.things == 0,
                        is_preparing: running.is_preparing,
                    }
                }
                _ => Status::Opens,
            },
        }
    }

    /// Returns which scenes are inside each other, when this open scene leads to them.
    pub(crate) fn circle(&self, scene: &PathInProject) -> Option<&Reason> {
        self.of_scenes.circle(scene)
    }

    /// Returns everything that is wrong with the open scenes and with the engine.
    pub(crate) fn problems(&self) -> impl Iterator<Item = &Problem> {
        let of_scenes = self.of_scenes.of_all(&self.tabs);
        // The desk knows the open scenes as they are now, and the engine reads their files.
        let of_engine = self.problems.of_all(&self.tabs);
        let of_engine = of_engine.filter(|one| !(self.of_scenes.has_circle() && one.is_circle()));
        of_engine.chain(of_scenes)
    }

    /// Whether the tab in front waits for its scene. One that crashed the engine stays closed.
    fn is_wanted(&self) -> bool {
        self.front
            .as_ref()
            .is_some_and(|scene| !self.left_closed.contains_key(scene))
    }

    /// Starts the engine when a scene waits for it.
    fn go_on(&mut self, cx: &mut Context<Self>) {
        if matches!(self.stage, Stage::Rests) && self.is_wanted() {
            self.begin(Duration::ZERO, false, cx);
        }
    }

    /// Leaves these scenes closed, and says whether the engine is still needed.
    fn take_known(&mut self, found: Known, cx: &mut Context<Self>) -> bool {
        self.knows_left_closed = true;
        self.kept_apart = found.apart;
        if let Some(front) = self.front.clone() {
            self.find_apart(&front, cx);
        }
        for scene in found.left_closed {
            self.left_closed.entry(scene).or_insert(None);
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
}
