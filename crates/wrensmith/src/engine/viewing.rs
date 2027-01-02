// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The tool in the view, and what is selected. The engine has the last word, and a new one gets both again.

use std::time::Duration;

use gpui_kit::{App, Context, Entity, Global, Task};
use wrensmith_link::app::{AskError, Engine as Link, Pending};
use wrensmith_link::message::{
    Aims, Amount, CameraMove, CameraPlace, CameraStand, ChangeView, FindPlaceAt, HandleSpace,
    HandleTool, HelperKind, MoveCamera, PathInProject, Point, Position, Select, SelectHow,
    SelectWhat, Selection, Shading, SnapSteps, StepNumber, ThingNumber, ViewChange, ViewSide,
    ViewState, WhyUnseen,
};
use wrensmith_project::settings::{Show, Snap};

use super::Engine;
use super::running::{ANSWERS, Stage};
use crate::preferences;
use crate::scenes::open::Opened;

/// How long the engine has to say where a click was. A window waits for that.
const SOON: Duration = Duration::from_secs(2);

/// What the engine said last about its view.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[expect(clippy::struct_excessive_bools, reason = "each is a fact of its own")]
pub(super) struct Viewing {
    tool: HandleTool,
    space: HandleSpace,
    snap: Snap,
    /// The key is down that does the opposite of the switch.
    is_other_way: bool,
    looks: Looks,
    sight: Sight,
    /// The camera looks down when the pointer goes up while it flies.
    up_is_down: bool,
    /// A flat scene has no handles.
    is_flat: bool,
    /// The engine hears the keys now: a button of the mouse is down, or a key that it has is not up yet.
    is_busy: bool,
    gesture: Option<u64>,
}

/// What can look or shine to where the view looks.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Aim {
    Camera,
    Light,
}

/// How the handles work.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Tools {
    /// Nothing while no scene with handles is in the view.
    pub(crate) tool: Option<HandleTool>,
    pub(crate) space: HandleSpace,
    pub(crate) snap: Snap,
}

/// How the view shows a scene.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Looks {
    pub(crate) shading: Shading,
    /// Whether this graphics card can draw the edges of triangles.
    pub(crate) has_wireframe: bool,
    pub(crate) show: Show,
}

/// From where the view shows a scene with depth in it, and how fast its camera flies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Sight {
    pub(crate) side: ViewSide,
    pub(crate) speed: Amount,
}

impl Default for Sight {
    fn default() -> Self {
        let ViewState { side, speed, .. } = ViewState::default();
        Self { side, speed }
    }
}

/// Where the camera of the view stands, and how it is turned.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Eye {
    pub(crate) stand: CameraStand,
    /// The direction in the scene that goes to the right in the view.
    pub(crate) right: Position,
}

/// How long a press of a key moves the camera.
const STEP: Duration = Duration::from_millis(250);
/// The most that counts between two presses of a key that stays down. The second one comes later than the others.
const BETWEEN: Duration = Duration::from_millis(100);

/// The speed that a person chose last. It stays until the app closes, for every project.
struct LastSpeed(Amount);

impl Global for LastSpeed {}

/// Returns what the view shows beside a scene, each with whether it does.
const fn shown(show: Show) -> [(HelperKind, bool); 5] {
    [
        (HelperKind::Grid, show.grid),
        (HelperKind::Lights, show.lights),
        (HelperKind::Cameras, show.cameras),
        (HelperKind::Empty, show.empty),
        (HelperKind::Sky, show.sky),
    ]
}

impl Viewing {
    pub(super) fn new(cx: &App) -> Self {
        let chosen = preferences::current(cx);
        let mut sight = Sight::default();
        if let Some(LastSpeed(speed)) = cx.try_global() {
            sight.speed = *speed;
        }
        Self {
            sight,
            snap: chosen.snap,
            up_is_down: chosen.up_is_down,
            looks: Looks {
                show: chosen.show,
                ..Looks::default()
            },
            ..Self::default()
        }
    }

