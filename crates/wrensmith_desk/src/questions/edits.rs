// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Commands on the scenes that are open, and the ways back and on.

use std::collections::{BTreeSet, HashSet};
use std::task::{Poll, Waker};

use tracing::warn;
use wrensmith_bsn::LIST;
use wrensmith_link::Trouble;
use wrensmith_link::app::AskError;
use wrensmith_link::message::{
    CompleteValues, CompletedValues, PathInProject, Reason, ReasonCode, Refusal, SceneChanges,
    SceneEdited, SceneText, StepNumber, Text, ThingNumber, ValueInside,
};
use wrensmith_scene::{
    Author, Broken, Command, CommandError, Done, Edit, EditError, FoundValues, Gesture,
    MissingValue, OpenScene, ThingId, misplaced,
};

use super::moving::view_is_busy;
use super::words;
use crate::ask::Reply;
use crate::project::ReadsLists;
use crate::room::Room;
use crate::view::Values;

/// The most values that the engine works out at once.
const MOST_VALUES: usize = 10_000;

/// The most things of one command that are looked at for a component in a wrong place.
const MOST_LOOKED_AT: usize = 1_000;

/// A command, with what is known for it by now.
#[derive(Debug)]
pub(super) struct Editing {
    scene: PathInProject,
    command: Command,
    found: FoundValues,
    /// The first edit for which the engine wrote a list of values.
    found_list: Option<usize>,
    reply: Reply<SceneEdited>,
}

/// A command that waits for whole values from the engine.
#[derive(Debug)]
pub(super) struct Asking {
    editing: Editing,
    missing: Vec<MissingValue>,
    values: Values,
}

impl Editing {
    pub(super) fn new(scene: PathInProject, command: Command, reply: Reply<SceneEdited>) -> Self {
        Self {
            scene,
            command,
            found: FoundValues::default(),
            found_list: None,
            reply,
        }
    }

    /// Carries out the command. Returns it when it needs values that only the engine knows.
    pub(super) fn run(self, room: &mut Room) -> Option<Asking> {
        let opened = room.scenes.get(&self.scene);
        let first_list = opened.and_then(|opened| first_list(&opened.scene, &self));
        let note = match (room.reads_lists(), first_list) {
            (ReadsLists::Yes, _) | (_, None) => None,
            (ReadsLists::No, Some((edit, FirstList::Written))) => {
                self.reply.refuse(list_needs_library(edit));
                return None;
            }
            (ReadsLists::No, Some(_)) => Some(ReasonCode::ListNeedsLibrary),
            (ReadsLists::Unknown, Some(_)) => Some(ReasonCode::ListMayNeedLibrary),
        };
        let outcome = room.edit(&self.scene, |opened| {
            let done = opened.scene.run_knowing(&self.command, &self.found)?;
            let mut edited = answer(&opened.scene, &done);
            edited
                .notes
                .extend(what_is_misplaced(&opened.scene, &self.command, &done));
            edited.notes.extend(note.map(Reason::new));
            Ok::<_, CommandError>((edited, done))
        });
        let error = match outcome {
            None => {
                self.reply.refuse(Refusal::SceneNotOpen);
                return None;
            }
            Some(Ok(edited)) => {
                room.tell_the_view();
                self.reply.give(edited);
                return None;
            }
            Some(Err(error)) => error,
        };
        if matches!(
            error.reason,
            EditError::ValueNotWritten(_) | EditError::NoPart(_)
        ) {
            let opened = room.scenes.get_mut(&self.scene);
            let mut missing = opened.map_or_else(Vec::new, |opened| {
                opened.scene.missing_values(&self.command, &self.found)
            });
            missing.truncate(MOST_VALUES);
            if !missing.is_empty() {
                return self.ask(room, missing, error.edit);
            }
        }
        self.reply.refuse(words::refused(&error));
        None
    }

    fn ask(self, room: &Room, missing: Vec<MissingValue>, edit: usize) -> Option<Asking> {
        let values = missing.iter().map(to_message).collect();
        let Some(values) = room.view.complete(CompleteValues {
            values,
            scene: Some(self.scene.clone()),
        }) else {
            self.reply.refuse(view_has_to_run(edit));
            return None;
        };
        Some(Asking {
            editing: self,
            missing,
            values,
        })
    }
}

