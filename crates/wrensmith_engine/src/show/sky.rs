// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The sky of real air in the view.
//!
//! In a game, the camera has to ask for the sky and for its light. The cameras of a scene never draw here, so the
//! camera of the view asks in the same way as the first one of the scene does.

use bevy::app::{App, Update};
use bevy::camera::{Camera, Camera3d, Hdr};
use bevy::ecs::change_detection::{Res, ResMut};
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::query::With;
use bevy::ecs::system::{Commands, Query};
use bevy::light::{Atmosphere, AtmosphereEnvironmentMapLight};
use bevy::math::{UVec2, UVec3};
use bevy::pbr::AtmosphereSettings;
use bevy::reflect::PartialReflect;

use super::Shown;
use crate::pace::Redraw;
use crate::view::ViewCamera;

pub(super) fn add_to(app: &mut App) {
    app.add_systems(Update, show);
}

/// How a camera of the scene shows the sky in the game.
#[derive(Clone, Component)]
pub(crate) struct SkyInGame(pub(crate) AtmosphereSettings);

/// The light of the sky that a camera of the scene has in the game.
#[derive(Clone, Component)]
pub(crate) struct SkyLightInGame(pub(crate) AtmosphereEnvironmentMapLight);

type Eye = (
    Entity,
    &'static Camera,
    Option<&'static AtmosphereSettings>,
    Option<&'static AtmosphereEnvironmentMapLight>,
);

fn show(
    shown: Res<Shown>,
    skies: Query<(), With<Atmosphere>>,
    in_game: Query<(Entity, &Camera, &SkyInGame, Option<&SkyLightInGame>)>,
    views: Query<Eye, (With<ViewCamera>, With<Camera3d>)>,
    mut redraw: ResMut<Redraw>,
    mut commands: Commands,
) {
    let Ok((view, camera, settings, light)) = views.single() else {
        return;
    };
    // Bevy panics for the light of a sky before a camera drew a sky.
    let is_wanted = shown.sky && camera.is_active && !skies.is_empty();
    let first = in_game
        .iter()
        .min_by_key(|(thing, camera, ..)| (camera.order, *thing));
    // Without a camera that asks for it, the view shows the sky that "Add" would give it.
    let (wanted, wanted_light) = match first {
        _ if !is_wanted => (None, None),
        Some((_, _, sky, light)) => (Some(within_reach(&sky.0)), light.map(|it| it.0.clone())),
        None => (
            Some(AtmosphereSettings::default()),
            Some(AtmosphereEnvironmentMapLight::default()),
        ),
    };
    if !is_same(settings, wanted.as_ref()) {
        redraw.ask();
        match wanted {
            Some(wanted) => commands.entity(view).insert(wanted),
            None => commands.entity(view).remove::<(AtmosphereSettings, Hdr)>(),
        };
    }
    let light_is_same = match (light, wanted_light.as_ref()) {
        (Some(now), Some(wanted)) => {
            (
                now.intensity.to_bits(),
                now.size,
                now.affects_lightmapped_mesh_diffuse,
            ) == (
                wanted.intensity.to_bits(),
                wanted.size,
                wanted.affects_lightmapped_mesh_diffuse,
            )
        }
        (None, None) => true,
        _ => false,
    };
    if !light_is_same {
        redraw.ask();
        match wanted_light {
            Some(wanted) => commands.entity(view).insert(wanted),
            None => commands
                .entity(view)
                .remove::<AtmosphereEnvironmentMapLight>(),
        };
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
