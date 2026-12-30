// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The things in the world that stand for the scene in the view.

use std::collections::BTreeSet;

use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::reflect::AppTypeRegistry;
use bevy::ecs::resource::Resource;
use bevy::ecs::system::Query;
use bevy::ecs::world::World;
use bevy::reflect::TypeRegistry;
use jackdaw_bsn::{
    BsnSceneAssets, DocumentOnlyTypes, SceneBsnAst, UnresolvedTypes, load_bsn_document,
};
use tracing::error;
use wrensmith_link::message::PathInProject;

use super::document::{Document, Part};
use super::problems::{self, Problems};
use crate::view::{self, Stand};

/// The most names in one message to the user.
const MOST_NAMES: usize = 10;

/// The things of the scene in the view that have no parent.
#[derive(Debug, Default, Resource)]
pub(crate) struct ShownScene {
    roots: Vec<Entity>,
}

impl ShownScene {
    /// Whether a thing belongs to the scene, also when a model in the scene brought it along.
    pub(crate) fn contains(&self, thing: Entity, parents: &Query<&ChildOf>) -> bool {
        let top = parents.iter_ancestors(thing).last().unwrap_or(thing);
        self.roots.contains(&top)
    }
}

/// Makes the things of a scene, and lets the view look at them.
pub(super) fn show(world: &mut World, path: &PathInProject, mut document: Document) {
    let left_out = LeftOut::find(world, &mut document);
    // The reader says nothing about these, because we do.
    world.insert_resource(DocumentOnlyTypes::new(
        left_out.unknown.iter().cloned().collect(),
        std::iter::empty::<String>().collect(),
    ));
    problems::forget_words_of_the_reader();
    let loaded = load_bsn_document(world, document.syntax);
    let roots = loaded
        .entities
        .into_iter()
        .filter(|thing| world.get::<ChildOf>(*thing).is_none())
        .collect();
    world.insert_resource(ShownScene { roots });
    let mut problems = world.resource_mut::<Problems>();
    problems.start_scene();
    for text in left_out.explain() {
        problems.add(Some(path.clone()), &text);
    }
    for words in problems::words_of_the_reader() {
        problems.add(Some(path.clone()), &words);
    }
    match world.run_system_cached(view::first_stand) {
        Ok(stand) => view::look(world, stand),
        Err(error) => error!(%error, "the place of the view is unknown"),
    }
}

/// Removes the things of the scene in the view, and returns its document.
pub(super) fn take(world: &mut World) -> Document {
    let shown = std::mem::take(&mut *world.resource_mut::<ShownScene>());
    for root in shown.roots {
        // Something in the scene may have removed it already.
        if let Ok(root) = world.get_entity_mut(root) {
            root.despawn();
        }
    }
    let mut syntax = std::mem::take(&mut *world.resource_mut::<SceneBsnAst>());
    syntax.clear_links();
    // These hold on to materials and other parts that stand in the scene itself.
    world.insert_resource(BsnSceneAssets::default());
    world.insert_resource(UnresolvedTypes::default());
    view::look(world, Stand::default());
    Document { syntax }
}

/// What stands in the file and is not in the view.
#[derive(Default)]
struct LeftOut {
    unknown: BTreeSet<String>,
    templates: BTreeSet<String>,
    scenes: BTreeSet<String>,
}

impl LeftOut {
    fn find(world: &World, document: &mut Document) -> Self {
        let registry = world.resource::<AppTypeRegistry>().read();
        let mut left_out = Self::default();
        for part in document.parts() {
            let _ = match part {
                Part::Component(name) if is_known(&registry, &name) => false,
                Part::Component(name) => left_out.unknown.insert(name),
                Part::Template(name) => left_out.templates.insert(name),
                Part::OtherScene(name) => left_out.scenes.insert(name),
            };
        }
        left_out
    }

    fn explain(&self) -> Vec<String> {
        let mut texts = Vec::new();
        if let Some(names) = list(&self.unknown) {
            texts.push(format!(
                "The view leaves these parts out, because the engine does not know them: {names}. \
                 They stay in the file.",
            ));
        }
        if let Some(names) = list(&self.templates) {
            texts.push(format!(
                "The view leaves out what these templates make: {names}. They stay in the file.",
            ));
        }
        if let Some(names) = list(&self.scenes) {
            texts.push(format!(
                "The view leaves out what comes from these other scenes: {names}. It stays in the \
                 file.",
            ));
        }
        texts
    }
}

/// Whether the engine has this type, or the type that this is a choice of.
fn is_known(registry: &TypeRegistry, name: &str) -> bool {
    let is_type = |name| registry.get_with_type_path(name).is_some();
    is_type(name)
        || name
            .rsplit_once("::")
            .is_some_and(|(owner, _)| is_type(owner))
}

fn list(names: &BTreeSet<String>) -> Option<String> {
    let first: Vec<&str> = names.iter().map(String::as_str).take(MOST_NAMES).collect();
    let more = names.len().saturating_sub(first.len());
    match more {
        _ if first.is_empty() => None,
        0 => Some(first.join(", ")),
        more => Some(format!("{} and {more} more", first.join(", "))),
    }
}
