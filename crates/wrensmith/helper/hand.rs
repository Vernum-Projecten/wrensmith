// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The tools of the engine that stands in. Each click selects the first thing of the scene. Each drag and each step with one of them changes the first thing of the scene, and
//! [`Hand::place`] says how.

use std::thread;
use std::time::Duration;

use wrensmith_link::engine::{FromApp, Link, NotSent, Reply};
use wrensmith_link::message::{
    Asked, Button, DescribedTypes, Done, Dragged, Event, FindPlaces, FollowDrag, FoundPlaces,
    HandleTool, HideAndLock, Input, InputNumber, Key, PathInProject, Select, SelectWhat, Selection,
    ThingAt, ThingMove, ThingNumber, ThingValues, ViewChange, ViewState,
};

use crate::sample;

/// The thing that each click selects.
const FIRST: ThingNumber = ThingNumber(1);

#[derive(Default)]
pub(crate) struct Hand {
    scene: Option<PathInProject>,
    /// How many things are selected.
    selected: usize,
    state: ViewState,
    press: InputNumber,
    is_held: bool,
    is_called_off: bool,
    /// How often the pointer moved since the press, and how much of that the app knows.
    moves: u8,
    told: u8,
    /// How many steps the app asked for.
    steps: u8,
    asked: Option<(FollowDrag, Reply<FollowDrag>)>,
    /// Each `Select` of a scene with "gap" in its name, until the next click.
    unanswered: Vec<(Selection, Reply<Select>)>,
    /// Each step in a scene with "stuck" in its name, which never gets an answer.
    stuck: Vec<Reply<FindPlaces>>,
}

impl Hand {
    /// Takes a scene into the view.
    pub(crate) fn show(&mut self, scene: &PathInProject, link: &Link) -> Result<(), NotSent> {
        self.scene = Some(scene.clone());
        self.state.is_flat = scene.as_str().contains("flat");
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

    fn tell(&self, scene: Option<PathInProject>, link: &Link) -> Result<(), NotSent> {
        let state = self.state;
        link.tell(Event::ViewChanged { scene, state })
    }

    /// Listens to everything that the app says, and returns what is not only for the tools.
    pub(crate) fn hear(
        &mut self,
        message: FromApp,
        link: &Link,
    ) -> Result<Option<FromApp>, NotSent> {
        match message {
            FromApp::Asked(Asked::ChangeView(question, reply)) => {
                for change in &question.changes {
                    match change {
                        ViewChange::Tool(tool) => self.state.tool = *tool,
                        ViewChange::Space(space) => self.state.space = *space,
                        ViewChange::Snaps(snaps) => self.state.snaps = *snaps,
                        ViewChange::Steps(steps) => self.state.steps = *steps,
                        _ => {}
                    }
                }
                self.tell(None, link)?;
                reply.give(self.state);
            }
            FromApp::Asked(Asked::MoveCamera(question, reply)) => {
                // A test reads where the camera went, and with how many things selected.
                if let Ok(program) = std::env::current_exe() {
                    let to = format!("{:?} {}", question.to, self.selected);
                    drop(std::fs::write(program.with_file_name("camera"), to));
                }
                reply.give(self.state);
            }
            FromApp::Asked(Asked::Select(question, reply)) => {
                if let Ok(program) = std::env::current_exe() {
                    let what = format!("{:?}", question.what);
                    drop(super::add_line(&program, "selected", &what));
                }
                if let SelectWhat::Things(things) = question.what {
                    if question.scene.as_str().contains("late") {
                        thread::sleep(Duration::from_millis(300));
                        let (scene, selection) = (question.scene, Selection::new(things.clone()));
                        link.tell(Event::SelectionChanged { scene, selection })?;
                    } else if question.scene.as_str().contains("gap") {
                        let (scene, selection) = (question.scene, Selection::new(things.clone()));
                        link.tell(Event::SelectionChanged { scene, selection })?;
                        self.unanswered.push((Selection::new(things), reply));
                        return Ok(None);
                    }
                    reply.give(Selection::new(things));
                }
            }
            FromApp::Asked(Asked::ReadValues(question, reply)) => {
                reply.give(values_in(&question.scene));
            }
            FromApp::Asked(Asked::DescribeTypes(_, reply)) => {
                reply.give(all_types());
            }
            // As the real engine. Without this answer the app shows the whole scene anew after each edit.
            FromApp::Asked(Asked::ChangeShown(_, reply)) => reply.give(Done::new()),
            FromApp::Asked(Asked::FindPlaces(question, reply))
                if question.scene.as_str().contains("stuck") =>
            {
                self.stuck.push(reply);
            }
            FromApp::Asked(Asked::FindPlaces(question, reply)) => {
                self.steps = self.steps.saturating_add(1);
                let mut found = FoundPlaces::default();
                found.places.push(self.after_a_step(question.by));
                reply.give(found);
            }
            FromApp::Asked(Asked::FindPlacesIn(question, reply)) => {
                let places = question.things.into_iter().map(|thing| ThingAt {
                    thing,
                    translation: Some([5.0, 0.0, 0.0]),
                    rotation: None,
                    scale: None,
                });
                let mut found = FoundPlaces::default();
                found.places.extend(places);
                reply.give(found);
            }
            FromApp::Asked(Asked::FollowDrag(question, reply)) => {
                self.asked = Some((question, reply));
                self.answer();
            }
            FromApp::Input { number, input } => {
                self.take(number, &input);
                if matches!(
                    input,
                    Input::Button {
                        button: Button::Left,
                        down: true
                    }
                ) && let Some(scene) = self.scene.clone()
                {
                    let things = if scene.as_str().contains("several") {
                        vec![ThingNumber(2), FIRST]
                    } else {
                        vec![FIRST]
                    };
                    self.selected = things.len();
                    let selection = Selection::new(things);
                    link.tell(Event::SelectionChanged { scene, selection })?;
                    for (selection, reply) in self.unanswered.drain(..) {
                        reply.give(selection);
                    }
                }
                return Ok(Some(FromApp::Input { number, input }));
            }
            other => return Ok(Some(other)),
        }
        Ok(None)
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
            } if Key::of("escape").as_ref() == Some(key) => self.is_called_off = true,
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

    /// Goes to another place with each step, and never to one where a drag ends.
    fn after_a_step(&self, by: ThingMove) -> ThingAt {
        let far = 10.0 + f32::from(self.steps);
        ThingAt {
            thing: FIRST,
            translation: matches!(by, ThingMove::Move(_)).then_some([far, 0.0, 0.0]),
            rotation: matches!(by, ThingMove::Turn { .. }).then_some([1.0, 0.0, 0.0, 0.0]),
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

fn values_in(scene: &PathInProject) -> ThingValues {
    let mut values = sample::thing(1).1;
    // A shape with a colour whose file nobody made.
    if scene.as_str().contains("coloured") {
        let parts = values.parts.iter_mut();
        for part in parts.filter(|part| part.name.as_str() == sample::MATERIAL) {
            part.value = sample::file("materials/ff8800.gltf#Material0/std");
        }
    }
    values
}

fn all_types() -> DescribedTypes {
    let mut found = DescribedTypes::default();
    found.types = sample::types().into_values().collect();
    found
}
