// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The sky of real air in the view.
//!
//! In a game, the camera has to ask for the sky and for its light. The cameras of a scene never draw here, so the
//! camera of the view asks in the same way as the first one of the scene does.

use bevy::app::{App, PostUpdate};
use bevy::camera::visibility::VisibilitySystems;
use bevy::camera::{Camera, Camera3d, Hdr};
use bevy::ecs::change_detection::{Res, ResMut};
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::query::{Has, With, Without};
use bevy::ecs::schedule::IntoScheduleConfigs as _;
use bevy::ecs::system::{Commands, Query};
use bevy::ecs::world::World;
use bevy::light::{
    Atmosphere, AtmosphereEnvironmentMapLight, EnvironmentMapLight, GeneratedEnvironmentMapLight,
};
use bevy::math::{UVec2, UVec3};
use bevy::pbr::AtmosphereSettings;
use bevy::reflect::PartialReflect;

use super::Shown;
use wrensmith_link::message::PixelSize;

use crate::gaze::Through;
use crate::pace::Redraw;
use crate::scene::ShownScene;
use crate::select::HiddenOrLocked;
use crate::view::ViewCamera;

/// The most for each side of the picture that lights the scene. A game can have 4096, which takes 805 MB for one of
/// the pictures that Bevy makes of it.
const LARGEST_LIGHT: u32 = 512;

pub(super) fn add_to(app: &mut App) {
    // What is hidden is known by then.
    app.add_systems(
        PostUpdate,
        show.after(VisibilitySystems::VisibilityPropagate),
    );
}

/// How a camera of the scene shows the sky in the game.
#[derive(Clone, Component)]
pub(crate) struct SkyInGame(pub(crate) AtmosphereSettings);

/// The light of the sky that a camera of the scene has in the game.
#[derive(Clone, Component)]
pub(crate) struct SkyLightInGame(pub(crate) AtmosphereEnvironmentMapLight);

/// Whether a camera of the scene draws from the start of the game. Here all of them are switched off.
#[derive(Clone, Component)]
pub(crate) struct IsOnInGame(pub(crate) bool);

/// How large the part of the window is that a camera of the scene draws in, as the scene says it. Bevy cuts the one of
/// the camera to the view.
#[derive(Clone, Component)]
pub(crate) struct PartInGame(pub(crate) Option<PixelSize>);

impl PartInGame {
    pub(crate) fn of(camera: &Camera) -> Self {
        let part = camera.viewport.as_ref().map(|part| part.physical_size);
        Self(part.and_then(|part| PixelSize::new(part.x, part.y)))
    }
}

type Eye = (
    Entity,
    &'static Camera,
    Option<&'static AtmosphereSettings>,
    Option<&'static AtmosphereEnvironmentMapLight>,
);

/// A camera of the scene, and how it shows the sky.
type InGame = (
    Entity,
    &'static Camera,
    &'static SkyInGame,
    Option<&'static SkyLightInGame>,
    Option<&'static IsOnInGame>,
    // A light from pictures stays in the game, and the sky lights nothing for that camera.
    Has<EnvironmentMapLight>,
    Has<GeneratedEnvironmentMapLight>,
);

/// What the view shows of the sky.
#[expect(
    clippy::too_many_arguments,
    reason = "each one is another piece of the world"
)]
fn show(
    shown: Res<Shown>,
    scene: Res<ShownScene>,
    (apart, through): (Res<HiddenOrLocked>, Res<Through>),
    skies: Query<Entity, With<Atmosphere>>,
    in_game: Query<InGame, Without<ViewCamera>>,
    parents: Query<&ChildOf>,
    views: Query<Eye, (With<ViewCamera>, With<Camera3d>)>,
    mut redraw: ResMut<Redraw>,
    mut commands: Commands,
) {
    let Ok((view, camera, settings, light)) = views.single() else {
        return;
    };
    let mut seen = skies.iter().filter(|sky| !apart.is_hidden(*sky));
    // Bevy panics for the light of a sky before a camera drew a sky.
    let is_wanted = shown.sky && camera.is_active && seen.next().is_some();
    // The one that the view looks through, or the one that it begins at, as in `first_stand`.
    let first = in_game
        .iter()
        .min_by_key(|(entity, camera, _, _, is_on, ..)| {
            let thing = scene.thing_of(*entity, &parents);
            let is_on = is_on.is_none_or(|is_on| is_on.0);
            let is_looked_through = thing.is_some() && thing == through.thing();
            (!is_looked_through, !is_on, camera.order, thing, *entity)
        });
    // Without a camera that asks for it, the view shows the sky that "Add" would give it.
    let (wanted, wanted_light) = match first {
        _ if !is_wanted => (None, None),
        Some((_, _, sky, light, _, has_own, makes_own)) => (
            Some(within_reach(&sky.0)),
            light
                .filter(|_| !has_own && !makes_own)
                .map(|light| light_within_reach(&light.0)),
        ),
        None => (
            Some(AtmosphereSettings::default()),
            Some(AtmosphereEnvironmentMapLight::default()),
        ),
    };
    let has_other_pictures = settings.map(sizes) != wanted.as_ref().map(sizes);
    if !is_same(settings, wanted.as_ref()) {
        redraw.ask();
        match wanted {
            Some(wanted) => commands.entity(view).insert(wanted),
            None => commands.entity(view).remove::<(AtmosphereSettings, Hdr)>(),
        };
    }
    // The light keeps the pictures of the sky from when it came, and those are other ones now.
    if has_other_pictures || !is_same_light(light, wanted_light.as_ref()) {
        redraw.ask();
        match wanted_light {
            Some(wanted) => commands.entity(view).insert(wanted),
            None => commands
                .entity(view)
                .remove::<AtmosphereEnvironmentMapLight>(),
        };
    }
}

