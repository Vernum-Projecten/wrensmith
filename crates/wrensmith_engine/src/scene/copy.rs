// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The copy of the scene that the app holds. It has no list of undo, and only follows.

use std::sync::OnceLock;

use bevy::ecs::change_detection::Mut;
use bevy::ecs::resource::Resource;
use bevy::ecs::world::World;
use tracing::warn;
use wrensmith_link::message::{
    ChangeShown, CompleteValues, CompletedValues, Done, Loaded, PathInProject, ReadValues, Refusal,
    SceneText, ShowScene, ThingValues, ValueInside,
};
use wrensmith_scene::{Document, Handover, MissingValue, ThingId, Types as _, is_known};

use super::types::KnownTypes;
use super::{Files, ShownScene, shown};
use crate::gaze::{self, Kept};
use crate::pace::Redraw;
use crate::select::{HiddenOrLocked, Selected};
use crate::tools;

/// The most values that one question may have.
const MOST_VALUES: usize = 10_000;

/// The scene in the view. The app holds it and all the others.
#[derive(Debug, Default, Resource)]
pub(crate) struct SceneCopy {
    now: Option<Following>,
    /// The next one, until its last piece is here.
    coming: Option<Coming>,
}

/// A scene of which some pieces are here.
#[derive(Debug)]
struct Coming {
    path: PathInProject,
    version: u64,
    more: u32,
    pieces: Vec<Handover>,
}

impl Coming {
    /// Whether a piece is the next one of this scene. The app can fail to send one.
    fn goes_on_with(&self, piece: &ShowScene) -> bool {
        self.path == piece.scene
            && self.version == piece.version
            && u32::try_from(self.pieces.len()) == Ok(piece.at)
            && self.more.checked_sub(1) == Some(piece.more)
    }
}

#[derive(Debug)]
struct Following {
    path: PathInProject,
    /// Nothing after a change that did not fit. Then only a whole scene helps.
    version: Option<u64>,
    document: Document,
    /// Whether nothing in this version is from the game, from an add-on or from another scene, once somebody asked.
    has_only_bevy: OnceLock<bool>,
}

impl SceneCopy {
    /// Returns the scene in the view.
    pub(crate) fn shown(&self) -> Option<&PathInProject> {
        self.now.as_ref().map(|now| &now.path)
    }
}

/// Returns the scene in the view.
pub(crate) fn in_view(world: &World) -> Option<&PathInProject> {
    world.resource::<SceneCopy>().shown()
}

/// Finds a scene for a question about it.
pub(crate) fn document_of<'w>(
    world: &'w World,
    scene: &PathInProject,
) -> Result<&'w Document, Refusal> {
    let now = world.resource::<SceneCopy>().now.as_ref();
    // The app has the others, and only the one in front is here.
    let now = now.filter(|now| now.path == *scene);
    now.map(|now| &now.document).ok_or(Refusal::NotInView)
}

/// Whether nothing in the scene in the view is from the game, from an add-on or from another scene.
///
/// Somebody asks for each picture, and looking through a large scene takes long.
pub(crate) fn has_only_bevy(world: &World) -> bool {
    let now = world.resource::<SceneCopy>().now.as_ref();
    now.is_some_and(|now| {
        *now.has_only_bevy.get_or_init(|| {
            let things = now.document.all_things().into_iter();
            let mut things = things.filter_map(|thing| now.document.thing(thing));
            things.all(|thing| thing.parts().all(|part| is_known(part.key().raw())))
        })
    })
}

/// Whether the scene in the view is a copy of the one in the app, in this version.
pub(crate) fn has_version(world: &World, scene: &PathInProject, version: u64) -> bool {
    let now = world.resource::<SceneCopy>().now.as_ref();
    now.is_some_and(|now| now.path == *scene && now.version == Some(version))
}

/// Puts things and what they are in on the places that the scene has. A drag or a system of a game can have moved
/// them in the picture.
pub(crate) fn put_back(world: &mut World, scene: &PathInProject, things: &[ThingId]) {
    world.resource_scope(|world, copy: Mut<SceneCopy>| {
        let now = copy.now.as_ref().filter(|now| now.path == *scene);
        if let Some(now) = now {
            shown::stand_again(world, &now.path, &now.document, things);
            world.resource_mut::<Redraw>().ask();
        }
    });
}

/// Makes some things of the scene in the view again, because a file that they need was read.
pub(super) fn make_again(world: &mut World, things: &[ThingId]) {
    world.resource_scope(|world, copy: Mut<SceneCopy>| {
        if let Some(now) = &copy.now {
            shown::make_again(world, &now.path, &now.document, things);
            world.resource_mut::<Redraw>().ask();
        }
    });
}

/// Tells anew what is not in the view.
pub(super) fn tell_again(world: &mut World) {
    world.resource_scope(|world, copy: Mut<SceneCopy>| {
        if let Some(now) = &copy.now {
            shown::tell_again(world, &now.path, &now.document);
        }
    });
}

