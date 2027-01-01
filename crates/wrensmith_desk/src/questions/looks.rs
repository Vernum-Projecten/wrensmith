// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Looks into the scenes that are open. All of it works with memory.

use wrensmith_link::message::{
    CopiedThings, CopyThings, ListSteps, ListThings, PathInProject, ReadThing, ReadTree, Refusal,
    SceneState, Steps, ThingContent, ThingHolder, ThingInTree, ThingNumber, Things,
};
use wrensmith_scene::{Document, ThingView};

use super::words;
use crate::open::{Opened, Scenes};

/// The most things or steps in one answer.
const MOST: u32 = 1000;

fn opened<'s>(scenes: &'s Scenes, path: &PathInProject) -> Result<&'s Opened, Refusal> {
    scenes.get(path).ok_or(Refusal::SceneNotOpen)
}

pub(super) fn state(scenes: &Scenes, path: &PathInProject) -> Result<SceneState, Refusal> {
    opened(scenes, path).map(Opened::state)
}

pub(super) fn list_things(scenes: &Scenes, question: &ListThings) -> Result<Things, Refusal> {
    let document = opened(scenes, &question.scene)?.scene.document();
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

/// `shown` is the scene in front, with the version that the engine gets.
pub(super) fn read_thing(
    scenes: &Scenes,
    shown: Option<(&PathInProject, u64)>,
    question: &ReadThing,
) -> Result<ThingContent, Refusal> {
    let document = opened(scenes, &question.scene)?.scene.document();
    let version = shown.and_then(|(shown, version)| (*shown == question.scene).then_some(version));
    find(document, question.thing).map(|view| words::content(&view, version))
}

pub(super) fn read_tree(scenes: &Scenes, question: &ReadTree) -> Result<Vec<ThingInTree>, Refusal> {
    let document = opened(scenes, &question.scene)?.scene.document();
    let mut tree = Vec::new();
    // Without a call in a call, because a file can have its things very deep.
    let mut waiting: Vec<_> = document.things().map(|view| (0, view)).collect();
    waiting.reverse();
    while let Some((depth, view)) = waiting.pop() {
        let info = words::info(&view);
        tree.push(ThingInTree { depth, info });
        let first = waiting.len();
        for list in view.lists() {
            let inside = list.things().map(|view| (depth.saturating_add(1), view));
            waiting.extend(inside);
        }
        if let Some(inside) = waiting.get_mut(first..) {
            inside.reverse();
        }
    }
    Ok(tree)
}

pub(super) fn copy_things(scenes: &Scenes, question: &CopyThings) -> Result<CopiedThings, Refusal> {
    let document = opened(scenes, &question.scene)?.scene.document();
    let text = document.copy(&words::things(&question.things)).into();
    Ok(CopiedThings { text })
}

pub(super) fn list_steps(scenes: &Scenes, question: &ListSteps) -> Result<Steps, Refusal> {
    let scene = &opened(scenes, &question.scene)?.scene;
    let all: Vec<_> = scene.steps().collect();
    let newest = all.iter().rev().skip(number(question.from));
    let mut steps = Steps::default();
    let most = number(question.most.min(MOST));
    steps.steps = newest.take(most).map(words::step).collect();
    steps.all = words::count(all.len());
    Ok(steps)
}

fn find(document: &Document, thing: ThingNumber) -> Result<ThingView<'_>, Refusal> {
    let found = document.thing(words::thing(thing));
    found.ok_or(Refusal::NoSuchThing)
}

fn number(number: u32) -> usize {
    usize::try_from(number).unwrap_or(usize::MAX)
}
