// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The size of letters. Bevy draws each one as large as it is into a picture that all share, and
//! that picture grows without a limit until the graphics card refuses it.

use bevy::app::{App, PostUpdate};
use bevy::camera::CameraUpdateSystems;
use bevy::ecs::change_detection::{DetectChanges as _, Ref, Res, ResMut};
use bevy::ecs::query::With;
use bevy::ecs::schedule::IntoScheduleConfigs as _;
use bevy::ecs::system::{Query, Single};
use bevy::sprite::update_text2d_layout;
use bevy::text::{FontSize, RemSize, TextFont};
use bevy::window::{PrimaryWindow, Window};
use wrensmith_link::message::ReasonCode;

use super::Files;
use super::problems::Problems;
use crate::trouble::Trouble;

/// The largest letters. A screen shows one of them.
const LARGEST: f32 = 1024.0;

/// The largest letters in points of the screen. The widest signs are eight times as wide as high,
/// and 16384 is the longest side of a picture on most graphics cards.
const LARGEST_DRAWN: f32 = 2048.0;

pub(super) fn add_to(app: &mut App) {
    let limit = limit_letters
        .after(CameraUpdateSystems)
        .before(update_text2d_layout);
    app.init_resource::<RemSize>()
        .add_systems(PostUpdate, limit);
}

fn limit_letters(
    mut letters: Query<&mut TextFont>,
    window: Single<Ref<Window>, With<PrimaryWindow>>,
    whole: Res<RemSize>,
    files: Res<Files>,
    mut problems: ResMut<Problems>,
) {
    // A size can depend on the one of the view.
    let is_new_view = window.is_changed();
    let (view, scale) = (window.resolution.size(), window.resolution.scale_factor());
    let largest = LARGEST.min(LARGEST_DRAWN / scale);
    for mut letters in &mut letters {
        if !is_new_view && !letters.is_changed() {
            continue;
        }
        let size = letters.font_size.eval(view, *whole);
        // A size that is no number is too large as well.
        if (0.0..=largest).contains(&size) {
            continue;
        }
        letters.font_size = FontSize::Px(if size < 0.0 { 0.0 } else { largest });
        let text = format!(
            "The letters of a text are too large. The view shows them with a size of {largest}. \
             The scene keeps its own."
        );
        let trouble = Trouble::new(ReasonCode::TextTooLarge, text);
        problems.add(files.loading().shown(), trouble.with(&largest.to_string()));
    }
}
