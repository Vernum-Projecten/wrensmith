// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Components of ours in the place of those that Bevy cannot read (ADR 0056).
//!
//! Each has the name and the values of the one of Bevy, so a file stays the same when Bevy can read it itself. It
//! brings the real one along, and the real one follows each change of it.

use bevy::app::{App, PostUpdate};
use bevy::ecs::change_detection::{DetectChanges as _, Ref};
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::query::Changed;
use bevy::ecs::reflect::AppTypeRegistry;
use bevy::ecs::system::{Commands, Query};
use bevy::ecs::world::{DeferredWorld, EntityWorldMut, World};
use bevy::reflect::{GetTypeRegistration, TypePath};

/// A component that a file can name, for one of Bevy that it cannot.
pub(super) trait InPlaceOf: Component + Clone + GetTypeRegistration + TypePath {
    type Real: Component;

    /// Whether the one of Bevy can come only when a system calls [`put`]. [`Waits`] marks the thing until then.
    const CAN_WAIT: bool = false;

    /// Whether it waits at this moment, because Bevy would end the game.
    fn waits(_: &mut World) -> bool {
        Self::CAN_WAIT
    }

    /// Makes the one of Bevy with the same values.
    fn real(&self, world: &mut World) -> Self::Real;

    /// Finishes the thing after it got the one of Bevy.
    fn finish(&self, _: &mut EntityWorldMut<'_>) {}

    /// Takes away what [`Self::finish`] did.
    fn leave(_: &mut EntityWorldMut<'_>) {}
}

/// A thing with a part of ours whose one of Bevy did not come yet.
#[derive(Component, Debug)]
pub(super) struct Waits;

/// Adds a part, when neither Bevy nor the game has one with this name that can be read.
pub(super) fn add<T: InPlaceOf>(app: &mut App) {
    let types = app.world().resource::<AppTypeRegistry>().read();
    let is_known = types.get_with_type_path(T::type_path()).is_some();
    drop(types);
    if is_known {
        return;
    }
    app.register_type::<T>()
        .add_systems(PostUpdate, follow::<T>);
    app.world_mut()
        .register_component_hooks::<T>()
        .on_insert(|mut world: DeferredWorld<'_>, HookContext { entity, .. }| {
            world
                .commands()
                .queue(move |world: &mut World| bring::<T>(world, entity));
        })
        .on_remove(|mut world: DeferredWorld<'_>, HookContext { entity, .. }| {
            if let Ok(mut entity) = world.commands().get_entity(entity) {
                entity.try_remove::<T::Real>();
                if T::CAN_WAIT {
                    entity.try_remove::<Waits>();
                }
                entity.queue_silenced(|mut thing: EntityWorldMut<'_>| T::leave(&mut thing));
            }
        });
}

/// Brings the one of Bevy along when a system of the game changed ours in its place.
fn follow<T: InPlaceOf>(
    changed: Query<'_, '_, (Entity, Ref<'_, T>), Changed<T>>,
    mut commands: Commands<'_, '_>,
) {
    for (entity, ours) in changed {
        // The hook did it for a new one already, and the code of the game can have changed the one of Bevy since.
        if ours.last_changed() != ours.added() {
            commands.queue(move |world: &mut World| bring::<T>(world, entity));
        }
    }
}

fn bring<T: InPlaceOf>(world: &mut World, entity: Entity) {
    let Some(ours) = world.get::<T>(entity).cloned() else {
        return;
    };
    if T::CAN_WAIT && world.get::<T::Real>(entity).is_none() && T::waits(world) {
        world.entity_mut(entity).insert(Waits);
        return;
    }
    put(world, entity, &ours);
}

/// Gives a thing the one of Bevy.
pub(super) fn put<T: InPlaceOf>(world: &mut World, entity: Entity, ours: &T) {
    let real = ours.real(world);
    if let Ok(mut entity) = world.get_entity_mut(entity) {
        // It can wait no longer.
        entity.insert(real).remove::<Waits>();
        ours.finish(&mut entity);
    }
}

/// Writes a part with the name and the values of the one of Bevy. Each value goes over as it is, or by `From` when
/// its type is one of ours too. A function can put the one of Bevy right, for values that would end the game.
#[cfg(any(
    feature = "bevy_light",
    feature = "bevy_text",
    feature = "free_camera",
    feature = "pan_camera",
))]
macro_rules! in_place_of {
    ($real:path $(; later = $later:literal)? $(=> $right:expr)?, $(#[$about:meta])* $vis:vis struct $name:ident { $($(#[$of_field:meta])* $field:ident: $kind:ty,)* }) => {
        #[derive(Clone, bevy::ecs::component::Component, Debug, bevy::reflect::Reflect)]
        #[reflect(Component, Default, Clone, no_auto_register)]
        $(#[$about])*
        $vis struct $name {
            $($(#[$of_field])* $field: $kind,)*
        }

        impl Default for $name {
            fn default() -> Self {
                let real = <$real>::default();
                Self { $($field: real.$field.into(),)* }
            }
        }

        impl $crate::parts::own::InPlaceOf for $name {
            type Real = $real;
            $(const CAN_WAIT: bool = $later;)?

            fn real(&self, _: &mut bevy::ecs::world::World) -> Self::Real {
                let ours = self.clone();
                let real = Self::Real { $($field: ours.$field.into(),)* };
                $(let real = $right(real);)?
                real
            }
        }
    };
}

#[cfg(any(
    feature = "bevy_light",
    feature = "bevy_text",
    feature = "free_camera",
    feature = "pan_camera",
))]
pub(super) use in_place_of;
