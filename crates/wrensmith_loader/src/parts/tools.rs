// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What helps to look at a game while it is made.

use bevy::ecs::component::Component;
use bevy::ecs::reflect::ReflectComponent;
use bevy::ecs::world::World;
use bevy::math::{Quat, Vec3};
use bevy::reflect::Reflect;
use bevy::reflect::std_traits::ReflectDefault;

use super::own::InPlaceOf;

/// Moves and turns the camera on its own. The game needs `EasyCameraMovementPlugin` for it.
#[derive(Clone, Component, Debug, Default, Reflect)]
#[reflect(Component, Default, Clone, no_auto_register)]
#[type_path = "bevy_dev_tools::easy_camera"]
pub(super) struct CameraMovement {
    /// Where the camera goes.
    translation: Vec3,
    /// To where the camera turns.
    rotation: Quat,
}

impl InPlaceOf for CameraMovement {
    type Real = bevy::dev_tools::CameraMovement;

    fn real(&self, _: &mut World) -> Self::Real {
        Self::Real {
            translation: self.translation,
            rotation: self.rotation,
        }
    }
}
