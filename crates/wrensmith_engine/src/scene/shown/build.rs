// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! From the parts of a thing to its components.

use std::any::TypeId;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use bevy::asset::io::AssetSourceId;
use bevy::camera::Camera;
use bevy::core_pipeline::oit::OrderIndependentTransparencySettings;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::{ChildOf, Children};
use bevy::ecs::name::Name;
use bevy::ecs::observer::On;
use bevy::ecs::reflect::ReflectComponent;
use bevy::ecs::system::{Query, Res, ResMut};
use bevy::ecs::world::World;
use bevy::pbr::AtmosphereSettings;
use bevy::reflect::{
    FromReflect as _, PartialReflect, TypePath as _, TypeRegistration, TypeRegistry,
};
use bevy::transform::components::Transform;
use bevy::world_serialization::{WorldInstance, WorldInstanceReady, WorldInstanceSpawner};
use bevy_camera_controller::pan_orbit_camera::extensions::anchor_indicator::AnchorIndicator;
use bevy_camera_controller::pan_orbit_camera::prelude::PanOrbitCamera;
use wrensmith_bsn::{Fields, Part, PartKind, Path};
use wrensmith_loader::host::{self, LoadedScene, Nowhere};
use wrensmith_loader::parts::camera::{free::FreeCamera, pan::PanCamera};
use wrensmith_loader::parts::light::AtmosphereEnvironmentMapLight;
use wrensmith_loader::values::{Files, Maker, find_type, is_part_of_a_thing};
use wrensmith_place::Foreign;
use wrensmith_scene::{Document, ThingId, ThingView};

use super::ShownScene;
use super::left_out::LeftOut;
use super::settings::is_setting;
use crate::show::{IsOnInGame, PartInGame, SkyInGame, SkyLightInGame};

/// Makes the components of things, and collects what is left out.
pub(super) struct Builder<'a> {
    pub(super) registry: &'a TypeRegistry,
    files: &'a Files,
    pub(super) document: &'a Document,
    pub(super) left_out: LeftOut,
}

/// The parts of a thing that make one component.
pub(super) type Component<'a, 'd> = (&'a TypeRegistration, Vec<(Path<'d>, Fields<'d>)>);

/// Which parts of a thing are looked at.
#[derive(Clone, Copy)]
pub(super) enum Wanted<'w> {
    All,
    Some {
        /// The keys that changed.
        keys: &'w [String],
        /// The components that these keys belong to.
        kinds: &'w HashSet<TypeId>,
    },
}

impl<'a> Builder<'a> {
    pub(super) fn new(
        registry: &'a TypeRegistry,
        files: &'a Files,
        document: &'a Document,
    ) -> Self {
        Self {
            registry,
            files,
            document,
            left_out: LeftOut::default(),
        }
    }

    /// Notes the relationships of these things that the view shows as something else.
    pub(super) fn look_at_owners(&mut self, things: &[ThingId]) {
        for thing in things {
            let owner = self.document.thing(*thing).and_then(|thing| thing.owner());
            if let Some((_, relationship)) = owner
                && !is_children(relationship.raw())
            {
                let name = relationship.into_raw();
                // A game finds a type by its whole name only, and leaves these things out.
                if name.contains("::") {
                    self.left_out.relationships.insert(name);
                } else {
                    self.left_out.unknown.insert(name);
                }
            }
        }
    }

    /// Makes every component of a thing that has none.
    pub(super) fn make(&mut self, world: &mut World, shown: &mut ShownScene, thing: ThingId) {
        let Some(view) = self.document.thing(thing) else {
            return;
        };
        shown.places.remove(&thing);
        if let Err(limit) = shown.bring_base(world, self.document, &view) {
            self.left_out.add_limit(&view, limit);
        }
        if let Some(scene) = shown.scene_of(thing) {
            self.left_out.add_scene(scene);
        }
        for (kind, parts) in self.components(world, shown, &view, Wanted::All) {
            self.insert(world, shown, thing, kind, &parts);
        }
        shown.note_place(world, thing);
        name(world, shown, &view);
    }

