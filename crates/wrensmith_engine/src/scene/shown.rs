// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The things in the world that stand for the scene in the view.

use std::collections::BTreeSet;
use std::sync::Arc;

use bevy::asset::{AssetPath, AssetServer, UntypedAssetId};
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::reflect::{AppTypeRegistry, ReflectComponent, ReflectResource};
use bevy::ecs::resource::{IsResource, Resource};
use bevy::ecs::system::Query;
use bevy::ecs::world::World;
use bevy::reflect::enums::VariantInfo;
use bevy::reflect::{TypeInfo, TypeRegistration, TypeRegistry};
use jackdaw_bsn::{
    BsnSceneAssets, DocumentOnlyTypes, SceneBsnAst, UnresolvedTypes, load_bsn_document,
};
use tracing::error;
use wrensmith_link::message::{PathInProject, Reason, ReasonCode};

use super::Files;
use super::document::{Document, Lost, Part, Values};
use super::files::name_of;
use super::problems::{self, Problems};
use crate::trouble::Trouble;
use crate::view::{self, Stand};

/// The most names in one message to the user.
const MOST_NAMES: usize = 10;

/// The things of the scene in the view that have no parent.
#[derive(Debug, Default, Resource)]
pub(crate) struct ShownScene {
    roots: Vec<Entity>,
    /// These go back into the document, see [`Document`].
    other_relationships: BTreeSet<String>,
    lost: Lost,
}

impl ShownScene {
    pub(crate) fn is_empty(&self) -> bool {
        self.roots.is_empty()
    }

    /// Whether a thing belongs to the scene, also when a model in the scene brought it along.
    pub(crate) fn contains(&self, thing: Entity, parents: &Query<&ChildOf>) -> bool {
        let top = parents.iter_ancestors(thing).last().unwrap_or(thing);
        self.roots.contains(&top)
    }
}

/// Makes the things of a scene, and lets the view look at them.
pub(super) fn show(world: &mut World, path: &PathInProject, mut document: Document) {
    let paths = document.texts();
    let paths = paths
        .iter()
        .filter_map(|text| AssetPath::try_parse(text).ok());
    let paths: Vec<AssetPath<'static>> = paths.map(AssetPath::into_owned).collect();
    let loading = world.resource::<Files>().loading().clone();
    let names = paths.iter().map(|path| name_of(path.path())).collect();
    loading.show(Some(path.clone()), &names);
    let left_out = LeftOut::find(world, &mut document);
    // The reader says nothing about these, because we do.
    world.insert_resource(DocumentOnlyTypes::new(
        left_out.unknown.iter().cloned().collect(),
        std::iter::empty::<String>().collect(),
    ));
    problems::forget_words_of_the_reader();
    let relationships = document.explain_relationships();
    let (other_relationships, lost) = (document.other_relationships, document.lost);
    let loaded = load_bsn_document(world, document.syntax);
    let server = world.resource::<AssetServer>().clone();
    let files: Vec<UntypedAssetId> = paths
        .iter()
        .flat_map(|path| server.get_path_ids(path))
        .collect();
    loading.ask_whether_it_waits(Arc::new(move || {
        files.iter().any(|file| {
            server.load_state(*file).is_loading()
                || server.recursive_dependency_load_state(*file).is_loading()
        })
    }));
    remove_resources(world, &loaded.entities);
    let roots = loaded
        .entities
        .into_iter()
        .filter(|thing| world.get::<ChildOf>(*thing).is_none())
        .collect();
    world.insert_resource(ShownScene {
        roots,
        other_relationships,
        lost,
    });
    let mut problems = world.resource_mut::<Problems>();
    problems.start_scene(path);
    for trouble in left_out.explain().into_iter().chain(relationships) {
        problems.add(Some(path.clone()), trouble);
    }
    for words in problems::words_of_the_reader() {
        if !left_out.are_told_by(&words) {
            problems.add(Some(path.clone()), refused_value(words));
        }
    }
    match world.run_system_cached(view::first_stand) {
        Ok(stand) => view::look(world, stand),
        Err(error) => error!(%error, "the place of the view is unknown"),
    }
}

