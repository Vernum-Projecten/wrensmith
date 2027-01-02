// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The tools of the engine that stands in. Each click selects the first thing of the scene. Each drag and each step with one of them changes the first thing of the scene, and
//! [`Hand::place`] says how.

use std::thread;
use std::time::Duration;

use wrensmith_link::engine::{FromApp, Link, NotSent, Reply};
use wrensmith_link::message::{
    Aims, Amount, Asked, Button, CameraInGame, CameraMove, ChangeShown, DescribeTypes,
    DescribedTypes, Done, Dragged, DrawsIn, Event, FindGround, FindPlaceAt, FindPlaces,
    FindPlacesIn, FollowDrag, FoundGround, FoundPlaceAt, FoundPlaces, HandleTool, HideAndLock,
    Input, InputNumber, Key, NamedThing, PathInProject, PickThing, Picked, PixelSize, Position,
    ReadSelection, ReadValues, Select, SelectWhat, Selection, Text, ThingAt, ThingMove,
    ThingNumber, ThingValues, TypeInfo, ValueKind, ValueNow, ViewChange, ViewSide, ViewState,
    WhyUnseen,
};
use wrensmith_scene::{Document, Handover};

use crate::sample;

/// The thing that each click selects.
const FIRST: ThingNumber = ThingNumber(1);

#[derive(Default)]
pub(crate) struct Hand {
    scene: Option<PathInProject>,
    selected: Vec<ThingNumber>,
    state: ViewState,
    press: InputNumber,
    is_held: bool,
    is_called_off: bool,
    /// How often the pointer moved since the press, and how much of that the app knows.
    moves: u8,
    told: u8,
    /// How often the camera moved with the view.
    places: u8,
    /// The last place of the camera in a scene with "late" in its name, until the view leaves it.
    late: Option<Event>,
    /// How many steps the app asked for.
    steps: u8,
    asked: Option<(FollowDrag, Reply<FollowDrag>)>,
    /// Each `Select` of a scene with "gap" or "hush" in its name, until the next click.
    unanswered: Vec<(Selection, Reply<Select>)>,
    /// Each step in a scene with "stuck" in its name, which never gets an answer.
    stuck: Vec<Reply<FindPlaces>>,
    /// The same for what goes into a group, until the next click.
    stuck_in: Vec<(FoundPlaces, Reply<FindPlacesIn>)>,
    /// Each step in a scene with "behind" in its name, until somebody asks what a click chose, and a moment longer.
    behind: Vec<(FoundPlaces, Reply<FindPlaces>)>,
    /// Each question what a click chose in a scene with "numb" in its name, which never gets an answer.
    numb: Vec<Reply<ReadSelection>>,
    /// The same for where a click was, with "silent" in the name.
    silent: Vec<Reply<FindPlaceAt>>,
    /// Each question what a type is in a scene with "busy" in its name, which never gets an answer.
    busy: Vec<Reply<DescribeTypes>>,
    /// Each question for values in a scene with "blank" in its name but the first one, which never gets an answer.
    blank: Vec<Reply<ReadValues>>,
    /// Whether somebody asked for values in a scene with "renewed" or "blank" in its name.
    is_read: bool,
    /// The question for the next click.
    picks: Option<Reply<PickThing>>,
    /// The scene itself, as the real engine reads it.
    document: Option<Document>,
    /// The fence of a garden, when the person gave it one.
    fence: Option<ValueNow>,
}

/// The parts of Bevy that the real engine is built without. A test of the engine holds the list against it.
const NOT_IN_VIEW: &str = include_str!("../../../data/bevy/not-in-view.txt");

/// It knows the parts of Bevy that the real engine knows, and no value of them.
fn describe(question: DescribeTypes) -> DescribedTypes {
    let mut types = sample::types();
    for kind in question.types {
        let name = kind.as_str().to_owned();
        if NOT_IN_VIEW.lines().any(|other| other == name) {
            continue;
        }
        types.entry(name).or_insert_with(|| TypeInfo {
            name: kind,
            kind: ValueKind::Fields { fields: Vec::new() },
            start: None,
            help: None,
        });
    }
    let mut found = DescribedTypes::default();
    found.types = types.into_values().collect();
    found
}

