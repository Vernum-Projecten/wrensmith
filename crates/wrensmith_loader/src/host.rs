// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A loaded scene for a program that makes the things itself, such as an editor.
//!
//! A game does not need this. It spawns the scene on the ways of Bevy. This part belongs to the editor of
//! Wrensmith and can change with every version, so it is not in the documentation.

use std::any::TypeId;
use std::fmt;
use std::path::Path;
use std::sync::Arc;

use bevy::asset::AssetPath;
use bevy::ecs::entity::Entity;
use bevy::ecs::reflect::AppTypeRegistry;
use bevy::ecs::world::World;
use bevy::reflect::{PartialReflect, TypeRegistry};
use bevy::scene::ScenePatch;

use crate::left_out::Notes;
pub use crate::left_out::{LeftOut, Why};
pub use crate::loader::server_of;
pub use crate::place::{Nowhere, forget_old_places, note_written_place, remove_place};
pub use crate::relation::know_relationships;
pub use crate::settings::{Setting, set};
pub use crate::size::{Size, check_depth};

pub use crate::build::is_relationship;
use crate::build::{point, spawn};
use crate::flat::Flat;
use crate::reload::flat_of;
use crate::values::Files;

/// A scene from a file, with the scenes in it.
#[derive(Clone)]
pub struct LoadedScene(Arc<Flat>);

impl fmt::Debug for LoadedScene {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// The things of one use of a scene, without its first one.
#[derive(Debug, Default)]
pub struct Inside {
    entities: Vec<Option<Entity>>,
}

impl Inside {
    /// Returns them, each one before what is in it.
    pub fn iter(&self) -> impl Iterator<Item = Entity> {
        self.entities.iter().skip(1).copied().flatten()
    }
}

impl LoadedScene {
    /// Returns the scene of a file, when it came from [`BsnLoader`](crate::BsnLoader) and Bevy is
    /// done with it.
    #[must_use]
    pub fn of(patch: &ScenePatch) -> Option<Self> {
        let resolved = patch.resolved.as_ref()?;
        flat_of(&resolved.scene).cloned().map(Self)
    }

    /// Counts the things and their components, with their text.
    #[must_use]
    pub fn size(&self) -> Size {
        self.0.size
    }

    /// Returns how many things stand inside each other.
    #[must_use]
    pub fn depth(&self) -> usize {
        self.0.depth
    }

    /// Returns its file and the files of every scene in it, also one that cannot be read.
    pub fn files(&self) -> impl Iterator<Item = &Path> {
        self.0.needs.iter().map(AssetPath::path)
    }

    /// Returns what the files say and the scene does not have.
    #[must_use]
    pub fn left_out(&self) -> &[LeftOut] {
        &self.0.left_out.list
    }

    /// Returns the name of the first thing.
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        self.0.things.first()?.name.as_deref()
    }

    /// Makes everything that is in the first thing, which is `first` here. It gets no component, and
    /// no thing gets one of the kinds in `without`.
    pub fn spawn_inside(&self, world: &mut World, first: Entity, without: &[TypeId]) -> Inside {
        let registry = world.resource::<AppTypeRegistry>().clone();
        let registry = registry.read();
        let flat = &*self.0;
        know_relationships(world, &registry);
        let mut entities = vec![None; flat.things.len()];
        if let Some(place) = entities.first_mut() {
            *place = Some(first);
        }
        let inside = 1..flat.things.len();
        spawn(
            world,
            &registry,
            flat,
            inside.clone(),
            &mut entities,
            without,
        );
        point(world, &registry, flat, inside, &entities, |_, kind| {
            !without.contains(&kind)
        });
        Inside { entities }
    }

    /// Returns the kinds of components that the first thing has.
    pub fn kinds(&self) -> impl Iterator<Item = TypeId> {
        let first = self.0.things.first().into_iter();
        let components = first.flat_map(|thing| &thing.components);
        components.map(|component| component.kind)
    }

    /// Makes a component of the first thing. It can point to what is inside. `files` loads what it names.
    #[must_use]
    pub fn component(
        &self,
        kind: TypeId,
        registry: &TypeRegistry,
        inside: &Inside,
        files: &Files,
    ) -> Option<Box<dyn PartialReflect>> {
        Some(self.make(kind, registry, inside, files)?.0)
    }

    /// Whether a component of the first thing has all that its files say, so that nothing is lost when it is written.
    #[must_use]
    pub fn is_whole(
        &self,
        kind: TypeId,
        registry: &TypeRegistry,
        inside: &Inside,
        files: &Files,
    ) -> bool {
        let made = self.make(kind, registry, inside, files);
        made.is_none_or(|(_, left_out)| left_out.list.is_empty())
    }

    fn make(
        &self,
        kind: TypeId,
        registry: &TypeRegistry,
        inside: &Inside,
        files: &Files,
    ) -> Option<(Box<dyn PartialReflect>, Notes)> {
        let components = &self.0.things.first()?.components;
        let component = components.iter().find(|component| component.kind == kind)?;
        let find = |at: usize| inside.entities.get(at).copied().flatten();
        let mut left_out = Notes::default();
        let made = self
            .0
            .make(registry, component, files, &find, &mut left_out)?;
        Some((made, left_out))
    }
}
