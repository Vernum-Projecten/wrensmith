// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A drag in the view. The engine moves the things in its picture, and one command comes of it at the end.

use std::collections::HashSet;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use tracing::warn;
use wrensmith_link::app::{AskError, Engine, Pending};
use wrensmith_link::message::{
    Dragged, FollowDrag, InputNumber, PathInProject, ThingAt, ThingNumber,
};
use wrensmith_scene::{
    Author, Command, CommandError, CommandName, Document, Done, Edit, Gesture, OpenScene, StepId,
    ThingId,
};

use crate::project::ProjectNumber;
use crate::room::Room;

/// The key of the part that holds the place of a thing.
const TRANSFORM: &str = "bevy_transform::components::transform::Transform";

/// The mouse can rest for as long as somebody likes.
const RESTS: Duration = Duration::from_hours(24);

/// How long the engine has for the end of a drag after the person let go.
const END: Duration = Duration::from_secs(2);

/// The gestures of drags. The app counts its own ones from 1.
const OURS: u64 = 1 << 63;

/// Where things are during a drag. The scene does not have it yet.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct DragView {
    /// The file of the scene.
    pub scene: PathInProject,
    /// The places of the things that move.
    pub places: Vec<ThingAt>,
}

/// A press in the view, and what comes of it.
pub(crate) struct Drag {
    scene: PathInProject,
    press: InputNumber,
    engine: Arc<Engine>,
    gesture: Gesture,
    copies: Copies,
    /// The question that waits for news. Nothing when it has to be asked again.
    asked: Option<Pin<Box<Pending<Dragged>>>>,
    newest: Vec<ThingAt>,
    /// When it is over, whatever the engine says. The person let go.
    until: Option<Instant>,
}

enum Copies {
    /// Shift was not down with the press.
    NotWanted,
    Wanted,
    /// The ones that move, and the step that made them.
    Made(Vec<ThingId>, Option<StepId>),
}

/// How a drag ends.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum End {
    /// The things stay where they are.
    Keep,
    /// They go back.
    Drop,
}

impl std::fmt::Debug for Drag {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Drag")
            .field("press", &self.press)
            .finish_non_exhaustive()
    }
}

impl Drag {
    pub(crate) const fn until(&self) -> Option<Instant> {
        self.until
    }
}

impl Room {
    pub(crate) fn drag_begins(
        &mut self,
        project: ProjectNumber,
        press: InputNumber,
        with_copies: bool,
    ) {
        if self.project_number() != Some(project) {
            return;
        }
        self.end_drag();
        let (Some(engine), Some(front)) = (self.view.engine(), self.scenes.front()) else {
            return;
        };
        let scene = front.path.clone();
        self.drag = Some(Drag {
            scene,
            press,
            engine,
            gesture: Gesture(OURS | self.count()),
            copies: if with_copies {
                Copies::Wanted
            } else {
                Copies::NotWanted
            },
            asked: None,
            newest: Vec::new(),
            until: None,
        });
    }

    pub(crate) fn drag_let_go(&mut self, project: ProjectNumber, press: InputNumber) {
        if self.project_number() == Some(project)
            && let Some(drag) = &mut self.drag
            && drag.press == press
        {
            drag.until = Instant::now().checked_add(END);
        }
    }

    /// Ends a drag where it is, because something else comes, or the engine is gone.
    pub(crate) fn end_drag(&mut self) {
        if let Some(drag) = self.drag.take() {
            self.finish_drag(&drag, End::Keep);
        }
    }

    /// Takes what the engine says about the drag.
    pub(crate) fn work_on_drag(&mut self) {
        let waker = self.waker().clone();
        let mut context = Context::from_waker(&waker);
        let Some(mut drag) = self.drag.take() else {
            return;
        };
        let answer = drag
            .asked
            .as_mut()
            .map(|asked| asked.as_mut().poll(&mut context));
        let Some(Poll::Ready(answer)) = answer else {
            if drag.until.is_some_and(|until| Instant::now() >= until) {
                warn!("the engine does not end a drag");
                self.finish_drag(&drag, End::Keep);
            } else {
                self.drag = Some(drag);
            }
            return;
        };
        drag.asked = None;
        match answer {
            Ok(Dragged::To { places }) => {
                self.tell_dragged(&drag.scene, &places);
                drag.newest = places;
                self.drag = Some(drag);
            }
            Ok(Dragged::LetGo { places }) => {
                drag.newest = places;
                self.finish_drag(&drag, End::Keep);
            }
            Ok(Dragged::Copy { things }) if matches!(drag.copies, Copies::Wanted) => {
                let (copies, step) = self.copy_for(&drag, &things);
                drag.copies = Copies::Made(copies, step);
                self.drag = Some(drag);
            }
            Ok(Dragged::Copy { .. }) => {
                warn!("the engine wants copies that nobody asked for");
                self.finish_drag(&drag, End::Drop);
            }
            Ok(_) => self.finish_drag(&drag, End::Drop),
            Err(AskError::TimedOut) => self.drag = Some(drag),
            Err(error) => {
                warn!(%error, "a drag ends without its engine");
                self.finish_drag(&drag, End::Keep);
            }
        }
    }

    /// Asks what is new. The engine has to have every change before that, such as the copies. Returns
    /// whether it asked, and then somebody has to look at the answer once, or it does not ring.
    pub(crate) fn ask_about_drag(&mut self) -> bool {
        let Some(drag) = &mut self.drag else {
            return false;
        };
        if drag.asked.is_some() || !self.view.has_sent_all() {
            return false;
        }
        let copies = match &drag.copies {
            Copies::Made(copies, _) => {
                let copies = copies.iter().map(|thing| ThingNumber(thing.number()));
                Some(copies.collect())
            }
            Copies::NotWanted | Copies::Wanted => None,
        };
        let question = FollowDrag {
            scene: drag.scene.clone(),
            press: drag.press,
            with_copies: !matches!(drag.copies, Copies::NotWanted),
            copies,
        };
        drag.asked = Some(Box::pin(drag.engine.ask(question, RESTS)));
        true
    }

