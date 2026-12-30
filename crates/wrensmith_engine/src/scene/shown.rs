// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The things in the world that stand for the scene in the view.

use std::collections::BTreeSet;

use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::reflect::{AppTypeRegistry, ReflectComponent, ReflectResource};
use bevy::ecs::resource::{IsResource, Resource};
use bevy::ecs::system::Query;
use bevy::ecs::world::World;
use bevy::reflect::{TypeRegistration, TypeRegistry};
use jackdaw_bsn::{
    BsnSceneAssets, DocumentOnlyTypes, SceneBsnAst, UnresolvedTypes, load_bsn_document,
};
use tracing::error;
use wrensmith_link::message::{PathInProject, Reason, ReasonCode};

use super::Files;
use super::document::{Document, Part};
use super::problems::{self, Problems};
use crate::trouble::Trouble;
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
    world.resource::<Files>().set_scene(Some(path.clone()));
    let left_out = LeftOut::find(world, &mut document);
    // The reader says nothing about these, because we do.
    world.insert_resource(DocumentOnlyTypes::new(
        left_out.unknown.iter().cloned().collect(),
        std::iter::empty::<String>().collect(),
    ));
    problems::forget_words_of_the_reader();
    let loaded = load_bsn_document(world, document.syntax);
    remove_resources(world, &loaded.entities);
    let roots = loaded
        .entities
        .into_iter()
        .filter(|thing| world.get::<ChildOf>(*thing).is_none())
        .collect();
    world.insert_resource(ShownScene { roots });
    let mut problems = world.resource_mut::<Problems>();
    problems.start_scene();
    for trouble in left_out.explain() {
        problems.add(Some(path.clone()), trouble);
    }
    for words in problems::words_of_the_reader() {
        // It says this for some of them too.
        if left_out
            .no_components
            .iter()
            .any(|name| words.contains(name))
        {
            continue;
        }
        let trouble = Trouble::new(ReasonCode::ValueRefused, words.clone()).with(&words);
        problems.add(Some(path.clone()), trouble);
    }
    match world.run_system_cached(view::first_stand) {
        Ok(stand) => view::look(world, stand),
        Err(error) => error!(%error, "the place of the view is unknown"),
    }
}

/// Removes the things of the scene in the view, and returns its document.
pub(super) fn take(world: &mut World) -> Document {
    world.resource::<Files>().set_scene(None);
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
    no_components: BTreeSet<String>,
    templates: BTreeSet<String>,
    scenes: BTreeSet<String>,
}

impl LeftOut {
    fn find(world: &World, document: &mut Document) -> Self {
        let registry = world.resource::<AppTypeRegistry>().read();
        let mut left_out = Self::default();
        for part in document.parts() {
            let _ = match part {
                Part::Component(name) => match find_type(&registry, &name) {
                    Some(kind) if is_component(kind) => false,
                    Some(_) => left_out.no_components.insert(name),
                    None => left_out.unknown.insert(name),
                },
                Part::Template(name) => left_out.templates.insert(name),
                Part::OtherScene(name) => left_out.scenes.insert(name),
            };
        }
        left_out
    }

    fn explain(&self) -> Vec<Trouble> {
        let unknown = tell_names(ReasonCode::UnknownComponents, &self.unknown, |names| {
            format!(
                "The view leaves these parts out, because the engine does not know them: {names}. \
                 They stay in the file."
            )
        });
        let no_components = tell_names(ReasonCode::NotComponents, &self.no_components, |names| {
            format!(
                "The view leaves these parts out, because they are no components of a thing: \
                 {names}. They stay in the file."
            )
        });
        let templates = tell_names(ReasonCode::Templates, &self.templates, |names| {
            format!(
                "The view leaves out what these templates make: {names}. They stay in the file."
            )
        });
        let scenes = tell_names(ReasonCode::OtherScenes, &self.scenes, |names| {
            format!(
                "The view leaves out what comes from these other scenes: {names}. It stays in the \
                 file."
            )
        });
        [unknown, no_components, templates, scenes]
            .into_iter()
            .flatten()
            .collect()
    }
}

/// Finds a type, or the type that this is a choice of.
fn find_type<'a>(registry: &'a TypeRegistry, name: &str) -> Option<&'a TypeRegistration> {
    let find = |name| registry.get_with_type_path(name);
    find(name).or_else(|| name.rsplit_once("::").and_then(|(owner, _)| find(owner)))
}

/// Whether a thing can have it. Bevy keeps a resource as a component of a thing of its own, and
/// there is only one for the whole game.
fn is_component(kind: &TypeRegistration) -> bool {
    kind.data::<ReflectComponent>().is_some() && kind.data::<ReflectResource>().is_none()
}

/// Takes away the resources that the reader put on things of the scene. Bevy does that only when
/// there is one already, and the engine would go on with the others.
fn remove_resources(world: &mut World, things: &[Entity]) {
    for thing in things {
        if let Ok(mut thing) = world.get_entity_mut(*thing) {
            // This takes the resource with it.
            thing.remove::<IsResource>();
        }
    }
}

fn tell_names(
    code: ReasonCode,
    names: &BTreeSet<String>,
    text: impl FnOnce(&str) -> String,
) -> Option<Trouble> {
    let first: Vec<&str> = names.iter().map(String::as_str).take(MOST_NAMES).collect();
    let more = names.len().saturating_sub(first.len());
    let list = match more {
        _ if first.is_empty() => return None,
        0 => first.join(", "),
        more => format!("{} and {more} more", first.join(", ")),
    };
    let mut reason = first.into_iter().fold(Reason::new(code), Reason::with);
    reason.more = u32::try_from(more).unwrap_or(u32::MAX);
    Some(Trouble::because(reason, text(&list)))
}