    /// Notes what the view leaves out of a thing, and changes nothing.
    pub(super) fn look_at(&mut self, world: &mut World, shown: &ShownScene, thing: ThingId) {
        let Some(view) = self.document.thing(thing) else {
            return;
        };
        if let Some(limit) = shown.limit_of(world, self.document, &view) {
            self.left_out.add_limit(&view, limit);
        }
        if let Some(scene) = shown.scene_of(thing) {
            self.left_out.add_scene(scene);
        }
        for (kind, parts) in self.components(world, shown, &view, Wanted::All) {
            self.value(shown, thing, kind, &parts, &mut Vec::new());
        }
    }

    /// Makes the components of a thing again that have changed parts.
    pub(super) fn make_again(
        &mut self,
        world: &mut World,
        shown: &mut ShownScene,
        thing: ThingId,
        keys: &[String],
    ) {
        let Some(view) = self.document.thing(thing) else {
            return;
        };
        if shown.has_other_base(&view, self.files) {
            return self.make_anew(world, shown, thing);
        }
        let kinds = keys.iter().filter_map(|key| {
            let (kind, _) = find_type(self.registry, key)?;
            (is_part_of_a_thing(kind) && !is_name(kind)).then(|| kind.type_id())
        });
        let kinds: HashSet<TypeId> = kinds.collect();
        let wanted = Wanted::Some {
            keys,
            kinds: &kinds,
        };
        if shown.place_of(thing).is_none()
            && let Some(entity) = shown.entity_of(thing)
            && let Ok(mut entity) = world.get_entity_mut(entity)
        {
            // A game gave it this one, and a component that comes now would find it in place of its own.
            host::remove_place(&mut entity);
        }
        let mut gone = kinds.clone();
        for (kind, parts) in self.components(world, shown, &view, wanted) {
            if self.insert(world, shown, thing, kind, &parts) {
                gone.remove(&kind.type_id());
            }
        }
        if gone.is_empty() {
            shown.note_place(world, thing);
            name(world, shown, &view);
            return;
        }
        // Another component can need the one that is gone, and then Bevy gives it a default. It
        // does that only when the other one comes, so all of them come again.
        self.make_anew(world, shown, thing);
    }

    /// Takes everything from a thing but what is in it, and makes it again.
    pub(super) fn make_anew(&mut self, world: &mut World, shown: &mut ShownScene, thing: ThingId) {
        if let Some(entity) = shown.things.get(&thing).copied() {
            remove_models(world, shown, entity);
            if let Ok(mut entity) = world.get_entity_mut(entity) {
                entity.retain::<(ChildOf, Children, Nowhere)>();
            }
        }
        self.make(world, shown, thing);
    }

