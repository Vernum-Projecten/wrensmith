// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Every value of a thing, for the inspector.
//!
//! What the scene says comes from the scene, because a system of a game can have changed it in the world.
//! Only what the scene does not say comes from the world.

use std::any::TypeId;
use std::collections::{BTreeSet, HashSet};

use bevy::camera::Camera;
use bevy::camera::visibility::RenderLayers;
use bevy::ecs::change_detection::DetectChangesMut as _;
use bevy::ecs::component::{ComponentId, Components, Mutable};
use bevy::ecs::entity::Entity;
use bevy::ecs::reflect::{AppTypeRegistry, ReflectComponent};
use bevy::ecs::resource::Resource;
use bevy::ecs::world::World;
use bevy::light::gizmos::ShowLightGizmo;
use bevy::reflect::{PartialReflect, TypeInfo, TypeRegistration, TypeRegistry};
use bevy::transform::components::Transform;
use wrensmith_link::message::{
    LeftOutPart, PartFrom, PartNow, SceneText, ThingNumber, ThingValues, WhyLeftOut,
};
use wrensmith_loader::host::know_relationships;
use wrensmith_loader::values::{Files, is_part_of_a_thing};
use wrensmith_scene::{Document, ThingId};

use super::ShownScene;
use super::build::{Builder, Wanted, is_name, is_relationship};
use super::left_out::LeftOut;
use crate::scene::source::Loader;
use crate::select::Outlined;
use crate::show::IsOnInGame;
use crate::values::Teller;

/// The crates whose components the engine puts on things for itself.
const OURS: [&str; 2] = ["wrensmith_engine::", "wrensmith_loader::"];

/// Returns the values of a thing, when the scene has it.
pub(in crate::scene) fn values_of(
    world: &mut World,
    document: &Document,
    thing: ThingId,
) -> Option<ThingValues> {
    let view = document.thing(thing)?;
    let registry = world.resource::<AppTypeRegistry>().clone();
    let registry = registry.read();
    know_relationships(world, &registry);
    let files = Loader::of(world).now().only_names();
    look(world, |world, shown: &ShownScene| {
        let number = |entity: Entity| {
            let thing = shown.entities.get(&entity)?;
            Some(ThingNumber(thing.number()))
        };
        let mut teller = Teller::new(&registry, &files, &number);
        let mut builder = Builder::new(&registry, &files, document);
        let mut values = ThingValues::default();
        let (mut of_scene, mut in_file) = (HashSet::new(), Vec::new());
        for (kind, parts) in builder.components(world, shown, &view, Wanted::All) {
            let value = builder.value(shown, thing, kind, &parts, &mut Vec::new());
            let Some(value) = value else {
                continue;
            };
            of_scene.insert(kind.type_id());
            if !parts.is_empty() {
                in_file.push((values.parts.len(), kind));
            }
            values.parts.push(PartNow {
                name: kind.type_info().type_path().into(),
                without_file: None,
                from: if parts.is_empty() {
                    PartFrom::OtherScene
                } else {
                    PartFrom::File
                },
                value: teller.tell(&*value),
            });
        }
        let others = others(world, &registry, shown, thing, &of_scene);
        let world: &World = world;
        for (at, kind) in in_file {
            if let Some(part) = values.parts.get_mut(at) {
                part.without_file = also_from(world, &registry, shown, thing, kind, &of_scene);
            }
        }
        for (kind, from) in others {
            if let Some(value) = value_in_world(world, shown, thing, kind) {
                values.parts.push(PartNow {
                    name: kind.type_info().type_path().into(),
                    without_file: None,
                    from,
                    value: teller.tell(value.get()),
                });
            }
        }
        (values.left_out, values.misfits) = left_out(builder.left_out);
        Some(values)
    })
}

/// Lends a resource to something that only reads it and needs the world too. With `resource_scope` it would count
/// as changed, and the view would draw again.
pub(in crate::scene) fn look<R: Resource<Mutability = Mutable> + Default, T>(
    world: &mut World,
    work: impl FnOnce(&mut World, &R) -> T,
) -> T {
    let mut there = world.resource_mut::<R>();
    let lent = std::mem::take(there.bypass_change_detection());
    let done = work(world, &lent);
    *world.resource_mut::<R>().bypass_change_detection() = lent;
    done
}

/// Returns what a part of a thing starts from, which another scene or another part can bring. Nothing says that
/// nobody brings it, or that the view does not have the thing.
pub(in crate::scene) fn start_of(
    world: &World,
    (registry, files): (&TypeRegistry, &Files),
    thing: ThingId,
    kind: &TypeRegistration,
) -> Option<Box<dyn PartialReflect>> {
    let shown = world.resource::<ShownScene>();
    if let Some(base) = shown.bases.get(&thing) {
        let scene = base.scene.as_ref()?;
        if let Some(value) = scene.component(kind.type_id(), registry, &base.inside, files) {
            return Some(value);
        }
    }
    match value_in_world(world, shown, thing, kind)? {
        InWorld::AsItIs(value) => Some(value.reflect_clone().ok()?.into_partial_reflect()),
        InWorld::BeforeUs(value) => Some(value),
    }
}

/// Whether a part that another scene brings has all that the files of that scene say.
pub(in crate::scene) fn start_is_whole(
    world: &World,
    (registry, files): (&TypeRegistry, &Files),
    thing: ThingId,
    kind: &TypeRegistration,
) -> bool {
    let base = world.resource::<ShownScene>().bases.get(&thing);
    let scene = base.and_then(|base| Some((base, base.scene.as_ref()?)));
    scene.is_none_or(|(base, scene)| scene.is_whole(kind.type_id(), registry, &base.inside, files))
}

