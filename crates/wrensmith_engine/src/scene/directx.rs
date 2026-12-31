// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Tells the user what Bevy 0.20 draws wrong with DirectX 12.
//!
//! naga 30 writes the shaders, and gives some of them the wrong number of a thing or of a point:
//! <https://github.com/gfx-rs/wgpu/issues/4564>. wgpu 31 has the repair. A test in `tests/it/sprites.rs`
//! fails when this can go.

use bevy::app::{App, Update};
use bevy::ecs::change_detection::{Res, ResMut};
use bevy::ecs::query::With;
use bevy::ecs::system::Query;
use bevy::mesh::morph::MeshMorphWeights;
use bevy::render::renderer::RenderAdapterInfo;
use bevy::sprite::Sprite;
use wgpu::Backend;
use wrensmith_link::message::ReasonCode;

use super::Problems;
use crate::trouble::Trouble;

const TEXT: &str = "This computer draws with DirectX 12, and Bevy 0.20 has a fault there. Sprites and \
                    outlines can be missing or in the wrong place, and a model that changes its shape \
                    can keep its old one. The scene is right, but the game has the same fault on such a \
                    computer. A newer driver for the graphics card can bring Vulkan, which draws all of \
                    it right.";

pub(super) fn add_to(app: &mut App) {
    app.add_systems(Update, warn_of_wrong_shapes);
}

fn warn_of_wrong_shapes(
    card: Option<Res<RenderAdapterInfo>>,
    sprites: Query<(), With<Sprite>>,
    models: Query<(), With<MeshMorphWeights>>,
    mut problems: ResMut<Problems>,
) {
    if let Some(card) = card {
        let is_hit = is_hit(sprites.iter().count(), !models.is_empty());
        warn(&mut problems, card.backend, is_hit);
    }
}

/// The first sprite is always right. Outlines come from add-ons, which this view does not have.
const fn is_hit(sprites: usize, has_moving_shape: bool) -> bool {
    sprites > 1 || has_moving_shape
}

fn warn(problems: &mut Problems, backend: Backend, is_hit: bool) {
    if backend == Backend::Dx12 && is_hit {
        // A scene hears of it once.
        problems.add(None, Trouble::new(ReasonCode::WrongWithDirectX12, TEXT));
    }
}

#[cfg(test)]
mod tests {
    use wrensmith_link::message::Event;

    use super::*;

    fn told(backend: Backend, sprites: usize, has_moving_shape: bool) -> usize {
        let mut problems = Problems::default();
        for _round in 0..2 {
            warn(&mut problems, backend, is_hit(sprites, has_moving_shape));
        }
        let is_it = |event: &&Event| {
            matches!(event, Event::Problem { reason: Some(reason), .. }
                if reason.code == ReasonCode::WrongWithDirectX12)
        };
        problems.waiting().filter(is_it).count()
    }

    #[test]
    fn only_what_directx_12_draws_wrong_is_told_and_once() {
        assert_eq!(told(Backend::Dx12, 2, false), 1);
        assert_eq!(told(Backend::Dx12, 0, true), 1);
        assert_eq!(told(Backend::Dx12, 2, true), 1);
        assert_eq!(told(Backend::Dx12, 1, false), 0);
        for backend in [Backend::Vulkan, Backend::Metal] {
            assert_eq!(told(backend, 2, true), 0);
        }
    }
}
