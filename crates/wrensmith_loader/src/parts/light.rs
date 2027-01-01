// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The sky of real air.

use bevy::app::App;
use bevy::asset::{Assets, Handle};
use bevy::ecs::component::Component;
use bevy::ecs::reflect::ReflectComponent;
use bevy::ecs::resource::Resource;
use bevy::ecs::world::{EntityWorldMut, World};
use bevy::light::{DirectionalLight, atmosphere::ScatteringMedium};
use bevy::math::{UVec2, Vec3};
use bevy::reflect::Reflect;
use bevy::reflect::std_traits::ReflectDefault;
use bevy::transform::components::GlobalTransform;

use super::own::{InPlaceOf, add, in_place_of};
use crate::place::{forget_usual_place, stand_as_usual};

pub(super) fn add_to(app: &mut App) {
    add::<Atmosphere>(app);
    add::<SunDisk>(app);
    add::<AtmosphereEnvironmentMapLight>(app);
}

/// The air of one planet, whose middle is where the thing stands.
///
/// A camera shows it when it has `AtmosphereSettings`. A thing without a place stands below the ground of the scene, so
/// that the scene is on top of the planet.
#[derive(Clone, Component, Debug, Reflect)]
#[reflect(Component, Default, Clone, no_auto_register)]
#[type_path = "bevy_light::atmosphere"]
#[require(GlobalTransform)]
struct Atmosphere {
    /// The radius of the planet, in metres.
    inner_radius: f32,
    /// Where the air ends, in metres from the middle of the planet.
    outer_radius: f32,
    /// The colour of the ground, which lights the air from below.
    ground_albedo: Vec3,
    /// What the air is made of. Without a file it is the air of the earth.
    medium: Handle<ScatteringMedium>,
}

impl Default for Atmosphere {
    fn default() -> Self {
        let earth = bevy::light::Atmosphere::earth(Handle::default());
        Self {
            inner_radius: earth.inner_radius,
            outer_radius: earth.outer_radius,
            ground_albedo: earth.ground_albedo,
            medium: earth.medium,
        }
    }
}

/// The air of the earth, one for all.
#[derive(Resource)]
struct AirOfTheEarth(Handle<ScatteringMedium>);

fn air_of_the_earth(world: &mut World) -> Handle<ScatteringMedium> {
    if let Some(air) = world.get_resource::<AirOfTheEarth>() {
        return air.0.clone();
    }
    // A program without the plugin for light has no place for it, and shows no sky.
    let Some(mut all) = world.get_resource_mut::<Assets<ScatteringMedium>>() else {
        return Handle::default();
    };
    let air = all.add(ScatteringMedium::default());
    world.insert_resource(AirOfTheEarth(air.clone()));
    air
}

impl InPlaceOf for Atmosphere {
    type Real = bevy::light::Atmosphere;

    fn real(&self, world: &mut World) -> Self::Real {
        let medium = if self.medium == Handle::default() {
            air_of_the_earth(world)
        } else {
            self.medium.clone()
        };
        Self::Real {
            inner_radius: self.inner_radius,
            outer_radius: self.outer_radius,
            ground_albedo: self.ground_albedo,
            medium,
        }
    }

    /// Bevy places a planet only once, and a file that is read again would lose that.
    fn finish(&self, thing: &mut EntityWorldMut<'_>) {
        let below = GlobalTransform::from_translation(-Vec3::Y * self.inner_radius);
        stand_as_usual(thing, below);
    }

    fn leave(thing: &mut EntityWorldMut<'_>) {
        forget_usual_place(thing);
    }
}

in_place_of! {
    bevy::light::SunDisk,
    /// The disk of the sun in the sky, for a light that shines in one direction.
    #[type_path = "bevy_light::directional_light"]
    #[require(DirectionalLight)]
    struct SunDisk {
        /// How large the disk looks from the scene, as an angle in radians.
        angular_size: f32,
        /// How bright the disk is. At 0 nobody sees it, and the sky keeps its light.
        intensity: f32,
    }
}

/// Twice as much needs 3 GB of the graphics card, and Bevy ends the game for the largest numbers.
const LARGEST: u32 = 4096;

impl AtmosphereEnvironmentMapLight {
    /// Returns the one of Bevy with the same values.
    #[must_use]
    pub fn in_bevy(&self, world: &mut World) -> bevy::light::AtmosphereEnvironmentMapLight {
        self.real(world)
    }
}

in_place_of! {
    bevy::light::AtmosphereEnvironmentMapLight => |mut real: bevy::light::AtmosphereEnvironmentMapLight| {
        real.size = real.size.min(UVec2::splat(LARGEST));
        real
    },
    /// Lets the sky light the scene, for a camera or for a `LightProbe`.
    #[type_path = "bevy_light::probe"]
    pub struct AtmosphereEnvironmentMapLight {
        /// How bright the light is. At 1 it is as bright as the sky.
        intensity: f32,
        /// Whether it also lights meshes that have a lightmap.
        affects_lightmapped_mesh_diffuse: bool,
        /// The size of each side of the picture of the sky. Bevy takes the next power of two, such as 128,
        /// and it gets no larger than 4096.
        size: UVec2,
    }
}
