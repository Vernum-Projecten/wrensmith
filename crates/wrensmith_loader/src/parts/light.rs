// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The sky of real air.

use bevy::app::{App, PostUpdate};
use bevy::asset::{Assets, Handle};
use bevy::camera::{Camera, Camera3d};
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::query::{With, Without};
use bevy::ecs::reflect::ReflectComponent;
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::IntoScheduleConfigs as _;
use bevy::ecs::system::{Commands, Query};
use bevy::ecs::world::{EntityWorldMut, World};
use bevy::light::atmosphere::ScatteringMedium;
use bevy::light::{DirectionalLight, EnvironmentMapLight, GeneratedEnvironmentMapLight};
use bevy::math::{UVec2, Vec3};
use bevy::reflect::Reflect;
use bevy::reflect::std_traits::ReflectDefault;
use bevy::transform::components::GlobalTransform;

use super::own::{InPlaceOf, Waits, add, in_place_of, put};
use crate::place::{forget_usual_place, stand_as_usual};

pub(super) fn add_to(app: &mut App) {
    add::<Atmosphere>(app);
    add::<SunDisk>(app);
    add::<AtmosphereEnvironmentMapLight>(app);
    app.add_systems(PostUpdate, (bring_the_sky, bring_the_light).chain());
}

/// A camera that shows a sky. Without the feature for it, no file can say that a camera does.
#[cfg(feature = "bevy_pbr")]
type ShowsTheSky = (With<Camera3d>, With<bevy::pbr::AtmosphereSettings>);
#[cfg(not(feature = "bevy_pbr"))]
type ShowsTheSky = With<Camera3d>;

/// What can get the light of the sky. Bevy would draw it into the pictures of a light that the thing has already, and
/// the graphics card refuses that.
type Unlit = (
    Without<EnvironmentMapLight>,
    Without<GeneratedEnvironmentMapLight>,
);

fn draws(camera: &Camera) -> bool {
    let size = camera.physical_target_size();
    camera.is_active && size.is_some_and(|size| size.min_element() > 0)
}

type Waiting<'w, 's, T, F> = Query<'w, 's, (Entity, &'static T), (With<Waits>, F)>;

/// Brings a sky when a camera draws that shows one. Bevy 0.20.1 ends the game for a sky that comes while such a camera
/// is switched off that drew before.
fn bring_the_sky(
    waiting: Waiting<'_, '_, Atmosphere, Without<bevy::light::Atmosphere>>,
    cameras: Query<'_, '_, &Camera, ShowsTheSky>,
    mut commands: Commands<'_, '_>,
) {
    if !waiting.is_empty() && (cameras.is_empty() || cameras.iter().any(draws)) {
        bring_each(waiting.iter(), &mut commands);
    }
}

/// Brings the light of the sky when a camera draws that sky. Bevy 0.20.1 ends the game for a light before that.
fn bring_the_light(
    waiting: Waiting<'_, '_, AtmosphereEnvironmentMapLight, Unlit>,
    cameras: Query<'_, '_, &Camera, ShowsTheSky>,
    skies: Query<'_, '_, (), With<bevy::light::Atmosphere>>,
    mut commands: Commands<'_, '_>,
) {
    if !waiting.is_empty() && !skies.is_empty() && cameras.iter().any(draws) {
        bring_each(waiting.iter(), &mut commands);
    }
}

fn bring_each<'a, T: InPlaceOf>(
    waiting: impl Iterator<Item = (Entity, &'a T)>,
    commands: &mut Commands<'_, '_>,
) {
    for (thing, ours) in waiting {
        let ours = ours.clone();
        commands.queue(move |world: &mut World| put(world, thing, &ours));
    }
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

    const CAN_WAIT: bool = true;

    fn waits(world: &mut World) -> bool {
        let mut cameras = world.query_filtered::<&Camera, ShowsTheSky>();
        let mut cameras = cameras.iter(world).peekable();
        cameras.peek().is_some() && !cameras.any(draws)
    }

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
    bevy::light::AtmosphereEnvironmentMapLight; later = true => |mut real: bevy::light::AtmosphereEnvironmentMapLight| {
        // The graphics card takes only a square, and Bevy ends the game for anything else.
        real.size = UVec2::splat(real.size.max_element().min(LARGEST));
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
        /// and it gets no larger than 4096. The picture is a square, so the larger of the two counts.
        size: UVec2,
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::world::World;
    use bevy::math::UVec2;

    use super::AtmosphereEnvironmentMapLight;

    #[test]
    fn a_picture_of_the_sky_is_a_square_that_the_graphics_card_takes() {
        for (x, y, side) in [(256, 128, 256), (64, 64, 64), (3_000_000_000, 128, 4096)] {
            let size = UVec2::new(x, y);
            let ours = AtmosphereEnvironmentMapLight {
                size,
                ..AtmosphereEnvironmentMapLight::default()
            };
            let real = ours.in_bevy(&mut World::new());
            assert_eq!(real.size, UVec2::splat(side), "{size}");
        }
    }
}
