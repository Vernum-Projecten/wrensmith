// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The parts of Bevy that a file can name only after somebody adds them to the list of types.
//!
//! Cargo tells a library nothing about the features that Bevy has in the same game. So each part stands behind
//! a feature of ours with the name of the one of Bevy, and a game that uses none of them builds none of them.
//! `tools/bevy-values` says when Bevy lists one itself, and then it goes here.

#[cfg(any(feature = "free_camera", feature = "pan_camera"))]
pub mod camera;
#[cfg(feature = "bevy_light")]
pub mod light;
mod listed;
#[cfg(any(
    feature = "bevy_dev_tools",
    feature = "bevy_light",
    feature = "bevy_text",
    feature = "free_camera",
    feature = "pan_camera",
))]
mod own;
#[cfg(feature = "bevy_text")]
mod text;
#[cfg(feature = "bevy_dev_tools")]
mod tools;

use bevy::app::App;

/// Adds the parts of the features that this program has. Call it when every plugin is there.
pub fn add_to(app: &mut App) {
    listed::add_to(app);
    #[cfg(feature = "bevy_light")]
    light::add_to(app);
    #[cfg(feature = "bevy_text")]
    own::add::<text::TextCursorStyle>(app);
    #[cfg(feature = "free_camera")]
    own::add::<camera::free::FreeCamera>(app);
    #[cfg(feature = "pan_camera")]
    own::add::<camera::pan::PanCamera>(app);
    #[cfg(feature = "bevy_dev_tools")]
    own::add::<tools::CameraMovement>(app);
}

/// Each part that stands behind a feature, the feature, and whether this program has it.
pub const FEATURES: &[(&str, &str, bool)] = &[
    (
        "bevy_audio::audio::AudioPlayer<bevy_audio::audio_source::AudioSource>",
        "bevy_audio",
        cfg!(feature = "bevy_audio"),
    ),
    (
        "bevy_camera::visibility::NoAutoAabb",
        "bevy_camera",
        cfg!(feature = "bevy_camera"),
    ),
    (
        "bevy_camera_controller::free_camera::FreeCamera",
        "free_camera",
        cfg!(feature = "free_camera"),
    ),
    (
        "bevy_camera_controller::pan_camera::PanCamera",
        "pan_camera",
        cfg!(feature = "pan_camera"),
    ),
    (
        "bevy_camera_controller::pan_orbit_camera::controller::component::PanOrbitCamera",
        "pan_orbit_camera",
        cfg!(feature = "pan_orbit_camera"),
    ),
    (
        "bevy_camera_controller::pan_orbit_camera::extensions::anchor_indicator::AnchorIndicator",
        "pan_orbit_gizmo",
        cfg!(feature = "pan_orbit_gizmo"),
    ),
    (
        "bevy_camera_controller::pan_orbit_camera::extensions::independent_skybox::IndependentSkybox",
        "pan_orbit_camera",
        cfg!(feature = "pan_orbit_camera"),
    ),
    (
        "bevy_core_pipeline::oit::OrderIndependentTransparencySettings",
        "bevy_core_pipeline",
        cfg!(feature = "bevy_core_pipeline"),
    ),
    (
        "bevy_dev_tools::easy_camera::CameraMovement",
        "bevy_dev_tools",
        cfg!(feature = "bevy_dev_tools"),
    ),
    (
        "bevy_light::atmosphere::Atmosphere",
        "bevy_light",
        cfg!(feature = "bevy_light"),
    ),
    (
        "bevy_light::directional_light::SunDisk",
        "bevy_light",
        cfg!(feature = "bevy_light"),
    ),
    (
        "bevy_light::probe::AtmosphereEnvironmentMapLight",
        "bevy_light",
        cfg!(feature = "bevy_light"),
    ),
    (
        "bevy_pbr::atmosphere::AtmosphereSettings",
        "bevy_pbr",
        cfg!(feature = "bevy_pbr"),
    ),
    (
        "bevy_pbr::decal::forward::ForwardDecal",
        "bevy_pbr",
        cfg!(feature = "bevy_pbr"),
    ),
    (
        "bevy_post_process::effect_stack::lens_distortion::LensDistortion",
        "bevy_post_process",
        cfg!(feature = "bevy_post_process"),
    ),
    (
        "bevy_text::cursor::TextCursorStyle",
        "bevy_text",
        cfg!(feature = "bevy_text"),
    ),
    (
        "bevy_text::text::Strikethrough",
        "bevy_text",
        cfg!(feature = "bevy_text"),
    ),
    (
        "bevy_text::text::Underline",
        "bevy_text",
        cfg!(feature = "bevy_text"),
    ),
];

/// Returns the feature that a part needs, when this program does not have it.
pub(crate) fn missing_feature(part: &str) -> Option<&'static str> {
    let found = FEATURES.iter().find(|(name, ..)| *name == part);
    found.and_then(|(_, feature, is_on)| (!is_on).then_some(*feature))
}