    const fn goes_in_steps(self) -> bool {
        self.snap.is_on != self.is_other_way
    }
}

/// Several things that were selected until a person clicked on something else.
#[derive(Debug)]
pub(super) struct Lost {
    things: Vec<ThingNumber>,
    /// The newest step of undo at that moment. After an edit it is another one.
    pub(super) step: Option<StepNumber>,
}

/// A choice from here that the engine has not answered.
#[derive(Debug, Default)]
pub(super) struct OwnSelect {
    /// How many answers are on their way.
    waiting: usize,
    things: Vec<ThingNumber>,
    /// The engine said it as news already.
    is_told: bool,
    /// What it said after that.
    later: Option<Vec<ThingNumber>>,
}

impl Engine {
    /// Returns the tool for a scene, or nothing while it is not in the view or has no handles.
    pub(crate) fn tool(&self, scene: &PathInProject) -> Option<HandleTool> {
        let has_handles = self.in_view.as_ref() == Some(scene) && !self.viewing.is_flat;
        has_handles.then_some(self.viewing.tool)
    }

    /// Notes whether the engine hears the keys now, such as for a flight.
    pub(crate) const fn set_busy(&mut self, is_busy: bool) {
        self.viewing.is_busy = is_busy;
    }

    /// Whether a key belongs to the engine before it is for a command.
    pub(crate) const fn is_busy(&self) -> bool {
        self.viewing.is_busy
    }

    /// Notes that a key went down in the view. Nobody hears the end of a choice from a menu, so that begins none.
    pub(crate) fn begin_gesture(&mut self, cx: &mut Context<Self>) {
        let gesture = self.gesture(cx);
        self.viewing.gesture = Some(gesture);
    }

    /// Returns the gesture of the key that is down, or a new one. All steps of it are one step of undo.
    pub(crate) fn gesture(&self, cx: &mut Context<Self>) -> u64 {
        let scenes = &self.scenes;
        let new = || scenes.update(cx, |scenes, _| scenes.new_gesture());
        self.viewing.gesture.unwrap_or_else(new)
    }

    /// Lets the next step be one of its own, because a key went up or the focus went elsewhere.
    pub(crate) const fn end_gesture(&mut self) {
        self.viewing.gesture = None;
    }

    /// Whether the engine shows the scene that a person works in.
    pub(crate) fn is_in_view(&self) -> bool {
        self.in_view.is_some() && self.in_view.as_ref() == self.scene_in_view()
    }

    /// Brings the camera to what is selected, or to the whole scene when nothing is.
    pub(crate) fn look_at_selection(&mut self, cx: &mut Context<Self>) {
        self.move_camera(CameraMove::Selection, cx);
    }

    /// Moves the camera of the view. A side counts at once, as with [`Self::change_view`].
    pub(crate) fn move_camera(&mut self, to: CameraMove, cx: &mut Context<Self>) {
        let Stage::Runs(running) = &self.stage else {
            return;
        };
        match to {
            CameraMove::Side(side) => self.viewing.sight.side = side,
            CameraMove::Orbit { .. } => self.viewing.sight.side = ViewSide::Free,
            CameraMove::Return(place) => self.viewing.sight.side = place.side,
            _ => {}
        }
        self.views_asked = self.views_asked.saturating_add(1);
        let number = self.views_asked;
        let answer = running.link.ask(MoveCamera { to, number }, ANSWERS);
        Self::hear_the_answer(answer, cx);
    }

    /// Returns how much of a step the camera goes now. While a key stays down, each press goes as far as the time
    /// since the last one, so the camera moves evenly on every computer. Another key begins with a whole step.
    pub(crate) fn part_of_a_step(&mut self, step: &CameraMove, cx: &App) -> f32 {
        let now = cx.background_executor().now();
        let Some(gesture) = self.viewing.gesture else {
            return 1.;
        };
        let last = self.moved.replace((gesture, step.clone(), now));
        let last = last.filter(|(last, before, _)| *last == gesture && before == step);
        last.map_or(1., |(.., at)| {
            let between = now.saturating_duration_since(at).min(BETWEEN);
            between.as_secs_f32() / STEP.as_secs_f32()
        })
    }