/// What the world has of a part.
enum InWorld<'w> {
    AsItIs(&'w dyn PartialReflect),
    /// The view changed it for itself, and this is what it was.
    BeforeUs(Box<dyn PartialReflect>),
}

impl InWorld<'_> {
    fn get(&self) -> &dyn PartialReflect {
        match self {
            Self::AsItIs(value) => *value,
            Self::BeforeUs(value) => &**value,
        }
    }
}

/// Returns what the world has of a part, without what the view did to it.
fn value_in_world<'w>(
    world: &'w World,
    shown: &'w ShownScene,
    thing: ThingId,
    kind: &TypeRegistration,
) -> Option<InWorld<'w>> {
    if kind.type_id() == TypeId::of::<Transform>() {
        // A drag moves the thing in the world before the scene says so.
        let place = shown.places.get(&thing)?;
        return Some(InWorld::AsItIs(place.as_partial_reflect()));
    }
    let entity = world.get_entity(shown.entity_of(thing)?).ok()?;
    if kind.type_id() == TypeId::of::<Camera>() {
        // No camera of the scene draws here.
        let mut camera = entity.get::<Camera>()?.clone();
        camera.is_active = entity.get::<IsOnInGame>().is_none_or(|is_on| is_on.0);
        return Some(InWorld::BeforeUs(Box::new(camera)));
    }
    if kind.type_id() == TypeId::of::<RenderLayers>()
        && let Some(Outlined(before)) = entity.get::<Outlined>()
    {
        return Some(InWorld::BeforeUs(Box::new(before.clone()?)));
    }
    let value = kind.data::<ReflectComponent>()?.reflect(entity)?;
    Some(InWorld::AsItIs(value.as_partial_reflect()))
}

/// Finds the parts that a thing has in the world and not in the scene, by name.
fn others<'r>(
    world: &mut World,
    registry: &'r TypeRegistry,
    shown: &ShownScene,
    thing: ThingId,
    of_scene: &HashSet<TypeId>,
) -> Vec<(&'r TypeRegistration, PartFrom)> {
    let entity = shown.entity_of(thing);
    // A system of a game can have removed it.
    let entity = entity.and_then(|entity| world.get_entity(entity).ok());
    let ids = entity.map(|entity| entity.archetype().components().to_vec());
    let ids = ids.unwrap_or_default();
    let mut found = Vec::new();
    for id in &ids {
        let kind = world.components().get_info(*id);
        let kind = kind.and_then(|info| registry.get(info.type_id()?));
        let Some(kind) = kind.filter(|kind| is_part_of_a_thing(kind) && !is_name(kind)) else {
            continue;
        };
        let name = kind.type_info().type_path();
        if !of_scene.contains(&kind.type_id())
            && !OURS.iter().any(|ours| name.starts_with(ours))
            && !is_relationship(world, kind)
        {
            let from = brought_by(world.components(), registry, *id, &ids, of_scene);
            // The view puts it on a light that is selected.
            let is_ours = kind.type_id() == TypeId::of::<ShowLightGizmo>();
            if !is_ours || from != PartFrom::Program {
                found.push((kind, from));
            }
        }
    }
    found.sort_by_key(|(kind, _)| kind.type_info().type_path());
    found
}

/// Says what else gives a thing a part that its file has.
fn also_from(
    world: &World,
    registry: &TypeRegistry,
    shown: &ShownScene,
    thing: ThingId,
    kind: &TypeRegistration,
    of_scene: &HashSet<TypeId>,
) -> Option<PartFrom> {
    let scene = shown.scene_of(thing);
    if scene.is_some_and(|scene| scene.kinds().any(|other| other == kind.type_id())) {
        return Some(PartFrom::OtherScene);
    }
    let components = world.components();
    let part = components.get_id(kind.type_id())?;
    let all: Vec<_> = of_scene
        .iter()
        .filter_map(|kind| components.get_id(*kind))
        .collect();
    let from = brought_by(components, registry, part, &all, of_scene);
    matches!(from, PartFrom::Parts(_)).then_some(from)
}

/// Says which parts of the scene need another part.
fn brought_by(
    components: &Components,
    registry: &TypeRegistry,
    part: ComponentId,
    all: &[ComponentId],
    of_scene: &HashSet<TypeId>,
) -> PartFrom {
    let names = all.iter().filter_map(|id| {
        let info = components.get_info(*id)?;
        let kind = info.type_id().filter(|kind| of_scene.contains(kind))?;
        let needs = info.required_components();
        let needs_it = needs.iter_ids().any(|needed| needed == part);
        needs_it.then(|| registry.get_type_info(kind))?
    });
    let names: BTreeSet<&str> = names.map(TypeInfo::type_path).collect();
    if names.is_empty() {
        PartFrom::Program
    } else {
        PartFrom::Parts(names.into_iter().map(Into::into).collect())
    }
}

/// Says what the file has and the view does not.
fn left_out(found: LeftOut) -> (Vec<LeftOutPart>, Vec<SceneText>) {
    let parts = [
        (found.unknown, WhyLeftOut::UnknownType),
        (found.no_components, WhyLeftOut::NoPart),
        (found.templates, WhyLeftOut::Template),
    ];
    let parts = parts.into_iter().flat_map(|(names, why)| {
        names.into_iter().map(move |name| LeftOutPart {
            name: name.into(),
            why,
        })
    });
    let misfits = found.misfits.into_iter().map(Into::into);
    (parts.collect(), misfits.collect())
}
