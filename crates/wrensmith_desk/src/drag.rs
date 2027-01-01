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
    Author, Command, CommandError, CommandName, Document, Done, Edit, Gesture, OpenScene, ThingId,
};

use crate::desk::News;
use crate::open::Opened;
use crate::project::ProjectNumber;
use crate::questions::refused;
use crate::room::Room;

/// The key of the part that holds the place of a thing.
pub(crate) const TRANSFORM: &str = "bevy_transform::components::transform::Transform";

/// The mouse can rest for as long as somebody likes.
const RESTS: Duration = Duration::from_hours(24);

/// How long the engine has for the end of a drag after the person let go. An agent waits as long for the person.
pub(crate) const END: Duration = Duration::from_secs(2);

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
    /// When it began, compared with the questions.
    number: u64,
    scene: PathInProject,
    press: InputNumber,
    engine: Arc<Engine>,
    gesture: Gesture,
    copies: Copies,
    /// The person let go before it was its turn.
    is_let_go: bool,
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
    Made(Copied),
}

/// The copies of a drag.
struct Copied {
    /// The ones that move.
    outer: Vec<ThingId>,
    /// These and everything that was in them.
    all: HashSet<ThingId>,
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
    pub(crate) const fn number(&self) -> u64 {
        self.number
    }

    pub(crate) const fn scene(&self) -> &PathInProject {
        &self.scene
    }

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
        let (Some(engine), Some(front)) = (self.view.engine(), self.scenes.front()) else {
            return;
        };
        let scene = front.path.clone();
        let number = self.count();
        let drag = Drag {
            number,
            scene,
            press,
            engine,
            gesture: Gesture(OURS | number),
            copies: if with_copies {
                Copies::Wanted
            } else {
                Copies::NotWanted
            },
            is_let_go: false,
            asked: None,
            newest: Vec::new(),
            until: None,
        };
        match &mut self.drag {
            // The person let go of that one, and the engine did not say yet where the things are.
            Some(before) => {
                before.is_let_go = true;
                before.until = before.until.or_else(|| Instant::now().checked_add(END));
                self.next_drags.push_back(drag);
            }
            None => self.drag = Some(drag),
        }
    }

    pub(crate) fn drag_let_go(&mut self, project: ProjectNumber, press: InputNumber) {
        if self.project_number() != Some(project) {
            return;
        }
        if let Some(drag) = self.drag.as_mut().filter(|drag| drag.press == press) {
            drag.is_let_go = true;
            drag.until = Instant::now().checked_add(END);
        }
        let mut waiting = self.next_drags.iter_mut();
        if let Some(drag) = waiting.find(|drag| drag.press == press) {
            drag.is_let_go = true;
        }
    }

    /// Whether the person let go of a drag before this moment, and the engine did not say yet where the things
    /// are.
    pub(crate) fn has_drag_let_go_before(&self, number: u64) -> bool {
        let mut drags = self.drag.iter().chain(&self.next_drags);
        drags.any(|drag| drag.is_let_go && drag.number < number)
    }

    pub(crate) fn waits_for_a_drag(&self) -> bool {
        self.has_drag_let_go_before(u64::MAX)
    }

    /// Ends every drag where it is, because something else comes, or the engine is gone.
    pub(crate) fn end_drag(&mut self) {
        // The answer about the end can be here already.
        self.work_on_drag();
        self.end_all_drags();
    }

    /// Ends a drag that began before this moment. One that began later belongs to what comes then.
    pub(crate) fn end_drag_before(&mut self, number: u64) {
        let is_before = |room: &Self| room.drag.as_ref().is_some_and(|drag| drag.number < number);
        if is_before(self) {
            self.work_on_drag();
        }
        while is_before(self)
            && let Some(drag) = self.drag.take()
        {
            self.finish_drag(&drag, End::Keep);
        }
    }

    fn end_all_drags(&mut self) {
        while let Some(drag) = self.drag.take() {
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
                self.end_all_drags();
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
                drag.copies = Copies::Made(self.copy_for(&drag, &things));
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
            Copies::Made(copies) => {
                let copies = copies.outer.iter().map(|thing| ThingNumber(thing.number()));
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
    fn copy_for(&mut self, drag: &Drag, things: &[ThingNumber]) -> Copied {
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
            let copied = Copied {
                outer: outer_of(opened.scene.document(), &done.changes.added),
                all: done.changes.added.iter().copied().collect(),
            };
            Ok::<_, CommandError>((copied, done))
        });
        match done {
            Some(Ok(copies)) => copies,
            _ => Copied {
                outer: Vec::new(),
                all: HashSet::new(),
            },
        }
    }

    fn finish_drag(&mut self, drag: &Drag, end: End) {
        let scene = &drag.scene;
        let done = self.edit(scene, |opened| {
            let done = match end {
                End::Keep => {
                    let edits = edits(opened.scene.document(), &drag.newest);
                    if edits.is_empty() {
                        return Ok((None, Done::default()));
                    }
                    let command = Command::new(Author::Person, edits).during(drag.gesture);
                    match opened.scene.run(&command) {
                        Ok(done) => done,
                        // A copy that nobody can move lies hidden on the first thing.
                        Err(error) => return Ok((Some(error), take_back(opened, drag)?)),
                    }
                }
                End::Drop => take_back(opened, drag)?,
            };
            Ok((None, done))
        });
        if let Some(Ok(Some(error)) | Err(error)) = done {
            warn!(%error, "a drag is no edit");
            self.tell(News::DragRefused(refused(&error).into()));
        }
        // It stands behind the edit, so nothing jumps.
        self.view.end_drag(scene, drag.press);
        self.drag_is_over();
        self.drag = self.next_drags.pop_front();
        if let Some(next) = &mut self.drag
            && next.is_let_go
        {
            next.until = Instant::now().checked_add(END);
        }
    }
}