    /// Notes from where the camera looks at a scene.
    fn note_the_place(&mut self, scene: PathInProject, state: &ViewState) {
        if self.placed.contains(&scene) {
            let place = CameraPlace {
                camera: state.camera,
                side: state.side,
                height: state.height,
            };
            self.places.insert(scene, place);
        }
    }

    /// Lets a new engine look at a scene as the one before did. After that, the engine says where the camera is.
    pub(super) fn look_as_before(&mut self, scene: &PathInProject, cx: &mut Context<Self>) {
        if self.placed.insert(scene.clone())
            && let Some(place) = self.places.get(scene)
        {
            self.move_camera(CameraMove::Return(*place), cx);
        }
    }

    /// Changes how the view stands. It counts at once, because the next key can come before the engine answers.
    pub(crate) fn change_view(&mut self, change: ViewChange, cx: &mut Context<Self>) {
        let Stage::Runs(running) = &self.stage else {
            return;
        };
        match &change {
            ViewChange::Tool(tool) => self.viewing.tool = *tool,
            ViewChange::Space(space) => self.viewing.space = *space,
            ViewChange::Shading(shading) => self.viewing.looks.shading = *shading,
            ViewChange::Speed(speed) => {
                self.viewing.sight.speed = *speed;
                cx.set_global(LastSpeed(*speed));
            }
            _ => {}
        }
        self.views_asked = self.views_asked.saturating_add(1);
        let answer = self.ask_for(vec![change], &running.link);
        Self::hear_the_answer(answer, cx);
    }

    fn hear_the_answer(
        answer: impl Future<Output = Result<ViewState, AskError>> + 'static,
        cx: &mut Context<Self>,
    ) {
        cx.notify();
        cx.spawn(async move |this, cx| {
            let answer = answer.await;
            drop(this.update(cx, |this, cx| {
                if let Ok(state) = answer {
                    this.hear_of_the_view(this.in_view.clone(), &state, cx);
                }
            }));
        })
        .detach();
    }

    /// Returns how the handles of the scene in the view work.
    pub(crate) fn tools(&self) -> Tools {
        let Viewing { space, snap, .. } = self.viewing;
        Tools {
            tool: self.scene_in_view().and_then(|scene| self.tool(scene)),
            space,
            snap,
        }
    }

    /// Returns how the view shows the scene in it.
    pub(crate) fn looks(&self) -> Option<Looks> {
        self.is_in_view().then_some(self.viewing.looks)
    }

    /// Returns from where the view shows the scene in it. A flat one has no sides, and nobody flies there.
    pub(crate) fn sight(&self) -> Option<Sight> {
        (self.is_in_view() && !self.viewing.is_flat).then_some(self.viewing.sight)
    }

    /// Returns where the camera stands. It changes with each picture of a move, so it tells only who asks for it.
    pub(crate) const fn camera(&self) -> &Entity<Eye> {
        &self.camera
    }

    /// Takes what the person chose for the view, in this window or in another one.
    pub(super) fn use_preferences(&mut self, cx: &mut Context<Self>) {
        let chosen = preferences::current(cx);
        let (show, up_is_down) = (chosen.show, chosen.up_is_down);
        if self.viewing.up_is_down != up_is_down {
            self.viewing.up_is_down = up_is_down;
            self.change_view(ViewChange::UpIsDown(up_is_down), cx);
        }
        let old = std::mem::replace(&mut self.viewing.looks.show, show);
        for ((kind, shown), (_, before)) in shown(show).into_iter().zip(shown(old)) {
            if shown != before {
                self.change_view(ViewChange::Helper { kind, shown }, cx);
            }
        }
        if show != old {
            cx.notify();
        }
        self.use_snap(cx);
    }