/// Waits until the test writes the file `answer` beside this program, and takes it away for the next time.
fn wait_for_the_test() {
    let Ok(program) = std::env::current_exe() else {
        return;
    };
    let answer = program.with_file_name("answer");
    for _ in 0..3_000 {
        if std::fs::remove_file(&answer).is_ok() {
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

/// The first thing is a camera in a scene with "camera" in its name, and a light in one with "light".
fn aims(scene: &str) -> Aims {
    let mut aims = Aims::default();
    let named = |thing, name: &str| NamedThing {
        thing,
        name: Some(Text::shortened(name)),
    };
    if scene.contains("light") {
        aims.lights = vec![FIRST];
    }
    if scene.contains("camera") {
        let mut camera = CameraInGame::new(FIRST);
        camera.name = Some(Text::shortened("Game camera"));
        camera.is_on = !scene.contains("cameras_off");
        camera.over = scene
            .contains("cameras_top")
            .then(|| named(ThingNumber(2), "Map camera"));
        camera.under = scene
            .contains("cameras_low")
            .then(|| named(ThingNumber(2), "Map camera"));
        if scene.contains("cameras_part") {
            camera.draws = DrawsIn::PartOfWindow;
            camera.part = PixelSize::new(960, 1080);
        }
        if scene.contains("cameras_image") {
            camera.draws = DrawsIn::Elsewhere;
        }
        aims.cameras = vec![camera];
        aims.first = Some(FIRST);
    }
    if scene.contains("cameras_over") {
        aims.first = None;
        aims.same_order = Some([
            named(FIRST, "Game camera"),
            named(ThingNumber(2), "Map camera"),
        ]);
    }
    if scene.contains("cameras_off") {
        aims.first = None;
        aims.all_off = true;
    }
    aims
}

/// Puts everything to one place in something else.
fn places_in(question: FindPlacesIn) -> FoundPlaces {
    let is_slanted = question.scene.as_str().contains("slant");
    let slanted = question.things.clone().into_iter().filter(|_| is_slanted);
    let slanted = slanted.collect();
    let holder = question
        .inside
        .filter(|_| question.scene.as_str().contains("holder"));
    let places = question.things.into_iter().map(|thing| ThingAt {
        thing,
        translation: Some([5.0, 0.0, 0.0]),
        rotation: None,
        scale: None,
    });
    let mut found = FoundPlaces::default();
    found.places.extend(places);
    found.middle = question.in_a_new_one.then_some([1.0, 2.0, 3.0]);
    found.slanted = slanted;
    found.without_transform.extend(holder);
    found
}

/// Only a scene with "crate" in its name has something in the middle of the view.
fn find_ground(question: &FindGround, reply: Reply<FindGround>) {
    if question.scene.as_str().contains("crate")
        && let Ok(program) = std::env::current_exe()
    {
        let mut found = FoundGround::default();
        found.height = Amount::new(1.);
        reply.give(found);
        drop(super::add_line(&program, "ground", "1"));
    }
}

/// The sky is at the top of the view, and goes on below the bars there.
fn place_at(question: &FindPlaceAt) -> FoundPlaceAt {
    let is_sky = question.at.y() < 150.;
    let mut found = FoundPlaceAt::default();
    found.place = Position::new(7., 1., 2.).filter(|_| !is_sky);
    found
}

impl Hand {
    /// Takes a scene into the view, with its last piece. No test that looks at the text has more than one.
    pub(crate) fn show(
        &mut self,
        scene: &PathInProject,
        piece: Vec<u8>,
        link: &Link,
    ) -> Result<(), NotSent> {
        self.document = Document::copy_of(&[Handover::from_bytes(piece)]).ok();
        self.tell_late(link)?;
        self.state.through = None;
        self.scene = Some(scene.clone());
        self.end_pick(Picked::Ended {});
        self.state.is_flat = scene.as_str().contains("flat");
        // No two axes lie over each other from there.
        self.state.camera.at = Position::new(3., 2., 4.).unwrap_or_default();
        link.tell(Event::AimsChanged {
            scene: scene.clone(),
            aims: aims(scene.as_str()),
        })?;
        self.tell(Some(scene.clone()), link)
    }

    /// Writes down what is hidden or locked, and whether the scene was in the view already.
    pub(crate) fn hide(&self, question: &HideAndLock, reply: Reply<HideAndLock>) {
        if let Ok(program) = std::env::current_exe() {
            let is_shown = self.scene.as_ref() == Some(&question.scene);
            let heard = format!("{question:?}, is shown: {is_shown}");
            drop(super::add_line(&program, "inputs", &heard));
        }
        reply.give(Done::new());
    }

    fn edit(&mut self, question: ChangeShown, link: &Link) -> Result<(), NotSent> {
        // Every edit repairs it.
        if !question.scene.as_str().contains("dim") {
            self.says_why(None, link)?;
        }
        let change = question.change.into_bytes();
        let follows = self.document.as_mut();
        if follows.is_some_and(|it| it.follow(&Handover::from_bytes(change.clone())).is_err()) {
            self.document = None;
        }
        let change = String::from_utf8_lossy(&change);
        if change.contains("fence") {
            let has_one = change.contains("fence: Some(");
            self.fence = has_one.then(|| ValueNow::Choice {
                name: "Some".into(),
                values: vec![ValueNow::One("0.0".into())],
            });
        }
        Ok(())
    }

    fn end_pick(&mut self, with: Picked) -> bool {
        self.picks.take().map(|reply| reply.give(with)).is_some()
    }

    fn tell(&self, scene: Option<PathInProject>, link: &Link) -> Result<(), NotSent> {
        let state = self.state;
        link.tell(Event::ViewChanged { scene, state })
    }

    fn tell_late(&mut self, link: &Link) -> Result<(), NotSent> {
        self.late.take().map_or(Ok(()), |late| link.tell(late))
    }

    fn move_camera(&mut self, to: &CameraMove, link: &Link) -> Result<(), NotSent> {
        match *to {
            CameraMove::Side(side) => self.state.side = side,
            CameraMove::Orbit { .. } => self.state.side = ViewSide::Free,
            CameraMove::Return(place) => self.state.side = place.side,
            _ => {}
        }
        let before = self.state.through;
        self.state.through = match to {
            CameraMove::Through(camera) => Some(*camera),
            CameraMove::Orbit { .. } | CameraMove::Pan { .. } | CameraMove::Zoom { .. } => before,
            _ => None,
        };
        if let (Some(camera), true) = (before, self.state.through == before)
            && let Some(scene) = self.scene.clone()
            && !matches!(to, CameraMove::Through(_))
        {
            self.places = self.places.saturating_add(1);
            let camera = ThingAt {
                thing: camera,
                translation: Some([3.0, 2.0, 3.0 + f32::from(self.places)]),
                rotation: Some([1.0, 0.0, 0.0, 0.0]),
                scale: None,
            };
            let is_late = scene.as_str().contains("late");
            let moved = Event::CameraMoved {
                scene,
                camera,
                without_transform: Vec::new(),
            };
            if is_late {
                self.late = Some(moved);
            } else {
                link.tell(moved)?;
            }
        }
        if self.state.through != before {
            self.tell_late(link)?;
            self.tell(self.scene.clone(), link)?;
        }
        // A test reads where the camera went, and with how many things selected.
        if let Ok(program) = std::env::current_exe() {
            let to = format!("{:?} {}", to, self.selected.len());
            drop(std::fs::write(program.with_file_name("camera"), to));
        }
        Ok(())
    }

    fn change_view(&mut self, change: &ViewChange) {
        match change {
            ViewChange::Tool(tool) => self.state.tool = *tool,
            ViewChange::Space(space) => self.state.space = *space,
            ViewChange::Snaps(snaps) => self.state.snaps = *snaps,
            ViewChange::Steps(steps) => self.state.steps = *steps,
            ViewChange::Shading(shading) => self.state.shading = *shading,
            ViewChange::Speed(speed) => self.state.speed = *speed,
            ViewChange::UpIsDown(is) => {
                if let Ok(program) = std::env::current_exe() {
                    drop(super::add_line(&program, "up_is_down", &is.to_string()));
                }
            }
            _ => {}
        }
    }

    /// Listens to everything that the app says, and returns what is not only for the tools.
    pub(crate) fn hear(
        &mut self,
        message: FromApp,
        link: &Link,
    ) -> Result<Option<FromApp>, NotSent> {
        match message {
            FromApp::Asked(Asked::ChangeView(question, reply)) => {
                self.state.after = question.number;
                for change in &question.changes {
                    self.change_view(change);
                }
                self.tell(self.scene.clone(), link)?;
                reply.give(self.state);
            }
            FromApp::Asked(Asked::MoveCamera(question, reply)) => {
                self.state.after = question.number;
                self.move_camera(&question.to, link)?;
                self.tell(self.scene.clone(), link)?;
                reply.give(self.state);
            }
            FromApp::Asked(Asked::Select(question, reply)) => {
                self.choose(question, reply, link)?;
            }
            // As the real engine. Without this answer the app shows the whole scene anew after each edit.
            FromApp::Asked(Asked::ChangeShown(question, reply)) => {
                self.edit(question, link)?;
                reply.give(Done::new());
            }
            FromApp::Asked(Asked::ReadValues(question, reply)) => {
                self.give_values(question, reply, link)?;
            }
            FromApp::Asked(Asked::DescribeTypes(_, reply))
                if (self.scene.as_ref()).is_some_and(|it| it.as_str().contains("busy")) =>
            {
                self.busy.push(reply);
            }
            FromApp::Asked(Asked::DescribeTypes(question, reply)) => {
                reply.give(describe(question));
            }
            FromApp::Asked(Asked::ReadSelection(question, reply)) => {
                self.say_what_is_selected(&question, reply);
            }
            FromApp::Asked(Asked::FindPlaces(question, reply))
                if question.scene.as_str().contains("stuck") =>
            {
                self.stuck.push(reply);
            }
            FromApp::Asked(Asked::FindPlaces(question, reply)) => {
                self.steps = self.steps.saturating_add(1);
                let is_behind = question.scene.as_str().contains("behind");
                let mut found = FoundPlaces::default();
                for thing in question.things {
                    found.places.push(self.after_a_step(thing, &question.by));
                }
                if is_behind {
                    self.behind.push((found, reply));
                    return Ok(None);
                }
                reply.give(found);
            }
            FromApp::Asked(Asked::FindPlacesIn(question, reply))
                if question.scene.as_str().contains("stuck") =>
            {
                self.stuck_in.push((places_in(question), reply));
            }
            FromApp::Asked(Asked::FindPlacesIn(question, reply)) => reply.give(places_in(question)),
            FromApp::Asked(Asked::FindGround(question, reply)) => find_ground(&question, reply),
            FromApp::Asked(Asked::FindPlaceAt(question, reply)) => {
                if question.scene.as_str().contains("silent") {
                    self.silent.push(reply);
                } else {
                    reply.give(place_at(&question));
                }
            }
            FromApp::Asked(Asked::PickThing(_, reply)) => {
                self.end_pick(Picked::Ended {});
                self.picks = Some(reply);
            }
            FromApp::Asked(Asked::EndPick(_, reply)) => {
                self.end_pick(Picked::Ended {});
                reply.give(Done::new());
            }
            FromApp::Asked(Asked::FollowDrag(question, reply)) => {
                self.asked = Some((question, reply));
                self.answer();
            }
            FromApp::Input { number, input } => {
                self.take(number, &input);
                self.select_with(&input, link)?;
                return Ok(Some(FromApp::Input { number, input }));
            }
            other => return Ok(Some(other)),
        }
        Ok(None)
    }

    /// The house in a scene with "renewed" in its name comes from another scene, which is read a moment later.
    fn give_values(
        &mut self,
        question: ReadValues,
        reply: Reply<ReadValues>,
        link: &Link,
    ) -> Result<(), NotSent> {
        let scene = question.scene;
        if scene.as_str().contains("blank") && std::mem::replace(&mut self.is_read, true) {
            self.blank.push(reply);
            return Ok(());
        }
        let is_late =
            scene.as_str().contains("renewed") && !std::mem::replace(&mut self.is_read, true);
        if !is_late {
            let mut values = values_in(&scene);
            if let Some(document) = self
                .document
                .as_ref()
                .filter(|_| scene.as_str().contains("turned"))
            {
                values
                    .parts
                    .retain(|part| part.name.as_str() == sample::PLACE);
                for part in &mut values.parts {
                    part.value = turned(&document.write());
                }
            }
            let garden = values.parts.first_mut();
            if let (Some(fence), Some(garden)) = (&self.fence, garden)
                && let ValueNow::Fields(all) = &mut garden.value
                && let Some(first) = all.first_mut()
            {
                first.clone_from(fence);
            }
            reply.give(values);
            return Ok(());
        }
        reply.give(ThingValues::default());
        link.tell(Event::OtherScenesRead { scene })
    }

    fn choose(
        &mut self,
        question: Select,
        reply: Reply<Select>,
        link: &Link,
    ) -> Result<(), NotSent> {
        if let Ok(program) = std::env::current_exe() {
            let what = format!("{:?}", question.what);
            drop(super::add_line(&program, "selected", &what));
        }
        if let SelectWhat::At(_) = question.what {
            self.click(question.scene, link)?;
            reply.give(Selection::new(vec![FIRST]));
        } else if let SelectWhat::Things(things) = question.what {
            self.selected.clone_from(&things);
            if question.scene.as_str().contains("late") {
                thread::sleep(Duration::from_millis(300));
                let (scene, selection) = (question.scene, Selection::new(things.clone()));
                link.tell(Event::SelectionChanged { scene, selection })?;
            } else if question.scene.as_str().contains("hush") {
                self.unanswered.push((Selection::new(things), reply));
                return Ok(());
            } else if question.scene.as_str().contains("gap") {
                let (scene, selection) = (question.scene, Selection::new(things.clone()));
                link.tell(Event::SelectionChanged { scene, selection })?;
                self.unanswered.push((Selection::new(things), reply));
                return Ok(());
            }
            reply.give(Selection::new(things));
        }
        Ok(())
    }

    /// Selects the first thing when the left button goes down.
    fn select_with(&mut self, input: &Input, link: &Link) -> Result<(), NotSent> {
        if matches!(
            input,
            Input::Button {
                button: Button::Left,
                down: true
            }
        ) && let Some(scene) = self.scene.clone()
            && !self.end_pick(Picked::Thing(ThingNumber(3)))
        {
            let is_tardy = scene.as_str().contains("tardy");
            if is_tardy {
                wait_for_the_test();
            }
            self.click(scene, link)?;
            if is_tardy {
                // What comes behind the answer shows when the app has heard it.
                link.tell(Event::Problem {
                    file: None,
                    scene: None,
                    text: Text::shortened("The click has its answer."),
                    reason: None,
                })?;
            }
        }
        Ok(())
    }

    fn click(&mut self, scene: PathInProject, link: &Link) -> Result<(), NotSent> {
        for (found, reply) in self.stuck_in.drain(..) {
            reply.give(found);
        }
        let things = if scene.as_str().contains("several") {
            vec![ThingNumber(2), FIRST]
        } else {
            vec![FIRST]
        };
        if scene.as_str().contains("hidden") {
            let by = NamedThing {
                thing: FIRST,
                name: None,
            };
            self.says_why(Some(WhyUnseen::Hidden { by }), link)?;
        }
        if scene.as_str().contains("no_place") {
            let by = NamedThing {
                thing: FIRST,
                name: None,
            };
            self.says_why(Some(WhyUnseen::NoPlace { by }), link)?;
        }
        if scene.as_str().contains("no_size") {
            let by = NamedThing {
                thing: FIRST,
                name: None,
            };
            self.says_why(Some(WhyUnseen::NoSize { by }), link)?;
        }
        if scene.as_str().contains("no_shape") {
            self.says_why(Some(WhyUnseen::NoMesh {}), link)?;
        }
        if scene.as_str().contains("no_material") {
            self.says_why(Some(WhyUnseen::NoMaterial {}), link)?;
        }
        if scene.as_str().contains("no_model") {
            let file = PathInProject::try_from("assets/gone.glb".to_owned()).ok();
            self.says_why(Some(WhyUnseen::File { file }), link)?;
        }
        self.selected.clone_from(&things);
        // The news of it is not there yet when the app needs it, however slow this computer is.
        if !scene.as_str().contains("lazy") {
            let selection = Selection::new(things);
            link.tell(Event::SelectionChanged { scene, selection })?;
        }
        for (selection, reply) in self.unanswered.drain(..) {
            reply.give(selection);
        }
        Ok(())
    }

    fn says_why(&self, why: Option<WhyUnseen>, link: &Link) -> Result<(), NotSent> {
        let Some(scene) = self.scene.clone() else {
            return Ok(());
        };
        link.tell(Event::Unseen {
            scene,
            thing: FIRST,
            why,
        })
    }

    fn take(&mut self, number: InputNumber, input: &Input) {
        match input {
            Input::Button {
                button: Button::Left,
                down,
            } => {
                self.is_held = *down;
                if *down {
                    self.press = number;
                    self.is_called_off = false;
                    (self.moves, self.told) = (0, 0);
                }
            }
            Input::PointerMoved { .. } if self.is_held => self.moves = self.moves.saturating_add(1),
            Input::Key {
                key, down: true, ..
            } if Key::of("escape").as_ref() == Some(key) => {
                self.is_called_off = true;
                self.end_pick(Picked::Ended {});
            }
            Input::AllReleased {} => self.is_held = false,
            _ => {}
        }
        self.answer();
    }

    /// Answers when something is new.
    fn answer(&mut self) {
        let Some((question, reply)) = self.asked.take() else {
            return;
        };
        let copy = question.copies.iter().flatten().next().copied();
        let mut place = self.place();
        place.thing = copy.unwrap_or(FIRST);
        let places = vec![place];
        let has_handles = self.state.tool != HandleTool::Select;
        if question.press != self.press || self.is_called_off || !has_handles {
            reply.give(Dragged::Nothing {});
        } else if question.with_copies && copy.is_none() && self.moves > 0 {
            reply.give(Dragged::Copy {
                things: vec![FIRST],
            });
        } else if !self.is_held {
            reply.give(if self.moves > 0 {
                Dragged::LetGo { places }
            } else {
                Dragged::Nothing {}
            });
        } else if self.moves > self.told {
            self.told = self.moves;
            reply.give(Dragged::To { places });
        } else {
            self.asked = Some((question, reply));
        }
    }

    fn say_what_is_selected(&mut self, question: &ReadSelection, reply: Reply<ReadSelection>) {
        if question.scene.as_str().contains("numb") {
            self.numb.push(reply);
        } else {
            // The person is quicker than such a view.
            if question.scene.as_str().contains("lazy") {
                thread::sleep(Duration::from_millis(300));
            }
            reply.give(Selection::new(self.selected.clone()));
            for (found, reply) in self.behind.drain(..) {
                thread::sleep(Duration::from_millis(300));
                reply.give(found);
            }
        }
    }

    /// Goes to another place with each step, and never to one where a drag ends.
    fn after_a_step(&self, thing: ThingNumber, by: &ThingMove) -> ThingAt {
        let far = 10.0 + f32::from(self.steps);
        ThingAt {
            thing,
            translation: match by {
                ThingMove::Move(_) => Some([far, 0.0, 0.0]),
                ThingMove::ToTheGround {} => Some([0.0, 0.5, 0.0]),
                ThingMove::ToTheView {} => Some([3.0, 2.0, 4.0]),
                ThingMove::LineUp(_) => Some([7.0, 0.0, 0.0]),
                _ => None,
            },
            rotation: matches!(by, ThingMove::Turn { .. } | ThingMove::ToTheView {})
                .then_some([1.0, 0.0, 0.0, 0.0]),
            scale: matches!(by, ThingMove::Scale(_)).then_some([far, 1.0, 1.0]),
        }
    }

    /// Moves 5 along X, or 4.5 in steps, turns half around Y, or makes it twice as high.
    fn place(&self) -> ThingAt {
        let tool = self.state.tool;
        let x = if self.state.snaps { 4.5 } else { 5.0 };
        ThingAt {
            thing: FIRST,
            translation: (tool == HandleTool::Move).then_some([x, 0.0, 0.0]),
            rotation: (tool == HandleTool::Turn).then_some([0.0, 1.0, 0.0, 0.0]),
            scale: (tool == HandleTool::Scale).then_some([1.0, 2.0, 1.0]),
        }
    }
}

/// Returns a place with the rotation that the scene itself has.
fn turned(scene: &str) -> ValueNow {
    let turn = scene.split_once("rotation: glam::Quat {");
    let turn = turn.and_then(|(_, rest)| rest.split_once('}'));
    let numbers = turn.map(|(turn, _)| turn.split(',').filter_map(|one| one.split_once(':')));
    let numbers: Vec<&str> = numbers
        .into_iter()
        .flatten()
        .map(|(_, number)| number.trim())
        .collect();
    let turn = if numbers.len() == 4 {
        &numbers[..]
    } else {
        &["0.0", "0.0", "0.0", "1.0"]
    };
    let fields = |all: &[&str]| {
        let all = all.iter().map(|text| ValueNow::One((*text).into()));
        ValueNow::Fields(all.collect())
    };
    ValueNow::Fields(vec![fields(&["0.0"; 3]), fields(turn), fields(&["1.0"; 3])])
}

fn values_in(scene: &PathInProject) -> ThingValues {
    if scene.as_str().contains("garden") {
        return sample::garden(1).1;
    }
    if scene.as_str().contains("follows") {
        let mut values = sample::follower(1).1;
        if scene.as_str().contains("painted") {
            values.parts.extend(sample::thing(1).1.parts);
        }
        return values;
    }
    if scene.as_str().contains("sign") {
        let (picture, sound) = if scene.as_str().contains("inside") {
            ("embedded://game/logo.png", "gone.ogg#loud")
        } else {
            ("gone.png", "step.ogg")
        };
        return sample::sign(1, picture, sound).1;
    }
    let mut values = sample::thing(1).1;
    if scene.as_str().contains("sky") {
        values.parts = sample::sky();
    }
    if scene.as_str().contains("door") {
        values.parts = sample::door();
    }
    // A shape with a colour whose file nobody made.
    if scene.as_str().contains("coloured") {
        let parts = values.parts.iter_mut();
        for part in parts.filter(|part| part.name.as_str() == sample::MATERIAL) {
            part.value = sample::file("materials/ff8800.gltf#Material0/std");
        }
    }
    values
}
