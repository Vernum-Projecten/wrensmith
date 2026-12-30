// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! From the parts of a thing to its components.

use std::any::TypeId;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use bevy::asset::AssetServer;
use bevy::camera::visibility::Visibility;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::{ChildOf, Children};
use bevy::ecs::name::Name;
use bevy::ecs::observer::On;
use bevy::ecs::reflect::{ReflectComponent, ReflectResource};
use bevy::ecs::resource::IsResource;
use bevy::ecs::system::{Query, Res, ResMut};
use bevy::ecs::world::World;
use bevy::reflect::{PartialReflect, TypeRegistration, TypeRegistry};
use bevy::transform::components::Transform;
use bevy::world_serialization::{WorldInstance, WorldInstanceReady, WorldInstanceSpawner};
use wrensmith_bsn::{Fields, Part, PartKind, Path};
use wrensmith_scene::{Document, ThingId, ThingView};

use super::ShownScene;
use super::left_out::LeftOut;
use wrensmith_loader::values::{Maker, find_type};

/// Makes the components of things, and collects what is left out.
pub(super) struct Builder<'a> {
    registry: &'a TypeRegistry,
    server: &'a AssetServer,
    document: &'a Document,
    pub(super) left_out: LeftOut,
}

/// The parts of a thing that make one component.
type Component<'a, 'd> = (&'a TypeRegistration, Vec<(Path<'d>, Fields<'d>)>);

/// Which parts of a thing are looked at.
#[derive(Clone, Copy)]
enum Wanted<'w> {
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
        server: &'a AssetServer,
        document: &'a Document,
    ) -> Self {
        Self {
            registry,
            server,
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
                let relationships = &mut self.left_out.relationships;
                relationships.insert(relationship.into_raw());
            }
        }
    }

    /// Only finds out what is left out of a thing.
    pub(super) fn look_at(&mut self, world: &mut World, shown: &ShownScene, thing: ThingId) {
        self.look_at_owners(&[thing]);
        if let Some(view) = self.document.thing(thing) {
            for (kind, parts) in self.components(world, &view, Wanted::All) {
                drop(self.value(shown, kind, &parts, &mut Vec::new()));
            }
        }
    }

    /// Makes every component of a thing that has none.
    pub(super) fn make(&mut self, world: &mut World, shown: &mut ShownScene, thing: ThingId) {
        let Some(view) = self.document.thing(thing) else {
            return;
        };
        for (kind, parts) in self.components(world, &view, Wanted::All) {
            self.insert(world, shown, thing, kind, &parts);
        }
        name(world, shown, &view);
        complete(world, shown, &view);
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
        let kinds = keys.iter().filter_map(|key| {
            let (kind, _) = find_type(self.registry, key)?;
            (is_component(kind) && !is_name(kind)).then(|| kind.type_id())
        });
        let kinds: HashSet<TypeId> = kinds.collect();
        let wanted = Wanted::Some {
            keys,
            kinds: &kinds,
        };
        let mut gone = kinds.clone();
        for (kind, parts) in self.components(world, &view, wanted) {
            if self.insert(world, shown, thing, kind, &parts) {
                gone.remove(&kind.type_id());
            }
        }
        // A list that gets a part is a thing like any other, and has a place only of its own.
        let was_list = shown.lists.remove(&thing) && !is_list(&view);
        if gone.is_empty() && !was_list {
            name(world, shown, &view);
            complete(world, shown, &view);
            return;
        }
        // Another component can need the one that is gone, and then Bevy gives it a default. It
        // does that only when the other one comes, so all of them come again.
        if let Some(entity) = shown.things.get(&thing).copied() {
            remove_models(world, shown, entity);
            if let Ok(mut entity) = world.get_entity_mut(entity) {
                entity.retain::<(ChildOf, Children)>();
            }
        }
        self.make(world, shown, thing);
    }

    /// Sorts the parts of a thing by the component that they make, and notes the others.
    fn components(
        &mut self,
        world: &mut World,
        thing: &ThingView<'a>,
        wanted: Wanted<'_>,
    ) -> Vec<Component<'a, 'a>> {
        let mut found: Vec<Component<'a, 'a>> = Vec::new();
        let mut places: HashMap<TypeId, usize> = HashMap::new();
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
                other => {
                    if is_wanted() {
                        self.note(&other);
                    }
                    continue;
                }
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
            if !is_component(kind) {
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

    fn note(&mut self, part: &PartKind<'_>) {
        match part {
            PartKind::Template { path, .. } | PartKind::TemplateValue { path, .. } => {
                let templates = &mut self.left_out.templates;
                templates.insert(path.type_path().into_owned());
            }
            PartKind::Scene { file, .. } => {
                self.left_out.scenes.insert(file.clone().into_owned());
            }
            _ => {}
        }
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
        let made = self.value(shown, kind, parts, &mut asked);
        for name in asked {
            shown.names.is_asked(name, thing);
        }
        let Some(made) = made else {
            return false;
        };
        let entity = shown.things.get(&thing);
        if let Some(component) = kind.data::<ReflectComponent>()
            && let Some(entity) = entity
            && let Ok(mut entity) = world.get_entity_mut(*entity)
        {
            component.insert(&mut entity, &*made, self.registry);
        }
        true
    }

    fn value(
        &mut self,
        shown: &ShownScene,
        kind: &TypeRegistration,
        parts: &[(Path<'_>, Fields<'_>)],
        asked: &mut Vec<String>,
    ) -> Option<Box<dyn PartialReflect>> {
        let names = RefCell::new(asked);
        let find = |name: &str| {
            names.borrow_mut().push(name.to_owned());
            shown.things.get(&shown.names.find(name)?).copied()
        };
        let mut maker = Maker::new(self.registry, self.server, &find);
        let made = maker.component(kind, parts);
        shown.add_files(maker.files);
        self.left_out.misfits.extend(maker.misfits);
        made
    }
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
    let new = view.name().map(|name| Name::new(name.into_raw()));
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

/// Whether a thing has nothing but other things in it. Some editors write the things at the top like
/// that.
fn is_list(view: &ThingView<'_>) -> bool {
    view.parts().next().is_none()
}

/// Gives a thing what the view needs and the scene leaves out.
fn complete(world: &mut World, shown: &mut ShownScene, view: &ThingView<'_>) {
    let Some(entity) = shown.things.get(&view.id()) else {
        return;
    };
    let Ok(mut entity) = world.get_entity_mut(*entity) else {
        return;
    };
    // Bevy only finds the place of a thing when all around it have one.
    if is_list(view) {
        entity.insert(Transform::default());
        shown.lists.insert(view.id());
    }
    // A scene leaves out the usual one. Without it, Bevy does not hide what is inside a hidden thing.
    if entity.contains::<Transform>() && !entity.contains::<Visibility>() {
        entity.insert(Visibility::Inherited);
    }
}

/// Whether a thing can have it. Bevy keeps a resource as a component of a thing of its own, and
/// there is only one for the whole game.
fn is_component(kind: &TypeRegistration) -> bool {
    kind.data::<ReflectComponent>().is_some()
        && kind.data::<ReflectResource>().is_none()
        && kind.type_id() != TypeId::of::<IsResource>()
}

fn is_name(kind: &TypeRegistration) -> bool {
    kind.type_id() == TypeId::of::<Name>()
}

/// Whether it says which thing belongs to which. A scene could make a circle with that, and Bevy
/// follows a circle for ever.
fn is_relationship(world: &mut World, kind: &TypeRegistration) -> bool {
    let Some(component) = kind.data::<ReflectComponent>() else {
        return false;
    };
    let id = component.register_component(world);
    let about = world.components().get_info(id);
    about.is_some_and(|about| about.relationship_accessor().is_some())
}

fn is_children(relationship: &str) -> bool {
    let of_bevy = relationship.starts_with("bevy") && relationship.ends_with("::Children");
    relationship == "Children" || of_bevy
}
