// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A loaded scene for a program that makes the things itself, such as an editor.
//!
//! A game does not need this. It spawns the scene on the ways of Bevy.

use std::any::TypeId;
use std::fmt;
use std::sync::Arc;

use bevy::asset::AssetServer;
use bevy::ecs::entity::Entity;
use bevy::ecs::reflect::AppTypeRegistry;
use bevy::ecs::world::World;
use bevy::reflect::{PartialReflect, TypeRegistry};
use bevy::scene::ScenePatch;

pub use crate::left_out::{LeftOut, Why};

pub use crate::build::is_relationship;
use crate::build::{point, spawn};
use crate::flat::Flat;
use crate::reload::flat_of;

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

    /// Counts the things and their components.
    #[must_use]
    pub fn size(&self) -> usize {
        let things = self.0.things.iter();
        let sizes = things.map(|thing| thing.components.len().saturating_add(1));
        sizes.sum()
    }

    /// Returns what the files say and the scene does not have.
    #[must_use]
    pub fn left_out(&self) -> &[LeftOut] {
        &self.0.left_out
    }

    /// Returns the name of the first thing.
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        self.0.things.first()?.name.as_deref()
    }

    /// Makes everything that is in the first thing, which is `first` here. It gets no component.
    pub fn spawn_inside(&self, world: &mut World, first: Entity) -> Inside {
        let registry = world.resource::<AppTypeRegistry>().clone();
        let registry = registry.read();
        let flat = &*self.0;
        let mut entities = vec![None; flat.things.len()];
        if let Some(place) = entities.first_mut() {
            *place = Some(first);
        }
        let inside = 1..flat.things.len();
        spawn(world, &registry, flat, inside.clone(), &mut entities);
        point(world, &registry, flat, inside, &entities);
        Inside { entities }
    }

    /// Returns the kinds of components that the first thing has.
    pub fn kinds(&self) -> impl Iterator<Item = TypeId> {
        let first = self.0.things.first().into_iter();
        let components = first.flat_map(|thing| &thing.components);
        components.map(|component| component.kind)
    }

    /// Makes a component of the first thing. It can point to what is inside.
    #[must_use]
    pub fn component(
        &self,
        kind: TypeId,
        registry: &TypeRegistry,
        server: &AssetServer,
        inside: &Inside,
    ) -> Option<Box<dyn PartialReflect>> {
        let components = &self.0.things.first()?.components;
        let component = components.iter().find(|component| component.kind == kind)?;
        let find = |at: usize| inside.entities.get(at).copied().flatten();
        let mut told_already = Vec::new();
        self.0
            .make(registry, server, component, &find, &mut told_already)
    }
}
