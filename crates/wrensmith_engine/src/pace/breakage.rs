// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use bevy::ecs::resource::Resource;
use bevy::render::error_handler::{ErrorType, RenderError};

/// Why the engine cannot draw any more, for the user.
#[derive(Debug, Resource)]
pub(crate) struct Breakage(pub(super) String);

impl Breakage {
    pub(crate) fn of(error: &RenderError) -> Self {
        let why = match error.ty {
            ErrorType::OutOfMemory => {
                "The graphics card has no memory left for this scene, so the view stopped."
            }
            _ => "The graphics card refused to draw this scene, so the view stopped.",
        };
        Self(why.to_owned())
    }
}