impl Asking {
    /// Goes on when the engine has answered. Returns this again while it works.
    pub(super) fn look(mut self, room: &mut Room, bell: &Waker) -> Option<Self> {
        if self.editing.reply.is_cancelled() {
            return None;
        }
        match self.values.look(bell) {
            Poll::Pending if room.questions.has_no_time_left() => {
                self.editing.reply.refuse(view_is_busy());
                None
            }
            Poll::Pending => Some(self),
            Poll::Ready(Ok(completed)) => {
                let mut editing = self.editing;
                // A value without an answer is not known, so each round knows more.
                let mut wholes = whole_texts(completed);
                for missing in self.missing {
                    let whole = wholes.next().flatten();
                    if editing.found_list.is_none()
                        && whole.as_ref().is_some_and(|it| it.contains(LIST))
                    {
                        // A part can be spelled in another way than its key. A wrong number is better than no refusal.
                        editing.found_list = edit_about(&editing.command, &missing).or(Some(0));
                    }
                    editing.found.add(missing, whole);
                }
                editing.run(room)
            }
            Poll::Ready(Err(AskError::TimedOut)) => {
                warn!("the engine is too busy to complete a value");
                self.editing.reply.refuse(view_is_busy());
                None
            }
            Poll::Ready(Err(error)) => {
                warn!(%error, "the engine does not complete a value");
                self.editing.reply.refuse(view_has_to_run(0));
                None
            }
        }
    }
}

/// Returns the edit that needs a value.
fn edit_about(command: &Command, missing: &MissingValue) -> Option<usize> {
    command.edits.iter().position(|edit| match edit {
        Edit::SetValue { part, field, .. } | Edit::ChangeList { part, field, .. } => {
            // The type of a part that is a choice stands at the start of its key.
            *field == missing.field && missing.part.starts_with(part)
        }
        _ => false,
    })
}

fn whole_texts(completed: CompletedValues) -> impl Iterator<Item = Option<String>> {
    let values = completed.values.into_iter();
    values.map(|value| value.map(SceneText::into_string))
}

fn to_message(missing: &MissingValue) -> ValueInside {
    ValueInside {
        thing: missing.thing.map(|thing| ThingNumber(thing.number())),
        part: missing.part.as_str().into(),
        parts: missing
            .parts
            .iter()
            .map(|part| part.as_str().into())
            .collect(),
        field: missing.field.to_string().into(),
        outer: words::count(missing.outer),
        value: missing.value.as_deref().map(Into::into),
    }
}

/// How a command brings a list of values into a scene that has none yet.
#[derive(Clone, Copy, Debug)]
enum FirstList {
    /// It writes one.
    Written,
    /// It was in something that was copied, and nothing of that may be lost.
    Copied,
}

/// Returns the edit that brings it.
fn first_list(scene: &OpenScene, editing: &Editing) -> Option<(usize, FirstList)> {
    let has_one = |text: &str| text.split_whitespace().collect::<String>().contains(LIST);
    let mut edits = editing.command.edits.iter().enumerate();
    let found = edits.find_map(|(at, edit)| match edit {
        Edit::SetValue { value: text, .. }
        | Edit::Add { things: text, .. }
        | Edit::AddPart { part: text, .. }
        | Edit::ReplacePart { new: text, .. } => has_one(text).then_some((at, FirstList::Written)),
        Edit::Paste { things, .. } => has_one(things).then_some((at, FirstList::Copied)),
        _ => None,
    });
    let found = found.or_else(|| editing.found_list.map(|at| (at, FirstList::Written)));
    found.filter(|_| !has_one(&scene.document().write()))
}

fn list_needs_library(edit: usize) -> Refusal {
    let problem = "The Wrensmith library of this game is too old for a list of values, so nothing \
                   was written. The person can take the newer one in the menu Game.";
    let trouble = Trouble::new(ReasonCode::ListNeedsLibrary, problem);
    Refusal::EditRefused {
        edit: words::count(edit),
        problem: Text::shortened(&trouble.text),
        line: None,
        reason: Some(trouble.into_reason()),
    }
}

/// Says that the same edit works when an engine runs.
fn view_has_to_run(edit: usize) -> Refusal {
    let problem = "The 3D view has to run for this. The file leaves out the values around this one, \
                   and only the view knows them.";
    let trouble = Trouble::new(ReasonCode::ViewHasToRun, problem);
    Refusal::EditRefused {
        edit: words::count(edit),
        problem: Text::shortened(&trouble.text),
        line: None,
        reason: Some(trouble.into_reason()),
    }
}