/// Removes the things of the scene in the view, and returns its document.
pub(super) fn take(world: &mut World) -> Document {
    world
        .resource::<Files>()
        .loading()
        .show(None, &BTreeSet::new());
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
    Document {
        syntax,
        other_relationships: shown.other_relationships,
        lost: shown.lost,
    }
}

/// What stands in the file and is not in the view.
#[derive(Default)]
struct LeftOut {
    unknown: BTreeSet<String>,
    no_components: BTreeSet<String>,
    templates: BTreeSet<String>,
    scenes: BTreeSet<String>,
    /// The values that the reader leaves out without a word.
    misfits: BTreeSet<String>,
}

impl LeftOut {
    fn find(world: &World, document: &mut Document) -> Self {
        let registry = world.resource::<AppTypeRegistry>().read();
        let mut left_out = Self::default();
        for part in document.parts() {
            let _ = match part {
                Part::Component(name, values) => match find_type(&registry, &name) {
                    Some((kind, choice)) if is_component(kind) => {
                        let misfit = find_misfit(kind, choice, &name, &values);
                        left_out.misfits.extend(misfit);
                        false
                    }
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
        let misfits = self.misfits.iter().cloned().map(refused_value);
        [unknown, no_components, templates, scenes]
            .into_iter()
            .flatten()
            .chain(misfits)
            .collect()
    }

    /// Whether the reader says of a part that it is no component, which we say ourselves.
    fn are_told_by(&self, words: &str) -> bool {
        let part = words.strip_prefix("cannot apply '");
        let part = part.and_then(|part| part.split_once("': "));
        let Some((name, "not a reflectable component" | "no ReflectDefault registered")) = part
        else {
            return false;
        };
        let mut left_out = self.no_components.iter();
        // It names the type of a choice without the choice.
        left_out.any(|part| {
            let choice = part.strip_prefix(name);
            choice.is_some_and(|choice| choice.is_empty() || choice.starts_with("::"))
        })
    }
}

fn refused_value(words: String) -> Trouble {
    Trouble::new(ReasonCode::ValueRefused, words.clone()).with(&words)
}

/// Finds a type, or the type that this is a choice of, with the name of the choice.
fn find_type<'a, 'b>(
    registry: &'a TypeRegistry,
    name: &'b str,
) -> Option<(&'a TypeRegistration, Option<&'b str>)> {
    let find = |name| registry.get_with_type_path(name);
    let choice = || {
        let (owner, choice) = name.rsplit_once("::")?;
        Some((find(owner)?, Some(choice)))
    };
    find(name).map(|kind| (kind, None)).or_else(choice)
}

/// Finds values that cannot belong to a component, and about which the reader says nothing.
fn find_misfit(
    kind: &TypeRegistration,
    choice: Option<&str>,
    name: &str,
    values: &Values,
) -> Option<String> {
    let owner = kind.type_info().type_path();
    let Some(choice) = choice else {
        let has_names = matches!(kind.type_info(), TypeInfo::Struct(_));
        return (!has_names && matches!(values, Values::Named(_)))
            .then(|| format!("cannot apply '{name}': it has no values with names"));
    };
    let TypeInfo::Enum(choices) = kind.type_info() else {
        return Some(format!("cannot apply '{name}': '{owner}' has no choices"));
    };
    // The reader names a choice that is not there, but not when it has values with names.
    let (Values::Named(names), choice) = (values, choices.variant(choice)) else {
        return None;
    };
    let Some(VariantInfo::Struct(fields)) = choice else {
        return Some(format!("cannot apply '{name}': no such choice with names"));
    };
    let wrong = names.iter().find(|name| fields.field(name).is_none())?;
    Some(format!("unknown field '{wrong}' on '{name}'"))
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

pub(super) fn tell_names(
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
