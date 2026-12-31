// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The things whose shape is still read from a file.

use bevy::asset::{AssetServer, UntypedAssetId};
use bevy::ecs::change_detection::Res;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::Children;
use bevy::ecs::system::{Query, SystemParam};
use bevy::mesh::{Mesh2d, Mesh3d};
use bevy::sprite::Sprite;
use bevy::world_serialization::{WorldAssetRoot, WorldInstance, WorldInstanceSpawner};

type Shape = (
    Option<&'static Mesh3d>,
    Option<&'static Mesh2d>,
    Option<&'static Sprite>,
    Option<&'static WorldAssetRoot>,
    Option<&'static WorldInstance>,
);

type ShapeOf<'a> = (
    Option<&'a Mesh3d>,
    Option<&'a Mesh2d>,
    Option<&'a Sprite>,
    Option<&'a WorldAssetRoot>,
    Option<&'a WorldInstance>,
);

/// What gives a thing its shape, and whether it is there.
#[derive(SystemParam)]
pub(crate) struct Coming<'w, 's> {
    server: Res<'w, AssetServer>,
    models: Res<'w, WorldInstanceSpawner>,
    children: Query<'w, 's, &'static Children>,
    shapes: Query<'w, 's, Shape>,
}

impl Coming<'_, '_> {
    /// Whether something gets a shape soon, itself or inside it. A file that failed brings none.
    pub(crate) fn contains(&self, entity: Entity) -> bool {
        let inside = self.children.iter_descendants(entity);
        std::iter::once(entity)
            .chain(inside)
            .any(|part| self.shapes.get(part).is_ok_and(|shape| self.comes(shape)))
    }

    /// Whether anything in the world gets a shape soon.
    pub(crate) fn has_any(&self) -> bool {
        self.shapes.iter().any(|shape| self.comes(shape))
    }

    fn comes(&self, (deep, flat, sprite, model, instance): ShapeOf<'_>) -> bool {
        let files = [
            deep.map(|mesh| mesh.0.id().untyped()),
            flat.map(|mesh| mesh.0.id().untyped()),
            sprite.map(|sprite| sprite.image.id().untyped()),
            model.map(|model| model.0.id().untyped()),
        ];
        files.into_iter().flatten().any(|file| self.is_read(file))
            || model.is_some_and(|model| self.is_made(model, instance))
    }

    fn is_read(&self, file: UntypedAssetId) -> bool {
        self.server.load_state(file).is_loading()
    }

    /// Whether a model was read, and Bevy makes its parts in one of the next rounds.
    fn is_made(&self, model: &WorldAssetRoot, instance: Option<&WorldInstance>) -> bool {
        self.server.load_state(&model.0).is_loaded()
            && instance.is_none_or(|instance| !self.models.instance_is_ready(**instance))
    }
}
