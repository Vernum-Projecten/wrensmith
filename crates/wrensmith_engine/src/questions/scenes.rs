// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Edits of the scenes that are open, and looks into them. All of it works with memory.
//!
//! The app does not use `wrensmith_desk` yet, which has this too. A repair here belongs there as well, and this goes when
//! the app uses it.

use bevy::ecs::world::World;
use wrensmith_link::Trouble;
use wrensmith_link::message::{
    CopiedThings, CopyThings, EditScene, ListSteps, ListThings, PathInProject, ReadThing,
    ReasonCode, Refusal, SceneEdited, SceneState, StepNumber, Steps, ThingContent, ThingHolder,
    Things,
};
use wrensmith_scene::{Broken, Changes, Document, Done, OpenScene, StepId, ThingView};

use super::words;
use crate::scene::{self, KnownTypes, Opened, Scenes, split_done};

/// The most things or steps in one answer.
const MOST: u32 = 1000;

pub(super) fn edit(world: &mut World, question: EditScene) -> Result<SceneEdited, Refusal> {
    let types = KnownTypes::of(world);
    let command = words::command(question.command)?;
    let done = scene::edit(world, &question.scene, |opened| {
        let done = opened.scene.run_knowing(&command, &types);
        let done = done.map_err(|error| words::refused(&error))?;
        Ok(answer(&opened.scene, done))
    });
    done.unwrap_or(Err(Refusal::SceneNotOpen))
}

/// Goes back or on in the list of undo of a scene.
pub(super) fn travel(
    world: &mut World,
    path: &PathInProject,
    go: impl FnOnce(&mut OpenScene) -> Result<Option<Done>, Broken>,
) -> Result<SceneEdited, Refusal> {
    let done = scene::edit(world, path, |opened| {
        let done = go(&mut opened.scene)?;
        Ok::<_, Broken>(answer(&opened.scene, done.unwrap_or_default()))
    });
    match done {
        Some(Ok(edited)) => Ok(edited),
        Some(Err(broken)) => {
            let text = "The list of undo did not fit the scene, so it is empty now. The scene \
                        itself is whole.";
            scene::tell_problem(world, path, Trouble::new(ReasonCode::UndoLost, text));
            Err(words::refused(&wrensmith_scene::CommandError {
                edit: 0,
                reason: broken.into(),
            }))
        }
        None => Err(Refusal::SceneNotOpen),
    }
}

pub(super) fn step_id(step: StepNumber) -> StepId {
    StepId::from_number(step.0)
}

pub(super) fn answer(scene: &OpenScene, done: Done) -> (SceneEdited, Changes) {
    let step = done.step.and_then(|step| scene.step(step));
    let things = step.map(|step| words::numbers(&step.things));
    let (step, changes) = split_done(done);
    let mut edited = SceneEdited::default();
    edited.step = step;
    edited.things = things.unwrap_or_default();
    (edited, changes)
}

fn opened<'w>(world: &'w World, path: &PathInProject) -> Result<&'w Opened, Refusal> {
    let scenes = world.resource::<Scenes>();
    scenes.get(path).ok_or(Refusal::SceneNotOpen)
}

pub(super) fn state(world: &World, path: &PathInProject) -> Result<SceneState, Refusal> {
    opened(world, path).map(Opened::state)
}

pub(super) fn list_things(world: &World, question: &ListThings) -> Result<Things, Refusal> {
    let document = opened(world, &question.scene)?.scene.document();
    let some = |things: &mut dyn Iterator<Item = ThingView<'_>>| {
        let (from, most) = (number(question.from), number(question.most.min(MOST)));
        let (mut found, mut all) = (Things::default(), 0_usize);
        for view in things {
            if (from..from.saturating_add(most)).contains(&all) {
                found.things.push(words::info(&view));
            }
            all = all.saturating_add(1);
        }
        found.all = words::count(all);
        found
    };
    match &question.of {
        ThingHolder::Top => Ok(some(&mut document.things())),
        ThingHolder::Thing {
            thing,
            relationship,
        } => {
            let owner = find(document, *thing)?;
            let mut lists = owner.lists();
            let list = lists.find(|list| list.relationship().raw() == relationship.as_str());
            Ok(list.map_or_else(Things::default, |list| some(&mut list.things())))
        }
        _ => Err(Refusal::NotUnderstood),
    }
}

pub(super) fn read_thing(world: &World, question: &ReadThing) -> Result<ThingContent, Refusal> {
    let document = opened(world, &question.scene)?.scene.document();
    find(document, question.thing).map(|view| words::content(&view))
}

pub(super) fn copy_things(world: &World, question: &CopyThings) -> Result<CopiedThings, Refusal> {
    let document = opened(world, &question.scene)?.scene.document();
    let text = document.copy(&words::things(&question.things)).into();
    Ok(CopiedThings { text })
}

pub(super) fn list_steps(world: &World, question: &ListSteps) -> Result<Steps, Refusal> {
    let scene = &opened(world, &question.scene)?.scene;
    let all: Vec<_> = scene.steps().collect();
    let newest = all.iter().rev().skip(number(question.from));
    let mut steps = Steps::default();
    let most = number(question.most.min(MOST));
    steps.steps = newest.take(most).map(words::step).collect();
    steps.all = words::count(all.len());
    Ok(steps)
}

fn find(
    document: &Document,
    thing: wrensmith_link::message::ThingNumber,
) -> Result<ThingView<'_>, Refusal> {
    let found = document.thing(words::thing(thing));
    found.ok_or(Refusal::NoSuchThing)
}

fn number(number: u32) -> usize {
    usize::try_from(number).unwrap_or(usize::MAX)
}
