// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the first click needs, made as soon as the scene shows.
//!
//! Bevy makes the programs of the graphics card when something is drawn for the first time, and on
//! Windows that takes a while. So when the whole scene is in the view for the first time, the
//! cameras of the selection and of the handles draw a mesh without a size.

use std::collections::HashSet;

use bevy::app::{App, First, Startup};
use bevy::asset::Assets;
use bevy::camera::visibility::{NoFrustumCulling, RenderLayers};
use bevy::camera::{Camera2d, Projection};
use bevy::ecs::change_detection::{DetectChanges as _, Ref, Res, ResMut};
use bevy::ecs::query::{Has, With};
use bevy::ecs::resource::Resource;
use bevy::ecs::system::{Commands, Query};
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::math::Vec3;
use bevy::mesh::{Mesh, Mesh3d};
use bevy::pbr::MeshMaterial3d;
use bevy::pbr::wireframe::NoWireframe;
use bevy::render::RenderApp;
use bevy::shape::Cuboid;
use bevy::transform::components::Transform;

use super::{Helper, Plain};
use crate::pace::Redraw;
use crate::scene::ShownScene;
use crate::select::Coming;
use crate::view::ViewCamera;
use crate::{select, tools};

/// The ways to look for which Bevy makes nearly everything anew.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum Lens {
    Flat,
    Straight,
    Deep,
}

impl Lens {
    const fn of(is_flat: bool, lens: &Projection) -> Self {
        match lens {
            _ if is_flat => Self::Flat,
            Projection::Orthographic(_) => Self::Straight,
            _ => Self::Deep,
        }
    }
}

/// How far that is.
#[derive(Debug, Default, Resource)]
pub(crate) struct Samples {
    /// The lenses through which no whole scene was seen yet.
    waiting: HashSet<Lens>,
    /// The lens for which the sample is drawn now.
    now: Option<Lens>,
}

impl Samples {
    /// Whether the cameras that help draw now, although they may have nothing to show.
    pub(crate) fn are_needed(&self, is_flat: bool, lens: &Projection) -> bool {
        self.now == Some(Lens::of(is_flat, lens))
    }

    /// Whether the sample is drawn now.
    pub(crate) const fn are_drawn(&self) -> bool {
        self.now.is_some()
    }

    /// Lets the scene go first. Something new in it can need programs too, and they would count as those of the
    /// sample. The lens keeps waiting, so the sample comes back when the view rests again.
    const fn step_aside(&mut self) {
        self.now = None;
    }

    /// Goes one step on, when the view rests. Returns whether something has to be drawn for it.
    fn step(&mut self, lens: Lens) -> bool {
        if self.now == Some(lens) {
            self.now = None;
            self.waiting.remove(&lens);
        } else if self.waiting.contains(&lens) {
            self.now = Some(lens);
            return true;
        }
        false
    }
}

pub(super) fn add_to(app: &mut App) {
    app.init_resource::<Samples>();
    if app.get_sub_app(RenderApp).is_some() {
        app.insert_resource(Samples {
            waiting: [Lens::Flat, Lens::Straight, Lens::Deep].into(),
            now: None,
        })
        .add_systems(Startup, lay)
        .add_systems(First, go_on);
    }
}

fn lay(
    mut meshes: ResMut<Assets<Mesh>>,
    mut plains: ResMut<Assets<Plain>>,
    mut commands: Commands,
) {
    commands.spawn((
        Helper,
        Mesh3d(meshes.add(Cuboid::from_length(1.0))),
        MeshMaterial3d(plains.add(Plain::like(None))),
        Transform::from_scale(Vec3::ZERO),
        RenderLayers::from_layers(&[select::LAYER, tools::LAYER]),
        NoFrustumCulling,
        (NotShadowCaster, NotShadowReceiver, NoWireframe),
    ));
}

fn go_on(
    views: Query<(Ref<Projection>, Has<Camera2d>), With<ViewCamera>>,
    coming: Coming,
    scene: Res<ShownScene>,
    mut redraw: ResMut<Redraw>,
    mut samples: ResMut<Samples>,
) {
    let Ok((lens, is_flat)) = views.single() else {
        return;
    };
    if samples.waiting.is_empty() {
        return;
    }
    let has_news = scene.is_changed() || coming.has_any();
    if has_news {
        samples.step_aside();
    }
    if has_news || !redraw.rests() || lens.is_changed() {
        return;
    }
    if samples.step(Lens::of(is_flat, &lens)) {
        redraw.ask();
    }
}

#[cfg(test)]
mod tests {
    use bevy::app::{App, First};
    use bevy::world_serialization::WorldSerializationPlugin;

    use super::{Lens, Samples, go_on};
    use crate::desk;
    use crate::pace::Redraw;
    use crate::scene::{add, close_all, opened};

    /// The app says that the view is still being prepared only while no sample is drawn.
    #[test]
    fn a_scene_that_opens_meanwhile_goes_first() {
        let mut app = desk::app();
        app.add_plugins(WorldSerializationPlugin);
        app.insert_resource(Samples {
            waiting: [Lens::Flat, Lens::Straight, Lens::Deep].into(),
            now: None,
        })
        .insert_resource(Redraw::at_rest())
        .add_systems(First, go_on);
        let is_drawn = |app: &mut App| {
            app.update();
            app.world().resource::<Samples>().are_drawn()
        };
        for _ in 0..2 {
            close_all(app.world_mut());
            add(app.world_mut(), opened(&desk::scene(), "#Thing"));
            assert!(!is_drawn(&mut app), "the scene is new");
            app.insert_resource(Redraw::at_rest());
            assert!(is_drawn(&mut app), "the scene is there");
        }
    }

    #[test]
    fn the_sample_is_drawn_once_for_each_lens() {
        let mut samples = Samples {
            waiting: [Lens::Straight, Lens::Deep].into(),
            now: None,
        };
        assert!(samples.step(Lens::Deep), "the scene is there");
        // The view changes meanwhile, and the first lens has to wait for its next turn.
        assert!(samples.step(Lens::Straight));
        assert!(!samples.step(Lens::Straight));
        assert!(!samples.step(Lens::Straight), "it is ready");
        assert!(samples.step(Lens::Deep));
        assert!(!samples.step(Lens::Deep));
        assert!(!samples.step(Lens::Deep));
        assert!(samples.waiting.is_empty() && samples.now.is_none());
    }
}