    fn use_snap(&mut self, cx: &mut Context<Self>) {
        let snap = preferences::current(cx).snap;
        let old = self.viewing.snap;
        if old == snap {
            return;
        }
        if steps_of(old) != steps_of(snap) {
            self.change_view(ViewChange::Steps(steps_of(snap)), cx);
        }
        self.snap(snap, self.viewing.is_other_way, cx);
        cx.notify();
    }

    /// Does the opposite of the switch as long as a key is down, also in the middle of a drag.
    pub(crate) fn snap_the_other_way(&mut self, is_other_way: bool, cx: &mut Context<Self>) {
        self.snap(self.viewing.snap, is_other_way, cx);
    }

    fn snap(&mut self, snap: Snap, is_other_way: bool, cx: &mut Context<Self>) {
        let before = self.viewing.goes_in_steps();
        (self.viewing.snap, self.viewing.is_other_way) = (snap, is_other_way);
        let now = self.viewing.goes_in_steps();
        if before != now {
            self.change_view(ViewChange::Snaps(now), cx);
        }
    }

    /// Gives a new engine the tool and the look of the one before.
    pub(super) fn give_tool(&self, link: &Link) {
        let Viewing {
            tool,
            space,
            snap,
            looks,
            sight,
            up_is_down,
            ..
        } = self.viewing;
        let mut changes = vec![
            ViewChange::Tool(tool),
            ViewChange::Space(space),
            ViewChange::Steps(steps_of(snap)),
            ViewChange::Snaps(self.viewing.goes_in_steps()),
            ViewChange::UpIsDown(up_is_down),
            ViewChange::Speed(sight.speed),
        ];
        // The engine refuses all of them when its card cannot draw the edges.
        if looks.shading != Shading::Wireframe || looks.has_wireframe {
            changes.push(ViewChange::Shading(looks.shading));
        }
        let shown = shown(looks.show).into_iter();
        changes.extend(shown.map(|(kind, shown)| ViewChange::Helper { kind, shown }));
        self.ask_for(changes, link).let_go();
    }

    fn ask_for(&self, changes: Vec<ViewChange>, link: &Link) -> Pending<ViewState> {
        let number = self.views_asked;
        link.ask(ChangeView { changes, number }, ANSWERS)
    }

    /// Notes how the view stands. While the camera moves this comes with every picture, and mostly nothing of it
    /// is new here. An answer and news can be here in another order than the engine sent them.
    pub(super) fn hear_of_the_view(
        &mut self,
        scene: Option<PathInProject>,
        state: &ViewState,
        cx: &mut Context<Self>,
    ) {
        if state.after < self.views_heard {
            return;
        }
        self.views_heard = state.after;
        if let Some(scene) = scene {
            self.note_the_place(scene, state);
        }
        let mut now = Viewing {
            is_flat: state.is_flat,
            ..self.viewing
        };
        // What it said before it heard of the newest change is old.
        if state.after == self.views_asked {
            (now.tool, now.space) = (state.tool, state.space);
            now.looks.shading = state.shading;
            now.sight = Sight {
                side: state.side,
                speed: state.speed,
            };
        }
        now.looks.has_wireframe = state.has_wireframe;
        self.camera.update(cx, |camera, cx| {
            let eye = Eye {
                stand: state.camera,
                right: state.right,
            };
            if *camera != eye {
                *camera = eye;
                cx.notify();
            }
        });
        if self.viewing.sight.speed != now.sight.speed {
            cx.set_global(LastSpeed(now.sight.speed));
        }
        if self.viewing != now {
            self.viewing = now;
            cx.notify();
        }
    }

    /// Returns what is selected in a scene. The last one was selected last.
    pub(crate) fn selected(&self, scene: &PathInProject) -> &[ThingNumber] {
        self.selected.get(scene).map_or(&[], Vec::as_slice)
    }

