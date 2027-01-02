// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a person hid or locked while they work. The scene says nothing of it, and players see everything.

use std::collections::{HashMap, HashSet};

use bevy::app::{App, PostUpdate};
use bevy::camera::visibility::{InheritedVisibility, Visibility, VisibilitySystems};
use bevy::ecs::change_detection::{DetectChangesMut as _, Res, ResMut};
use bevy::ecs::entity::{Entity, EntityHashSet};
use bevy::ecs::hierarchy::Children;
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::IntoScheduleConfigs as _;
use bevy::ecs::system::Query;
use wrensmith_link::message::{HideAndLock, PathInProject, ThingNumber};
use wrensmith_scene::ThingId;

use crate::pace::Redraw;
use crate::scene::{SceneCopy, ShownScene};

/// The things that were named in one scene. Some can be gone, and undo brings those back.
#[derive(Debug, Default)]
struct Named {
    hidden: HashSet<ThingId>,
    locked: HashSet<ThingId>,
}

/// What is hidden or locked, with everything inside it.
#[derive(Debug, Default, Resource)]
pub(crate) struct HiddenOrLocked {
    scenes: HashMap<PathInProject, Named>,
    hidden: EntityHashSet,
    locked: EntityHashSet,
}

impl HiddenOrLocked {
    /// Takes over what the app says about a scene. It can come before the scene does.
    pub(crate) fn set(&mut self, question: HideAndLock) {
        let things = |numbers: Vec<ThingNumber>| {
            let things = numbers.into_iter();
            things
                .map(|thing| ThingId::from_number(thing.0))
                .collect::<HashSet<_>>()
        };
        let named = Named {
            hidden: things(question.hidden),
            locked: things(question.locked),
        };
        if named.hidden.is_empty() && named.locked.is_empty() {
            self.scenes.remove(&question.scene);
        } else {
            self.scenes.insert(question.scene, named);
        }
    }

    pub(crate) fn close(&mut self, scene: &PathInProject) {
        self.scenes.remove(scene);
    }

    /// Whether there is something to forget about a scene.
    pub(crate) fn knows(&self, scene: &PathInProject) -> bool {
        self.scenes.contains_key(scene)
    }

    pub(crate) fn forget_all(&mut self) {
        self.scenes.clear();
    }

    pub(crate) fn is_hidden(&self, entity: Entity) -> bool {
        self.hidden.contains(&entity)
    }

    pub(crate) fn is_locked(&self, entity: Entity) -> bool {
        self.locked.contains(&entity)
    }

    /// Whether the mouse leaves it alone.
    pub(crate) fn has(&self, entity: Entity) -> bool {
        self.is_hidden(entity) || self.is_locked(entity)
    }
}

pub(super) fn add_to(app: &mut App) {
    app.add_systems(
        PostUpdate,
        (
            find.before(VisibilitySystems::VisibilityPropagate),
            hide.after(VisibilitySystems::VisibilityPropagate)
                .before(VisibilitySystems::CheckVisibility),
        ),
    );
}

/// Finds everything that is hidden or locked now, and lets Bevy work out again whether the rest shows.
fn find(
    mut apart: ResMut<HiddenOrLocked>,
    copy: Res<SceneCopy>,
    shown: Res<ShownScene>,
    children: Query<&Children>,
    mut visible: Query<&mut Visibility>,
    mut redraw: ResMut<Redraw>,
) {
    let named = copy.shown().and_then(|scene| apart.scenes.get(scene));
    if named.is_none() && apart.hidden.is_empty() && apart.locked.is_empty() {
        return;
    }
    let all = |things: &HashSet<ThingId>| -> EntityHashSet {
        let things = things.iter().filter_map(|thing| shown.entity_of(*thing));
        things
            .flat_map(|thing| std::iter::once(thing).chain(children.iter_descendants(thing)))
            .collect()
    };
    let (hidden, locked) = named.map_or_else(Default::default, |named| {
        (all(&named.hidden), all(&named.locked))
    });
    if hidden == apart.hidden && locked == apart.locked {
        return;
    }
    for entity in apart.hidden.difference(&hidden) {
        if let Ok(mut visible) = visible.get_mut(*entity) {
            visible.set_changed();
        }
    }
    (apart.hidden, apart.locked) = (hidden, locked);
    redraw.ask();
}

/// Hides them for Bevy, without a change of what the scene says about that.
fn hide(apart: Res<HiddenOrLocked>, mut visible: Query<&mut InheritedVisibility>) {
    for entity in &apart.hidden {
        if let Ok(mut visible) = visible.get_mut(*entity) {
            visible.set_if_neq(InheritedVisibility::HIDDEN);
        }
    }
}