    /// Makes the copies as an edit, in the same step as the drag. Returns the ones that move.
    fn copy_for(&mut self, drag: &Drag, things: &[ThingNumber]) -> (Vec<ThingId>, Option<StepId>) {
        let things = things.iter().map(|thing| ThingId::from_number(thing.0));
        let done = self.edit(&drag.scene, |opened| {
            let document = opened.scene.document();
            let things = things.filter(|thing| document.thing(*thing).is_some());
            let edit = Edit::Duplicate {
                things: things.collect(),
            };
            let command = Command::new(Author::Person, vec![edit]);
            let command = command.named(CommandName::Duplicate).during(drag.gesture);
            let done = opened.scene.run(&command)?;
            let outer = outer_of(opened.scene.document(), &done.changes.added);
            Ok::<_, CommandError>(((outer, done.step), done))
        });
        match done {
            Some(Ok(copies)) => copies,
            _ => (Vec::new(), None),
        }
    }

    fn finish_drag(&mut self, drag: &Drag, end: End) {
        let scene = &drag.scene;
        let done = self.edit(scene, |opened| {
            let done = match end {
                End::Keep => {
                    let edits = edits(opened.scene.document(), &drag.newest);
                    if edits.is_empty() {
                        return Ok(((), Done::default()));
                    }
                    let command = Command::new(Author::Person, edits).during(drag.gesture);
                    opened.scene.run(&command)?
                }
                End::Drop => {
                    let Copies::Made(copies, step) = &drag.copies else {
                        return Ok(((), Done::default()));
                    };
                    if let Some(done) = call_off(&mut opened.scene, *step)? {
                        done
                    } else {
                        // Somebody else edited since, and what they did stays.
                        let document = opened.scene.document();
                        let mut things = copies.clone();
                        things.retain(|thing| document.thing(*thing).is_some());
                        if things.is_empty() {
                            return Ok(((), Done::default()));
                        }
                        let edits = vec![Edit::Remove { things }];
                        opened.scene.run(&Command::new(Author::Person, edits))?
                    }
                }
            };
            Ok::<_, CommandError>(((), done))
        });
        if let Some(Err(error)) = done {
            warn!(%error, "a drag is no edit");
        }
        // It stands behind the edit, so nothing jumps.
        self.view.end_drag(drag.press);
        self.drag_is_over();
    }
}

/// Takes the step of a drag back when it is the last one.
fn call_off(scene: &mut OpenScene, step: Option<StepId>) -> Result<Option<Done>, CommandError> {
    if step.is_none() || scene.next_undo() != step {
        return Ok(None);
    }
    scene.undo().map_err(|broken| CommandError {
        edit: 0,
        reason: broken.into(),
    })
}

/// Returns the things that are in no other one of them. The others move along.
fn outer_of(document: &Document, things: &[ThingId]) -> Vec<ThingId> {
    let all: HashSet<ThingId> = things.iter().copied().collect();
    let is_outer = |thing: &ThingId| {
        let owner = document.thing(*thing).and_then(|thing| thing.owner());
        owner.is_none_or(|(owner, _)| !all.contains(&owner))
    };
    things.iter().copied().filter(is_outer).collect()
}

/// Writes places as edits. What is gone, and what is no number, is left out.
fn edits(document: &Document, places: &[ThingAt]) -> Vec<Edit> {
    let mut edits = Vec::with_capacity(places.len());
    let mut seen = HashSet::with_capacity(places.len());
    for place in places {
        let id = ThingId::from_number(place.thing.0);
        let Some(thing) = document.thing(id).filter(|_| seen.insert(id)) else {
            continue;
        };
        let values = values(place);
        if values.is_empty() {
            continue;
        }
        let mut parts = thing.parts();
        if parts.any(|part| part.key().raw() == TRANSFORM) {
            for (field, value) in values {
                if let Ok(field) = field.parse() {
                    edits.push(Edit::SetValue {
                        things: vec![id],
                        part: TRANSFORM.to_owned(),
                        field,
                        value,
                    });
                }
            }
        } else {
            let values = values
                .iter()
                .map(|(field, value)| format!("{field}: {value}"));
            let values: Vec<String> = values.collect();
            edits.push(Edit::AddPart {
                things: vec![id],
                part: format!("{TRANSFORM} {{ {} }}", values.join(", ")),
            });
        }
    }
    edits
}

/// Returns the values of a place as a scene writes them.
fn values(place: &ThingAt) -> Vec<(&'static str, String)> {
    let vector = |[x, y, z]: [f32; 3]| format!("glam::Vec3 {{ x: {x:?}, y: {y:?}, z: {z:?} }}");
    let turn =
        |[x, y, z, w]: [f32; 4]| format!("glam::Quat {{ x: {x:?}, y: {y:?}, z: {z:?}, w: {w:?} }}");
    let is_number = |value: &[f32]| value.iter().all(|number| number.is_finite());
    let translation = place.translation.filter(|value| is_number(value));
    let rotation = place.rotation.filter(|value| is_number(value));
    let scale = place.scale.filter(|value| is_number(value));
    let all = [
        ("translation", translation.map(vector)),
        ("rotation", rotation.map(turn)),
        ("scale", scale.map(vector)),
    ];
    let all = all.into_iter();
    all.filter_map(|(field, value)| Some((field, value?)))
        .collect()
}
