// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Lets the processor find out which lamps shine on which part of the picture.
//!
//! Bevy 0.20 lets the graphics card do that where it can, and works with the depth that the card measured a
//! few pictures ago. Each round of the main world writes a zero in its place, and only a picture brings it
//! back. A view that draws only when something changed has rounds without a picture. Then Bevy takes 5 m for
//! the depth, and lamps farther away give no light. `docs/research.md` has the places in its source.

use bevy::app::{App, Plugin};
use bevy::light::cluster::GlobalClusterSettings;

/// Switches GPU clustering off. Add it after the plugins of Bevy.
pub(super) struct LampPlugin;

impl Plugin for LampPlugin {
    fn build(&self, _: &mut App) {}

    /// Bevy decides in this phase too, and earlier.
    fn finish(&self, app: &mut App) {
        if let Some(mut settings) = app.world_mut().get_resource_mut::<GlobalClusterSettings>() {
            settings.gpu_clustering = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use bevy::app::App;
    use bevy::ecs::query::With;
    use bevy::light::SpotLight;
    use bevy::light::cluster::Clusters;
    use bevy::transform::components::Transform;
    use bevy::utils::default;
    use wrensmith_link::message::{PixelSize, ViewSize};

    use crate::scene::Files;
    use crate::start::{graphics, plugins};
    use crate::view::{self, ViewCamera};

    /// Returns how deep Bevy looks for lamps in the picture that it just drew.
    fn depth(app: &mut App) -> f32 {
        let world = app.world_mut();
        let mut views = world.query_filtered::<&Clusters, With<ViewCamera>>();
        views.single(world).expect("a view").far
    }

    #[test]
    fn a_lamp_shines_in_the_first_picture_after_rounds_without_one() {
        let (copied, _pictures) = channel();
        let mut app = plugins::app(
            graphics::tests::creation(),
            copied,
            Files::default(),
            |_| {},
        );
        app.finish();
        app.cleanup();
        let size = PixelSize::new(64, 64).and_then(|size| ViewSize::new(size, 1.0));
        view::resize(app.world_mut(), size.expect("a size"));
        // The view looks at the middle of the scene, and the light reaches farther than that.
        app.world_mut().spawn((
            SpotLight {
                range: 20.0,
                ..default()
            },
            Transform::default(),
        ));
        for _ in 0..5 {
            app.update();
        }
        let before = depth(&mut app);
        assert!(before > 20.0, "{before}");
        for _ in 0..3 {
            app.main_mut().run_default_schedule();
        }
        app.update();
        let after = depth(&mut app);
        assert!((after - before).abs() < 0.01, "{before} {after}");
    }
}
