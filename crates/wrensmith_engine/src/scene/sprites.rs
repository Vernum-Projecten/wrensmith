// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Tells the user about a fault of Bevy 0.20 that makes sprites go missing with DirectX 12.

use bevy::app::{App, Update};
use bevy::ecs::change_detection::{Res, ResMut};
use bevy::ecs::query::With;
use bevy::ecs::system::Query;
use bevy::render::renderer::RenderAdapterInfo;
use bevy::sprite::Sprite;
use wgpu::Backend;
use wrensmith_link::message::ReasonCode;

use super::Problems;
use crate::trouble::Trouble;

const TEXT: &str = "This computer draws with DirectX 12. Bevy 0.20 then leaves sprites out or puts \
                    them in the wrong place, in the view and in a game. The scene itself is right. \
                    Vulkan does not have this fault, and Bevy takes it when the driver of the \
                    graphics card has it.";

pub(super) fn add_to(app: &mut App) {
    app.add_systems(Update, warn_of_missing_sprites);
}

/// The shader of sprites counts the number of a sprite twice, so only the first one is right.
/// <https://github.com/bevyengine/bevy/issues/26509>
fn warn_of_missing_sprites(
    card: Option<Res<RenderAdapterInfo>>,
    sprites: Query<(), With<Sprite>>,
    mut problems: ResMut<Problems>,
) {
    if let Some(card) = card {
        warn(&mut problems, card.backend, sprites.iter().count());
    }
}

fn warn(problems: &mut Problems, backend: Backend, sprites: usize) {
    if backend == Backend::Dx12 && sprites > 1 {
        // A scene hears of it once.
        problems.add(None, Trouble::new(ReasonCode::SpritesMisplaced, TEXT));
    }
}

#[cfg(test)]
mod tests {
    use wrensmith_link::message::Event;

    use super::*;

    fn told(backend: Backend, sprites: usize) -> usize {
        let mut problems = Problems::default();
        for _round in 0..2 {
            warn(&mut problems, backend, sprites);
        }
        let is_it = |event: &&Event| {
            matches!(event, Event::Problem { reason: Some(reason), .. }
                if reason.code == ReasonCode::SpritesMisplaced)
        };
        problems.waiting().filter(is_it).count()
    }

    #[test]
    fn only_several_sprites_with_directx_12_are_told_once() {
        assert_eq!(told(Backend::Dx12, 2), 1);
        assert_eq!(told(Backend::Dx12, 1), 0);
        assert_eq!(told(Backend::Vulkan, 2), 0);
        assert_eq!(told(Backend::Metal, 2), 0);
    }
}
