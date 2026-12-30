// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use bevy::ecs::resource::Resource;
use bevy::render::error_handler::{ErrorType, RenderError};
use wrensmith_link::message::ReasonCode;

use crate::trouble::Trouble;

/// Why the engine cannot draw any more, for the user.
#[derive(Debug, Resource)]
pub(crate) struct Breakage(pub(super) Trouble);

impl Breakage {
    pub(crate) fn of(error: &RenderError) -> Self {
        Self(match error.ty {
            ErrorType::OutOfMemory => Trouble::new(
                ReasonCode::GraphicsMemoryFull,
                "The graphics card has no memory left for this scene, so the view stopped.",
            ),
            _ => Trouble::new(
                ReasonCode::GraphicsFailed,
                "The graphics card refused to draw this scene, so the view stopped.",
            ),
        })
    }
}