/// Takes the gesture of the person back, when it still goes on.
pub(crate) fn call_off(
    room: &mut Room,
    path: &PathInProject,
    gesture: Gesture,
) -> Result<bool, Refusal> {
    let opened = room.scenes.get(path).ok_or(Refusal::SceneNotOpen)?;
    let last = opened.scene.next_undo();
    let last = last.and_then(|step| opened.scene.step(step));
    // An agent counts its gestures itself, and can have the same number.
    if last.is_none_or(|step| step.author != Author::Person) {
        return Ok(false);
    }
    let mut is_taken_back = false;
    travel(room, path, |scene| {
        let done = scene.cancel(gesture)?;
        is_taken_back = done.is_some();
        Ok(done)
    })?;
    Ok(is_taken_back)
}

/// Goes back or on in the list of undo of a scene.
pub(crate) fn travel(
    room: &mut Room,
    path: &PathInProject,
    go: impl FnOnce(&mut OpenScene) -> Result<Option<Done>, Broken>,
) -> Result<SceneEdited, Refusal> {
    let done = room.edit(path, |opened| {
        let done = go(&mut opened.scene)?.unwrap_or_default();
        Ok::<_, Broken>((answer(&opened.scene, &done), done))
    });
    match done {
        Some(Ok(edited)) => Ok(edited),
        Some(Err(broken)) => {
            // Some steps can be done before the broken one, and nobody has a list of what they changed.
            room.circles.look_again();
            room.view.show_again(path);
            room.tell_changes(path, SceneChanges::everything());
            let text = "The list of undo did not fit the scene, so it is empty now. The scene \
                        itself is whole.";
            room.tell_problem(path, Trouble::new(ReasonCode::UndoLost, text));
            Err(words::refused(&CommandError {
                edit: 0,
                reason: broken.into(),
            }))
        }
        None => Err(Refusal::SceneNotOpen),
    }
}

/// Says which component of the changed things does nothing where it stands. An agent cannot see that in the picture.
fn what_is_misplaced(scene: &OpenScene, command: &Command, done: &Done) -> Option<Reason> {
    let changes_parts = |edit: &Edit| {
        matches!(
            edit,
            Edit::Add { .. }
                | Edit::Paste { .. }
                | Edit::AddPart { .. }
                | Edit::RemovePart { .. }
                | Edit::ReplacePart { .. }
        )
    };
    if !command.edits.iter().any(changes_parts) {
        return None;
    }
    let changed = done.step.and_then(|step| Some(scene.step(step)?.things));
    let added = done.changes.added.iter().copied();
    let things: BTreeSet<_> = added.chain(changed.into_iter().flatten()).collect();
    let document = scene.document();
    let things = things.into_iter().filter_map(|it| document.thing(it));
    // Another scene can have parts of its own for what stands below it, and its file is not read here.
    let things = things.filter(|thing| {
        let owners = std::iter::successors(thing.owner(), |(it, _)| document.thing(*it)?.owner());
        let mut owners = owners.filter_map(|(it, _)| document.thing(it));
        !owners.any(|it| it.parts().any(|part| part.is_other_scene()))
    });
    things.take(MOST_LOOKED_AT).find_map(|thing| {
        let keys: Vec<_> = thing.parts().map(|it| it.key().into_raw()).collect();
        let keys: Vec<&str> = keys.iter().map(AsRef::as_ref).collect();
        keys.iter().find_map(|part| {
            let wrong = misplaced(part, &keys)?;
            let mut reason = Reason::new(ReasonCode::Misplaced);
            let values = [*part, wrong.on].into_iter().chain(wrong.missing);
            reason.values = values.map(Text::shortened).collect();
            Some(reason)
        })
    })
}

pub(super) fn answer(scene: &OpenScene, done: &Done) -> SceneEdited {
    let step = done.step.and_then(|step| scene.step(step));
    let mut edited = SceneEdited::default();
    edited.step = done.step.map(|step| StepNumber(step.number()));
    let added: HashSet<_> = done.changes.added.iter().copied().collect();
    let is_inside = |thing: &ThingId| {
        let view = scene.document().thing(*thing);
        let owner = view.and_then(|view| view.owner());
        owner.is_some_and(|(owner, _)| added.contains(&owner))
    };
    let mut things = done.changes.added.clone();
    let names_all = step.as_ref().is_none_or(|it| it.count <= it.things.len());
    let all = step.map_or_else(Vec::new, |step| step.things);
    things.extend(all.into_iter().filter(|thing| !added.contains(thing)));
    things.retain(|thing| scene.document().thing(*thing).is_some() && !is_inside(thing));
    edited.has_others = !names_all && things.iter().any(|thing| !added.contains(thing));
    edited.things = words::numbers(&things);
    edited
}
