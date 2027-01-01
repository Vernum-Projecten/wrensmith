// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Parts that Bevy can read, and does not list as components.

#![cfg_attr(
    not(any(
        feature = "bevy_camera",
        feature = "bevy_core_pipeline",
        feature = "bevy_pbr",
        feature = "bevy_post_process",
        feature = "bevy_text",
        feature = "pan_orbit_camera",
    )),
    expect(dead_code, reason = "a game without such a part")
)]

use bevy::app::App;
use bevy::ecs::component::Component;
use bevy::ecs::reflect::ReflectComponent;
use bevy::reflect::std_traits::ReflectDefault;
use bevy::reflect::{GetTypeRegistration, Reflect, TypePath};

#[cfg_attr(
    not(any(
        feature = "bevy_audio",
        feature = "bevy_camera",
        feature = "bevy_core_pipeline",
        feature = "bevy_pbr",
        feature = "bevy_post_process",
        feature = "bevy_text",
        feature = "pan_orbit_camera",
    )),
    expect(unused_variables, reason = "a game without such a part")
)]
pub(super) fn add_to(app: &mut App) {
    // Bevy says that it is a component, and lists no type with another one inside.
    #[cfg(feature = "bevy_audio")]
    app.register_type::<bevy::audio::AudioPlayer>();
    #[cfg(feature = "bevy_camera")]
    with_start::<bevy::camera::visibility::NoAutoAabb>(app);
    #[cfg(feature = "bevy_core_pipeline")]
    with_start::<bevy::core_pipeline::oit::OrderIndependentTransparencySettings>(app);
    #[cfg(feature = "bevy_pbr")]
    {
        // Bevy panics for a decal without this plugin, which the server of a game leaves out.
        if app.is_plugin_added::<bevy::pbr::decal::ForwardDecalPlugin>() {
            component::<bevy::pbr::decal::ForwardDecal>(app);
        }
        with_start::<bevy::pbr::AtmosphereSettings>(app);
    }
    #[cfg(feature = "bevy_post_process")]
    with_start::<bevy::post_process::effect_stack::LensDistortion>(app);
    #[cfg(feature = "bevy_text")]
    {
        with_start::<bevy::text::Underline>(app);
        with_start::<bevy::text::Strikethrough>(app);
    }
    #[cfg(feature = "pan_orbit_camera")]
    {
        use bevy::camera_controller::pan_orbit_camera as camera;
        with_start::<camera::controller::component::PanOrbitCamera>(app);
        with_start::<camera::extensions::independent_skybox::IndependentSkybox>(app);
    }
    #[cfg(feature = "pan_orbit_gizmo")]
    with_start::<
        bevy::camera_controller::pan_orbit_camera::extensions::anchor_indicator::AnchorIndicator,
    >(app);
}

/// Adds a part with its start value, so that a file can leave out values.
fn with_start<T: Component + Default + GetTypeRegistration + Reflect + TypePath>(app: &mut App) {
    component::<T>(app);
    app.register_type_data::<T, ReflectDefault>();
}

fn component<T: Component + GetTypeRegistration + Reflect + TypePath>(app: &mut App) {
    app.register_type::<T>()
        .register_type_data::<T, ReflectComponent>();
}
