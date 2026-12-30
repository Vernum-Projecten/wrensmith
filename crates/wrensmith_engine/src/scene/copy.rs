// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The copy of the scene that the app holds. It has no list of undo, and only follows.

use bevy::ecs::change_detection::Mut;
use bevy::ecs::resource::Resource;
use bevy::ecs::world::World;
use tracing::warn;
use wrensmith_link::message::{
    ChangeShown, CompleteValues, CompletedValues, Done, Loaded, PathInProject, Refusal, SceneText,
    ShowScene, ValueInside,
};
use wrensmith_scene::{Document, FieldPath, Handover, Types as _};

use super::types::KnownTypes;
use super::{Files, ShownScene, shown};
use crate::pace::Redraw;

/// The most values that one question may have.
const MOST_VALUES: usize = 10_000;

/// The scene in the view, when the app holds it.
#[derive(Debug, Default, Resource)]
pub(crate) struct SceneCopy {
    now: Option<Following>,
    /// The pieces of the next one, until the last is here.
    pieces: Vec<Handover>,
}

#[derive(Debug)]
struct Following {
    path: PathInProject,
    /// Nothing after a change that did not fit. Then only a whole scene helps.
    version: Option<u64>,
    document: Document,
}

/// Takes a piece of a scene, and shows it when it is the last one.
pub(crate) fn show(world: &mut World, question: ShowScene) -> Result<Loaded, Refusal> {
    let mut copy = world.resource_mut::<SceneCopy>();
    copy.pieces
        .push(Handover::from_bytes(question.piece.into_bytes()));
    if question.more > 0 {
        return Ok(Loaded::default());
    }
    let pieces = std::mem::take(&mut copy.pieces);
    let path = question.scene;
    let loading = world.resource::<Files>().loading().clone();
    let document = loading.read_scene(&path, || Document::copy_of(&pieces));
    let document = document.map_err(|_broken| {
        warn!("a scene from the app does not fit together");
        Refusal::NotUnderstood
    })?;
    hide(world);
    shown::show(world, &path, &document);
    world.resource_mut::<SceneCopy>().now = Some(Following {
        path,
        version: Some(question.version),
        document,
    });
    world.resource_mut::<Redraw>().ask();
    Ok(Loaded::new(world.resource::<ShownScene>().is_empty()))
}

/// Brings the copy and the view to the next version.
pub(crate) fn change(world: &mut World, question: ChangeShown) -> Result<Done, Refusal> {
    world.resource_scope(|world, mut copy: Mut<SceneCopy>| {
        let now = copy.now.as_mut();
        let now = now.filter(|now| now.path == question.scene);
        let now = now.filter(|now| now.version == Some(question.from));
        let now = now.ok_or(Refusal::OtherVersion)?;
        let change = Handover::from_bytes(question.change.into_bytes());
        let changes = now.document.follow(&change).map_err(|_broken| {
            // The picture stays until the whole scene is here again.
            now.version = None;
            warn!("a change from the app does not fit the scene in the view");
            Refusal::OtherVersion
        })?;
        now.version = Some(question.to);
        if !changes.is_empty() {
            shown::follow(world, &now.path, &now.document, &changes);
            world.resource_mut::<Redraw>().ask();
        }
        Ok(Done::new())
    })
}

/// Empties the view. Returns whether a copy was in it.
pub(crate) fn hide(world: &mut World) -> bool {
    let mut copy = world.resource_mut::<SceneCopy>();
    copy.pieces.clear();
    let was_shown = copy.now.take().is_some();
    if was_shown {
        shown::take(world);
        world.resource_mut::<Redraw>().ask();
    }
    was_shown
}

/// Writes values whole, with what the types of Bevy and of the game know.
pub(crate) fn complete(world: &World, question: &CompleteValues) -> CompletedValues {
    let types = KnownTypes::of(world);
    let values = question.values.iter().take(MOST_VALUES);
    let mut completed = CompletedValues::default();
    completed.values = values.map(|value| complete_one(&types, value)).collect();
    completed
}

fn complete_one(types: &KnownTypes, value: &ValueInside) -> Option<SceneText> {
    let field: FieldPath = value.field.as_str().parse().ok()?;
    let outer = usize::try_from(value.outer).ok()?;
    let (way, inside) = field.steps().split_at_checked(outer)?;
    let parts: Vec<&str> = value.parts.iter().map(SceneText::as_str).collect();
    let whole = types.whole_value(&parts, way, inside, value.value.as_str())?;
    Some(whole.into())
}