    /// Sorts the parts of a thing by the component that they make, and notes the others.
    pub(super) fn components(
        &mut self,
        world: &mut World,
        shown: &ShownScene,
        thing: &ThingView<'a>,
        wanted: Wanted<'_>,
    ) -> Vec<Component<'a, 'a>> {
        let mut found: Vec<Component<'a, 'a>> = Vec::new();
        let mut places: HashMap<TypeId, usize> = HashMap::new();
        // What the thing says itself goes over what another scene brings.
        let scene = shown.scene_of(thing.id()).into_iter();
        for kind in scene.flat_map(LoadedScene::kinds) {
            let is_wanted = match wanted {
                Wanted::All => true,
                Wanted::Some { kinds, .. } => kinds.contains(&kind),
            };
            if is_wanted
                && let Some(kind) = self.registry.get(kind)
                && !is_relationship(world, kind)
            {
                places.insert(kind.type_id(), found.len());
                found.push((kind, Vec::new()));
            }
        }
        let mut has_scene = false;
        for view in thing.parts() {
            let is_wanted = || match wanted {
                Wanted::All => true,
                Wanted::Some { keys, .. } => keys.contains(view.key().raw()),
            };
            if view.is_name() {
                continue;
            }
            let Some(Part { kind: part, .. }) = view.read() else {
                continue;
            };
            let (path, fields) = match part {
                PartKind::Component { path, fields } => (path, fields),
                PartKind::Scene { file, .. } => {
                    if let Err(why) = self.files.scene(&file, &AssetSourceId::Default) {
                        self.left_out.misfits.insert(format!("`{file}`: {why}"));
                        continue;
                    }
                    if std::mem::replace(&mut has_scene, true) {
                        let misfit = format!("`{file}`: a thing can start from one scene only");
                        self.left_out.misfits.insert(misfit);
                    }
                    continue;
                }
                PartKind::Template { path, .. } | PartKind::TemplateValue { path, .. } => {
                    if is_wanted() {
                        let templates = &mut self.left_out.templates;
                        templates.insert(path.type_path().into_owned());
                    }
                    continue;
                }
                _ => continue,
            };
            let name = path.type_path();
            let Some((kind, _)) = find_type(self.registry, &name) else {
                if is_wanted() {
                    self.left_out.unknown.insert(name.into_owned());
                }
                continue;
            };
            if is_name(kind) {
                // `Name("Door")` gives a name. Anything else in it does not.
                let misfit = format!("`{name}`: the name of a thing is one text");
                self.left_out.misfits.insert(misfit);
                continue;
            }
            if is_setting(thing, kind) {
                continue;
            }
            if !is_part_of_a_thing(kind) {
                if is_wanted() {
                    self.left_out.no_components.insert(name.into_owned());
                }
                continue;
            }
            if let Wanted::Some { kinds, .. } = wanted
                && !kinds.contains(&kind.type_id())
            {
                continue;
            }
            if is_relationship(world, kind) {
                let misfit = format!(
                    "`{name}`: things belong to each other by a list, such as `Children [...]`"
                );
                self.left_out.misfits.insert(misfit);
                continue;
            }
            let place = *places.entry(kind.type_id()).or_insert(found.len());
            match found.get_mut(place) {
                Some((_, parts)) => parts.push((path, fields)),
                None => found.push((kind, vec![(path, fields)])),
            }
        }
        found
    }

    /// Makes a component and puts it on its thing. Returns whether that worked.
    fn insert(
        &mut self,
        world: &mut World,
        shown: &mut ShownScene,
        thing: ThingId,
        kind: &TypeRegistration,
        parts: &[(Path<'_>, Fields<'_>)],
    ) -> bool {
        let mut asked = Vec::new();
        let made = self.value(shown, thing, kind, parts, &mut asked);
        for name in asked {
            shown.names.is_asked(name, thing);
        }
        let Some(made) = made else {
            return false;
        };
        if kind.type_id() == TypeId::of::<Transform>()
            && let Some(place) = Transform::from_reflect(&*made)
        {
            shown.places.insert(thing, place);
        }
        let entity = shown.things.get(&thing);
        if !stays_out().contains(&kind.type_id())
            && let Some(component) = kind.data::<ReflectComponent>()
            && let Some(entity) = entity
            && let Ok(mut entity) = world.get_entity_mut(*entity)
        {
            component.insert(&mut entity, &*made, self.registry);
            let entity = entity.id();
            host::note_written_place(world, entity, kind.type_id());
        }
        if let Some(entity) = entity {
            keep_sky(world, *entity, kind.type_id(), &*made);
        }
        true
    }

    pub(super) fn value(
        &mut self,
        shown: &ShownScene,
        thing: ThingId,
        kind: &TypeRegistration,
        parts: &[(Path<'_>, Fields<'_>)],
        asked: &mut Vec<String>,
    ) -> Option<Box<dyn PartialReflect>> {
        let names = RefCell::new(asked);
        let find = |name: &str| {
            names.borrow_mut().push(name.to_owned());
            shown.things.get(&shown.names.find(name)?).copied()
        };
        let mut maker = Maker::new(self.registry, self.files, &find);
        let base = shown.bases.get(&thing);
        let start = base.and_then(|base| {
            let scene = base.scene.as_ref()?;
            scene.component(kind.type_id(), self.registry, &base.inside, self.files)
        });
        let made = maker.component(kind, parts, start);
        shown.add_files(maker.files);
        self.left_out.misfits.extend(maker.misfits.into_keys());
        made
    }
}