/// Returns how a camera of the scene shows the sky in the game. Without a sky in the scene it shows none.
pub(crate) fn of_a_camera(
    world: &mut World,
    camera: Entity,
) -> (
    Option<AtmosphereSettings>,
    Option<AtmosphereEnvironmentMapLight>,
) {
    let mut skies = world.query_filtered::<(), With<Atmosphere>>();
    if skies.iter(world).next().is_none() {
        return (None, None);
    }
    let Ok(camera) = world.get_entity(camera) else {
        return (None, None);
    };
    let sky = camera.get::<SkyInGame>();
    let has_own = camera.contains::<EnvironmentMapLight>()
        || camera.contains::<GeneratedEnvironmentMapLight>();
    // Bevy panics for the light of a sky that no camera draws.
    let light = camera.get::<SkyLightInGame>();
    let light = light.filter(|_| sky.is_some() && !has_own);
    (
        sky.map(|sky| within_reach(&sky.0)),
        light.map(|light| light_within_reach(&light.0)),
    )
}

/// The sizes of the pictures that Bevy keeps of a sky.
const fn sizes(sky: &AtmosphereSettings) -> (UVec2, UVec2, UVec2, UVec3) {
    (
        sky.transmittance_lut_size,
        sky.multiscattering_lut_size,
        sky.sky_view_lut_size,
        sky.aerial_view_lut_size,
    )
}

fn is_same_light(
    now: Option<&AtmosphereEnvironmentMapLight>,
    wanted: Option<&AtmosphereEnvironmentMapLight>,
) -> bool {
    let values = |light: &AtmosphereEnvironmentMapLight| {
        (
            light.intensity.to_bits(),
            light.size,
            light.affects_lightmapped_mesh_diffuse,
        )
    };
    now.map(values) == wanted.map(values)
}

/// Keeps the picture of the sky in a size that every graphics card has room for.
fn light_within_reach(light: &AtmosphereEnvironmentMapLight) -> AtmosphereEnvironmentMapLight {
    AtmosphereEnvironmentMapLight {
        size: light.size.min(UVec2::splat(LARGEST_LIGHT)),
        ..light.clone()
    }
}

fn is_same(now: Option<&AtmosphereSettings>, wanted: Option<&AtmosphereSettings>) -> bool {
    match (now, wanted) {
        (Some(now), Some(wanted)) => now.reflect_partial_eq(wanted) == Some(true),
        (None, None) => true,
        _ => false,
    }
}

/// Keeps the numbers in which a slip of the hand would stop the graphics card. The game gets them as they are.
fn within_reach(settings: &AtmosphereSettings) -> AtmosphereSettings {
    let flat = |size: UVec2| size.clamp(UVec2::ONE, UVec2::splat(1024));
    let steps = |count: u32| count.clamp(1, 256);
    AtmosphereSettings {
        transmittance_lut_size: flat(settings.transmittance_lut_size),
        multiscattering_lut_size: flat(settings.multiscattering_lut_size),
        sky_view_lut_size: flat(settings.sky_view_lut_size),
        aerial_view_lut_size: settings
            .aerial_view_lut_size
            .clamp(UVec3::ONE, UVec3::splat(128)),
        transmittance_lut_samples: steps(settings.transmittance_lut_samples),
        multiscattering_lut_dirs: steps(settings.multiscattering_lut_dirs),
        multiscattering_lut_samples: steps(settings.multiscattering_lut_samples),
        sky_view_lut_samples: steps(settings.sky_view_lut_samples),
        aerial_view_lut_samples: steps(settings.aerial_view_lut_samples),
        aerial_view_lut_max_distance: settings.aerial_view_lut_max_distance,
        sky_max_samples: steps(settings.sky_max_samples),
        rendering_method: settings.rendering_method,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slip_of_the_hand_stays_within_reach_of_the_graphics_card() {
        let settings = AtmosphereSettings {
            sky_view_lut_size: UVec2::new(0, 3_000_000_000),
            aerial_view_lut_size: UVec3::splat(3_000_000_000),
            sky_max_samples: 0,
            ..AtmosphereSettings::default()
        };
        let now = within_reach(&settings);
        assert_eq!(now.sky_view_lut_size, UVec2::new(1, 1024));
        assert_eq!(now.aerial_view_lut_size, UVec3::splat(128));
        assert_eq!(now.sky_max_samples, 1);
        let usual = AtmosphereSettings::default();
        assert!(is_same(Some(&within_reach(&usual)), Some(&usual)));
        let light = AtmosphereEnvironmentMapLight {
            size: UVec2::splat(4096),
            ..AtmosphereEnvironmentMapLight::default()
        };
        assert_eq!(light_within_reach(&light).size, UVec2::splat(512));
    }
}