    /// Returns another number when values that come from a scene in a scene can be new.
    pub(crate) const fn other_scenes_read(&self) -> u64 {
        self.other_scenes_read
    }

    /// Returns which cameras and lights a scene has, as far as the engine said it.
    pub(crate) fn aims(&self, scene: &PathInProject) -> Option<&Aims> {
        let (of, aims) = self.aims.as_ref()?;
        (of == scene).then_some(aims)
    }

    /// Returns what the one selected thing of a scene is, when it can look as the view does.
    pub(crate) fn aim(&self, scene: &PathInProject) -> Option<Aim> {
        let [thing] = self.selected(scene) else {
            return None;
        };
        self.aim_of(scene, *thing)
    }

    /// Returns the same for any thing.
    pub(crate) fn aim_of(&self, scene: &PathInProject, thing: ThingNumber) -> Option<Aim> {
        let aims = self.aims(scene)?;
        if aims.cameras.contains(&thing) {
            Some(Aim::Camera)
        } else {
            aims.lights.contains(&thing).then_some(Aim::Light)
        }
    }

    /// Returns why nobody can see the thing that was selected last in the scene in the view.
    pub(crate) fn unseen(&self) -> Option<&WhyUnseen> {
        let (scene, thing, why) = self.unseen.as_ref()?;
        let is_chosen = self.selected(scene).last() == Some(thing);
        let is_in_view = self.is_in_view() && self.in_view.as_ref() == Some(scene);
        (is_chosen && is_in_view).then_some(why)
    }

    /// Selects what is at a place for its menu, and leaves the selection when that is in it already.
    pub(crate) fn select_for_menu(&self, at: Point) -> Option<Pending<Selection>> {
        let (Stage::Runs(running), Some(scene)) = (&self.stage, &self.in_view) else {
            return None;
        };
        let question = Select {
            scene: scene.clone(),
            what: SelectWhat::At(at),
            how: SelectHow::OnlyIfNew,
        };
        Some(running.link.ask(question, ANSWERS))
    }

    /// Asks where something new stands after a click at this place.
    pub(crate) fn place_at(&self, at: Point, cx: &App) -> Option<Task<Option<Position>>> {
        let (Stage::Runs(running), Some(scene)) = (&self.stage, &self.in_view) else {
            return None;
        };
        let scene = scene.clone();
        let found = running.link.ask(FindPlaceAt { scene, at }, SOON);
        Some(cx.spawn(async move |_| found.await.ok()?.place))
    }

    /// Selects these things and nothing else, also while the 3D view does not run.
    pub(crate) fn select(
        &mut self,
        scene: &PathInProject,
        things: Vec<ThingNumber>,
        cx: &mut Context<Self>,
    ) {
        self.is_clear_again(scene);
        self.note_the_selection(scene.clone(), things, cx);
        if self.in_view.as_ref() == Some(scene) {
            self.give_selection(cx);
        }
    }

    /// Selects what a person chose in the tree.
    pub(crate) fn select_by_hand(
        &mut self,
        scene: &PathInProject,
        things: Vec<ThingNumber>,
        cx: &mut Context<Self>,
    ) {
        self.note_the_loss(scene, &things, cx);
        self.select(scene, things, cx);
    }

    /// Notes what was selected before a click, when the click loses two things or more. One is found again at once.
    fn note_the_loss(&mut self, scene: &PathInProject, now: &[ThingNumber], cx: &Context<Self>) {
        let before = self.selected(scene);
        let lost = before.iter().filter(|thing| !now.contains(thing));
        if lost.count() < 2 {
            return;
        }
        let lost = Lost {
            things: before.to_vec(),
            step: self.newest_step(scene, cx),
        };
        let all = self.lost.entry(scene.clone()).or_default();
        // An edit came between them.
        all.retain(|it| it.step == lost.step);
        all.push(lost);
    }