/// Takes away the copies that a drag made.
fn take_back(opened: &mut Opened, drag: &Drag) -> Result<Done, CommandError> {
    let Copies::Made(copies) = &drag.copies else {
        return Ok(Done::default());
    };
    if let Some(done) = call_off(&mut opened.scene, drag.gesture)? {
        return Ok(done);
    }
    // Somebody else edited since, and what they did stays. So a copy stays too when they put something into it.
    let document = opened.scene.document();
    let mut things = copies.outer.clone();
    things.retain(|thing| holds_only(document, *thing, &copies.all));
    if things.is_empty() {
        return Ok(Done::default());
    }
    let edits = vec![Edit::Remove { things }];
    opened.scene.run(&Command::new(Author::Person, edits))
}

/// Takes the copies back as if they had never been made.
fn call_off(scene: &mut OpenScene, gesture: Gesture) -> Result<Option<Done>, CommandError> {
    scene.cancel(gesture).map_err(|broken| CommandError {
        edit: 0,
        reason: broken.into(),
    })
}

/// Whether a thing is there and has nothing in it beside these.
fn holds_only(document: &Document, thing: ThingId, these: &HashSet<ThingId>) -> bool {
    let Some(thing) = document.thing(thing) else {
        return false;
    };
    let mut waiting = vec![thing];
    while let Some(thing) = waiting.pop() {
        if !these.contains(&thing.id()) {
            return false;
        }
        waiting.extend(thing.lists().flat_map(|list| list.things()));
    }
    true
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
pub(crate) fn edits(document: &Document, places: &[ThingAt]) -> Vec<Edit> {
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

/// How a thing says that it shows when what it is in shows.
pub(crate) const INHERITED: &str = "bevy_camera::visibility::Visibility::Inherited";

/// Writes a new group at this place. Bevy wants a `Visibility` on everything that holds things with one.
pub(crate) fn group_at([x, y, z]: [f32; 3]) -> String {
    let place = format!("translation: glam::Vec3 {{ x: {x:?}, y: {y:?}, z: {z:?} }}");
    format!("#Group\n{TRANSFORM} {{ {place} }}\n{INHERITED}")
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
