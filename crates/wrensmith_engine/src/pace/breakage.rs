// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use bevy::ecs::resource::Resource;
use bevy::render::error_handler::{ErrorType, RenderError};
use wrensmith_link::Trouble;
use wrensmith_link::message::ReasonCode;

use crate::start::explain;

/// Why the engine cannot draw any more, for the user.
#[derive(Debug, Resource)]
pub(crate) struct Breakage(pub(super) Trouble);

impl Breakage {
    pub(crate) fn of(error: &RenderError) -> Self {
        Self(explain(match error.ty {
            ErrorType::OutOfMemory => ReasonCode::GraphicsMemoryFull,
            ErrorType::Internal => ReasonCode::ShaderRefused,
            _ => ReasonCode::GraphicsFailed,
        }))
    }
}