/// Notes how a camera shows the sky in the game, for the camera of the view.
fn keep_sky(world: &mut World, entity: Entity, kind: TypeId, made: &dyn PartialReflect) {
    if kind == TypeId::of::<AtmosphereSettings>() {
        let sky = AtmosphereSettings::from_reflect(made).map(SkyInGame);
        if let (Some(sky), Ok(mut entity)) = (sky, world.get_entity_mut(entity)) {
            entity.insert(sky);
        }
    } else if kind == TypeId::of::<AtmosphereEnvironmentMapLight>() {
        let light = AtmosphereEnvironmentMapLight::from_reflect(made);
        let light = light.map(|light| SkyLightInGame(light.in_bevy(world)));
        if let (Some(light), Ok(mut entity)) = (light, world.get_entity_mut(entity)) {
            entity.insert(light);
        }
    } else if kind == TypeId::of::<Camera>() {
        let camera = Camera::from_reflect(made);
        if let (Some(camera), Ok(mut entity)) = (camera, world.get_entity_mut(entity)) {
            entity.insert((IsOnInGame(camera.is_active), PartInGame::of(&camera)));
        }
    }
}

/// The parts that the view goes without. The inspector has their values from the scene, and the game has them.
pub(super) fn stays_out() -> [TypeId; 7] {
    [
        // Bevy panics for it on a camera with smooth edges, and every new camera has those.
        TypeId::of::<OrderIndependentTransparencySettings>(),
        // A camera of the scene never draws here. The one of the view shows the sky, see `show/sky.rs`.
        TypeId::of::<AtmosphereSettings>(),
        TypeId::of::<AtmosphereEnvironmentMapLight>(),
        // These would move the camera of the scene like the one of the view.
        TypeId::of::<PanOrbitCamera>(),
        TypeId::of::<AnchorIndicator>(),
        TypeId::of::<FreeCamera>(),
        TypeId::of::<PanCamera>(),
    ]
}

/// Removes what a model brought into a thing. Bevy forgets that it belongs together when the
/// component with the model goes.
fn remove_models(world: &mut World, shown: &ShownScene, thing: Entity) {
    let children = world.get::<Children>(thing).into_iter();
    let children = children.flat_map(|children| children.iter()).copied();
    let brought: Vec<Entity> = children
        .filter(|child| !shown.entities.contains_key(child))
        .collect();
    for thing in brought {
        if let Ok(thing) = world.get_entity_mut(thing) {
            thing.despawn();
        }
    }
}

/// Removes a model that comes too late, because another one took its place while it was loaded, or
/// the thing has none any more. Bevy only looks for it among those that are there already.
pub(super) fn remove_late_models(
    ready: On<'_, '_, WorldInstanceReady>,
    things: Query<'_, '_, &WorldInstance>,
    shown: Res<'_, ShownScene>,
    mut models: ResMut<'_, WorldInstanceSpawner>,
) {
    let is_right = |instance: &WorldInstance| **instance == ready.instance_id;
    if shown.entities.contains_key(&ready.entity) && !things.get(ready.entity).is_ok_and(is_right) {
        models.despawn_instance(ready.instance_id);
    }
}

/// Gives a thing the name that the game gives it.
fn name(world: &mut World, shown: &ShownScene, view: &ThingView<'_>) {
    let Some(entity) = shown.things.get(&view.id()) else {
        return;
    };
    let Ok(mut entity) = world.get_entity_mut(*entity) else {
        return;
    };
    let base = || shown.scene_of(view.id())?.name().map(ToOwned::to_owned);
    let new = view
        .name()
        .map(Foreign::into_raw)
        .or_else(base)
        .map(Name::new);
    if entity.get::<Name>() == new.as_ref() {
        return;
    }
    match new {
        Some(new) => {
            entity.insert(new);
        }
        None => {
            entity.remove::<Name>();
        }
    }
}

pub(super) fn is_name(kind: &TypeRegistration) -> bool {
    kind.type_id() == TypeId::of::<Name>()
}

/// Whether it says which thing belongs to which. A scene could make a circle with that, and Bevy
/// follows a circle for ever.
pub(super) fn is_relationship(world: &mut World, kind: &TypeRegistration) -> bool {
    let Some(component) = kind.data::<ReflectComponent>() else {
        return false;
    };
    host::is_relationship(world, component)
}

/// Whether a list is the one that the loader of a game takes for the children of a thing.
pub(super) fn is_children(relationship: &str) -> bool {
    relationship == Children::type_path()
}
