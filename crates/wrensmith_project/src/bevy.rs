// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The Bevy that this Wrensmith works with.
//!
//! The templates and the check of an opened project both take the version from here.

use semver::Version;

/// The version of Bevy that a new project gets. One minor version is supported at a time.
pub const SUPPORTED: Version = Version::new(0, 20, 1);

/// The oldest Rust that can build this Bevy, from `rust-version` in its `Cargo.toml`.
pub const RUST: Version = Version::new(1, 97, 1);

/// The crates that `bevy` 0.20 is made of, from the dependencies of `bevy_internal` 0.20.1.
///
/// Other crates have names like these too, such as `bevy_egui`, and those are not Bevy.
pub(crate) const PARTS: [&str; 59] = [
    "bevy_internal",
    "bevy-settings",
    "bevy_a11y",
    "bevy_android",
    "bevy_animation",
    "bevy_anti_alias",
    "bevy_app",
    "bevy_asset",
    "bevy_audio",
    "bevy_camera",
    "bevy_camera_controller",
    "bevy_clipboard",
    "bevy_color",
    "bevy_core_pipeline",
    "bevy_curve",
    "bevy_derive",
    "bevy_dev_tools",
    "bevy_diagnostic",
    "bevy_ecs",
    "bevy_extract",
    "bevy_feathers",
    "bevy_gilrs",
    "bevy_gizmos",
    "bevy_gizmos_render",
    "bevy_gltf",
    "bevy_image",
    "bevy_input",
    "bevy_input_focus",
    "bevy_light",
    "bevy_log",
    "bevy_material",
    "bevy_math",
    "bevy_mesh",
    "bevy_pbr",
    "bevy_picking",
    "bevy_platform",
    "bevy_post_process",
    "bevy_ptr",
    "bevy_reflect",
    "bevy_remote",
    "bevy_render",
    "bevy_scene",
    "bevy_shader",
    "bevy_shape",
    "bevy_solari",
    "bevy_sprite",
    "bevy_sprite_render",
    "bevy_state",
    "bevy_tasks",
    "bevy_text",
    "bevy_time",
    "bevy_transform",
    "bevy_ui",
    "bevy_ui_render",
    "bevy_ui_widgets",
    "bevy_utils",
    "bevy_window",
    "bevy_winit",
    "bevy_world_serialization",
];