/// Takes a piece of a scene, and shows it when it is the last one. After a piece that is missing, the app has to
/// begin anew.
pub(crate) fn show(world: &mut World, question: ShowScene) -> Result<Loaded, Refusal> {
    let mut copy = world.resource_mut::<SceneCopy>();
    let mut coming = if question.at == 0 {
        Coming {
            path: question.scene.clone(),
            version: question.version,
            more: question.more,
            pieces: Vec::new(),
        }
    } else {
        let coming = copy.coming.take();
        let coming = coming.filter(|coming| coming.goes_on_with(&question));
        coming.ok_or(Refusal::OtherVersion)?
    };
    let piece = Handover::from_bytes(question.piece.into_bytes());
    coming.pieces.push(piece);
    coming.more = question.more;
    if question.more > 0 {
        copy.coming = Some(coming);
        return Ok(Loaded::default());
    }
    copy.coming = None;
    let pieces = coming.pieces;
    let path = question.scene;
    let loading = world.resource::<Files>().loading().clone();
    let document = loading.read_scene(&path, || Document::copy_of(&pieces));
    let document = document.map_err(|_broken| {
        warn!("a scene from the app does not fit together");
        Refusal::NotUnderstood
    })?;
    tools::let_go(world);
    gaze::leave(world);
    gaze::keep(world);
    hide(world);
    // Things can have gone while another scene was in front.
    let mut selected = world.resource_mut::<Selected>();
    selected.keep_those_in(&path, &document);
    shown::show(world, &path, &document);
    gaze::bring_back(world, &path);
    world.resource_mut::<SceneCopy>().now = Some(Following {
        path,
        version: Some(question.version),
        document,
        has_only_bevy: OnceLock::new(),
    });
    world.resource_mut::<Redraw>().ask();
    Ok(Loaded::new(world.resource::<ShownScene>().is_empty()))
}

/// Brings the copy and the view to the next version.
pub(crate) fn change(world: &mut World, question: ChangeShown) -> Result<Done, Refusal> {
    if !has_version(world, &question.scene, question.from) {
        return Err(Refusal::OtherVersion);
    }
    world.resource_scope(|world, mut copy: Mut<SceneCopy>| {
        let now = copy.now.as_mut().ok_or(Refusal::OtherVersion)?;
        let change = Handover::from_bytes(question.change.into_bytes());
        let changes = now.document.follow(&change).map_err(|_broken| {
            // The picture stays until the whole scene is here again.
            now.version = None;
            warn!("a change from the app does not fit the scene in the view");
            Refusal::OtherVersion
        })?;
        now.version = Some(question.to);
        now.has_only_bevy = OnceLock::new();
        if !changes.removed.is_empty() {
            let mut selected = world.resource_mut::<Selected>();
            selected.forget(&now.path, &changes.removed);
        }
        if !changes.is_empty() {
            shown::follow(world, &now.path, &now.document, &changes);
            world.resource_mut::<Redraw>().ask();
        }
        Ok(Done::new())
    })
}

/// Reads every value of a thing in the view.
pub(crate) fn read_values(
    world: &mut World,
    question: &ReadValues,
) -> Result<ThingValues, Refusal> {
    if !has_version(world, &question.scene, question.version) {
        return Err(Refusal::OtherVersion);
    }
    shown::look(world, |world, copy: &SceneCopy| {
        let document = copy.now.as_ref().map(|now| &now.document);
        let thing = ThingId::from_number(question.thing.0);
        let values = document.and_then(|document| shown::values_of(world, document, thing));
        values.ok_or(Refusal::NoSuchThing)
    })
}

/// Forgets a scene that closed.
pub(crate) fn forget(world: &mut World, scene: &PathInProject) {
    if world.resource::<SceneCopy>().shown() == Some(scene) {
        tools::let_go(world);
        gaze::leave(world);
        hide(world);
    }
    let mut selected = world.resource_mut::<Selected>();
    // Who draws what is selected looks at every change of it.
    if selected.knows(scene) {
        selected.close(scene);
    }
    let mut apart = world.resource_mut::<HiddenOrLocked>();
    if apart.knows(scene) {
        apart.close(scene);
    }
    world.resource_mut::<Kept>().close(scene);
}

/// Forgets every scene, because their project closed.
pub(crate) fn forget_all(world: &mut World) {
    tools::let_go(world);
    gaze::leave(world);
    hide(world);
    *world.resource_mut::<Selected>() = Selected::default();
    world.resource_mut::<HiddenOrLocked>().forget_all();
    *world.resource_mut::<Kept>() = Kept::default();
}

/// Empties the view.
fn hide(world: &mut World) {
    let mut copy = world.resource_mut::<SceneCopy>();
    copy.coming = None;
    let was_shown = copy.now.take().is_some();
    if was_shown {
        shown::take(world);
        world.resource_mut::<Redraw>().ask();
    }
}

/// Writes values as a file needs them, with what the types of Bevy and of the game know.
pub(crate) fn complete(world: &World, question: &CompleteValues) -> CompletedValues {
    let types = KnownTypes::of(world, question.scene.as_ref());
    let values = question.values.iter().take(MOST_VALUES);
    let mut completed = CompletedValues::default();
    completed.values = values.map(|value| complete_one(&types, value)).collect();
    completed
}

fn complete_one(types: &KnownTypes<'_>, value: &ValueInside) -> Option<SceneText> {
    let parts = value.parts.iter().map(|part| part.as_str().to_owned());
    let missing = MissingValue {
        thing: value.thing.map(|thing| ThingId::from_number(thing.0)),
        part: value.part.as_str().to_owned(),
        parts: parts.collect(),
        field: value.field.as_str().parse().ok()?,
        outer: usize::try_from(value.outer).ok()?,
        value: value.value.as_ref().map(|it| it.as_str().to_owned()),
    };
    Some(types.whole_value(&missing)?.into())
}