    fn newest_step(&self, scene: &PathInProject, cx: &App) -> Option<StepNumber> {
        match self.scenes.read(cx).get(scene) {
            Some(Opened::IsOpen(state)) => state.undo,
            _ => None,
        }
    }

    /// Whether undo brings a selection back before it takes an edit back.
    pub(crate) fn has_lost_a_selection(&self, scene: &PathInProject, cx: &App) -> bool {
        let last = self.lost.get(scene).and_then(|all| all.last());
        last.is_some_and(|last| last.step == self.newest_step(scene, cx))
    }

    /// Selects again what the last wrong click lost. Returns whether there was something.
    pub(crate) fn select_the_lost(
        &mut self,
        scene: &PathInProject,
        cx: &mut Context<Self>,
    ) -> bool {
        let is_there = self.has_lost_a_selection(scene, cx);
        let all = self.lost.get_mut(scene).filter(|_| is_there);
        let Some(lost) = all.and_then(Vec::pop) else {
            return false;
        };
        self.select(scene, lost.things, cx);
        true
    }

    /// Gives the engine what is selected in the scene in its view.
    pub(super) fn give_selection(&mut self, cx: &Context<Self>) {
        let (Stage::Runs(running), Some(scene)) = (&self.stage, &self.in_view) else {
            return;
        };
        if let Some(things) = self.selected.get(scene) {
            let question = Select {
                scene: scene.clone(),
                what: SelectWhat::Things(things.clone()),
                how: SelectHow::Only,
            };
            let (answer, scene, things) = (
                running.link.ask(question, ANSWERS),
                scene.clone(),
                things.clone(),
            );
            let own = self.own_selects.entry(scene.clone()).or_default();
            *own = OwnSelect {
                waiting: own.waiting.saturating_add(1),
                things: things.clone(),
                ..OwnSelect::default()
            };
            cx.spawn(async move |this, cx| {
                let answer = answer.await;
                // Fails when the window closed in the meantime.
                drop(this.update(cx, |this, cx| {
                    let later = this.select_was_answered(&scene);
                    if let Some(later) = later {
                        return this.note_the_selection(scene, later, cx);
                    }
                    // One of them went while no engine ran.
                    if matches!(answer, Err(AskError::Refused(_)))
                        && this.selected(&scene) == things
                    {
                        this.note_the_selection(scene, Vec::new(), cx);
                    }
                }));
            })
            .detach();
        }
    }

    /// Notes one answer, and returns what somebody chose in the view after the last choice from here.
    fn select_was_answered(&mut self, scene: &PathInProject) -> Option<Vec<ThingNumber>> {
        let own = self.own_selects.get_mut(scene)?;
        own.waiting = own.waiting.saturating_sub(1);
        if own.waiting > 0 {
            return None;
        }
        self.own_selects.remove(scene)?.later
    }

    /// Takes over what the engine says. While it has not answered a choice from here, its news is older than that,
    /// until it says that choice itself.
    pub(super) fn hear_of_the_selection(
        &mut self,
        scene: PathInProject,
        things: Vec<ThingNumber>,
        cx: &mut Context<Self>,
    ) {
        // This can come before the answer to the click itself.
        if self.is_waiting() {
            self.note_the_loss(&scene, &things, cx);
        }
        let Some(own) = self.own_selects.get_mut(&scene) else {
            self.is_clear_again(&scene);
            return self.note_the_selection(scene, things, cx);
        };
        if own.things == things {
            (own.is_told, own.later) = (true, None);
        } else if own.is_told {
            own.later = Some(things);
        }
    }

    /// Takes over what a click chose.
    pub(super) fn hear_of_a_click(
        &mut self,
        scene: PathInProject,
        things: Vec<ThingNumber>,
        cx: &mut Context<Self>,
    ) {
        self.note_the_loss(&scene, &things, cx);
        // A choice from before the click can have come behind it, such as with a scene that was shown anew.
        if self.own_selects.contains_key(&scene) {
            return self.select(&scene, things, cx);
        }
        self.is_clear_again(&scene);
        self.note_the_selection(scene, things, cx);
    }

