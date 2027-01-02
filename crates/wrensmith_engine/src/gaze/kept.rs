// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Where the view looked in each open scene, so that a change of tabs loses nothing.

use std::collections::HashMap;

use bevy::camera::Projection;
use bevy::ecs::query::With;
use bevy::ecs::resource::Resource;
use bevy::ecs::world::World;
use bevy::transform::components::Transform;
use wrensmith_link::message::{PathInProject, ViewSide};

use super::{Eye, Look, go_at_once, now};
use crate::scene;
use crate::view::{self, Kind, Stand, ViewCamera};

/// Where the view looked in the scenes that are open and not in the view.
#[derive(Debug, Default, Resource)]
pub(crate) struct Kept(HashMap<PathInProject, Place>);

#[derive(Clone, Debug)]
pub(super) struct Place {
    kind: Kind,
    /// The lens of the free look.
    lens: Projection,
    look: Look,
    side: ViewSide,
}

impl Kept {
    /// Forgets a scene that closes.
    pub(crate) fn close(&mut self, scene: &PathInProject) {
        self.0.remove(scene);
    }
}

/// Returns where the view looks, or will soon.
pub(super) fn place_now(world: &mut World) -> Option<Place> {
    let (look, side) = now(world)?;
    let mut cameras = world.query_filtered::<Eye, With<ViewCamera>>();
    let camera = cameras.single(world).ok()?;
    let kind = if camera.is_flat {
        Kind::Flat
    } else {
        Kind::Deep
    };
    let lens = camera.gaze.free.clone();
    Some(Place {
        kind,
        lens,
        look,
        side,
    })
}

impl Place {
    pub(super) fn bring_back(self, world: &mut World) {
        let stand = Stand {
            kind: self.kind,
            place: Transform::default(),
            lens: self.lens,
        };
        view::look(world, stand);
        go_at_once(world, self.look, self.side);
    }
}

/// Keeps where the view looks, before another scene comes into it.
pub(crate) fn keep(world: &mut World) {
    let Some(scene) = scene::in_view(world).cloned() else {
        return;
    };
    if let Some(place) = place_now(world) {
        world.resource_mut::<Kept>().0.insert(scene, place);
    }
}

/// Looks at a scene as before, when it was in the view already.
pub(crate) fn bring_back(world: &mut World, scene: &PathInProject) {
    let kept = world.resource_mut::<Kept>().0.remove(scene);
    if let Some(kept) = kept {
        kept.bring_back(world);
    }
}