    fn note_the_selection(
        &mut self,
        scene: PathInProject,
        things: Vec<ThingNumber>,
        cx: &mut Context<Self>,
    ) {
        // The engine can still tell about a scene whose tab closed.
        if self.tabs.contains(&scene) && self.selected(&scene) != things {
            self.selected.insert(scene, things);
            cx.notify();
        }
    }
}

/// Returns the steps as the engine and the scene count them.
pub(crate) fn steps_of(snap: Snap) -> SnapSteps {
    let amount = |number, whole| Amount::new(f32::from(number) / whole).unwrap_or_default();
    SnapSteps {
        distance: amount(snap.centimetres, 100.),
        angle: amount(snap.degrees, 1.),
        scale: amount(snap.percent, 100.),
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{AppContext, TestAppContext};
    use wrensmith_project::ProjectRoot;

    use super::*;
    use crate::project::Project;

    /// The app is busy meanwhile, and hears of the newest question before it hears of the older ones.
    #[gpui_kit::test]
    fn only_the_newest_question_says_how_the_view_stands(cx: &mut TestAppContext) {
        let folder = tempfile::tempdir().unwrap();
        cx.update(crate::start);
        let root = ProjectRoot::open(folder.path()).unwrap();
        let project = cx.update(|cx| cx.new(|cx| Project::new(root, cx)));
        let engine = project.read_with(cx, |project, _| project.engine().clone());
        let told = |after, side, tool, shading| {
            let mut state = ViewState::default();
            (state.after, state.side) = (after, side);
            (state.tool, state.shading) = (tool, shading);
            state
        };
        let old = told(1, ViewSide::Back, HandleTool::Move, Shading::Unlit);
        let new = told(2, ViewSide::Top, HandleTool::Scale, Shading::Wireframe);
        let assert_new = |engine: &Entity<Engine>, cx: &TestAppContext, when| {
            engine.read_with(cx, |engine, _| {
                let Viewing {
                    sight, tool, looks, ..
                } = engine.viewing;
                let now = (sight.side, tool, looks.shading);
                assert_eq!(now, (new.side, new.tool, new.shading), "{when}");
            });
        };
        let (tells_old, hears_old) = async_channel::bounded(1);
        let (tells_new, hears_new) = async_channel::bounded(1);
        engine.update(cx, |engine, cx| {
            engine.views_asked = 2;
            for hears in [hears_old, hears_new] {
                let answer = async move { Ok(hears.recv().await.unwrap()) };
                Engine::hear_the_answer(answer, cx);
            }
        });
        cx.run_until_parked();
        tells_new.try_send(new).unwrap();
        tells_old.try_send(old).unwrap();
        cx.run_until_parked();
        assert_new(&engine, cx, "the older answer came last");
        engine.update(cx, |engine, cx| engine.hear_of_the_view(None, &old, cx));
        assert_new(&engine, cx, "old news came after the answer");
    }

    /// The newest choice counts at once, and news from before it does not take it back.
    #[gpui_kit::test]
    fn news_from_before_a_choice_leaves_the_choice_alone(cx: &mut TestAppContext) {
        let folder = tempfile::tempdir().unwrap();
        cx.update(crate::start);
        let root = ProjectRoot::open(folder.path()).unwrap();
        let project = cx.update(|cx| cx.new(|cx| Project::new(root, cx)));
        let engine = project.read_with(cx, |project, _| project.engine().clone());
        engine.update(cx, |engine, cx| {
            (engine.views_asked, engine.viewing.tool) = (3, HandleTool::Select);
            let mut state = ViewState::default();
            (state.after, state.tool, state.is_flat) = (2, HandleTool::Move, true);
            engine.hear_of_the_view(None, &state, cx);
            assert_eq!(engine.viewing.tool, HandleTool::Select);
            assert!(engine.viewing.is_flat, "the rest of it is news");
        });
    }
}
