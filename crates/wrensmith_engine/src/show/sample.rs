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

use super::{Helper, Plain, Shown};
use crate::pace::Redraw;
use crate::scene::{Files, ShownScene};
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

    /// Lets the scene go first. What it needs from now on must not count as something of the sample, see
    /// `picture/pipelines.rs`. The lens keeps waiting, so the sample comes back when the view rests again.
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
    (shown, files): (Res<Shown>, Res<Files>),
    mut redraw: ResMut<Redraw>,
    mut samples: ResMut<Samples>,
) {
    let Ok((lens, is_flat)) = views.single() else {
        return;
    };
    if samples.waiting.is_empty() {
        return;
    }
    let now = Lens::of(is_flat, &lens);
    // `Coming` knows what has a shape. The files know the rest, such as a material.
    let has_news = scene.is_changed()
        || shown.is_changed()
        || samples.now.is_some_and(|drawn| drawn != now)
        || coming.has_any()
        || files.loading().scene_waits();
    if has_news {
        samples.step_aside();
    }
    if has_news || !redraw.rests() || lens.is_changed() {
        return;
    }
    if samples.step(now) {
        redraw.ask();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    use bevy::app::{App, First};
    use bevy::world_serialization::WorldSerializationPlugin;

    use super::{Lens, Samples, Shown, go_on};
    use crate::desk;
    use crate::pace::Redraw;
    use crate::scene::{Files, add, close_all, opened};

    /// An engine that draws nothing, in which the samples are begun whenever they can.
    fn with_samples() -> App {
        let mut app = desk::app();
        app.add_plugins(WorldSerializationPlugin)
            .init_resource::<Shown>()
            .insert_resource(Samples {
                waiting: [Lens::Flat, Lens::Straight, Lens::Deep].into(),
                now: None,
            })
            .insert_resource(Redraw::at_rest())
            .add_systems(First, go_on);
        app
    }

    fn is_drawn(app: &mut App) -> bool {
        app.update();
        app.world().resource::<Samples>().are_drawn()
    }

    #[test]
    fn a_scene_that_opens_meanwhile_goes_first() {
        let mut app = with_samples();
        for _ in 0..2 {
            close_all(app.world_mut());
            add(app.world_mut(), opened(&desk::scene(), "#Thing"));
            assert!(!is_drawn(&mut app), "the scene is new");
            assert!(is_drawn(&mut app), "the scene is there");
        }
    }

    /// A mesh can be there long before the material that it names.
    #[test]
    fn a_material_that_comes_later_goes_first_too() {
        let mut app = with_samples();
        add(app.world_mut(), opened(&desk::scene(), "#Thing"));
        app.update();
        let waits = Arc::new(AtomicBool::new(false));
        let answer = Arc::clone(&waits);
        let files = app.world().resource::<Files>().clone();
        let answer = Arc::new(move || answer.load(Ordering::Relaxed));
        files.loading().ask_whether_it_waits(answer);
        assert!(is_drawn(&mut app), "the scene is there");
        waits.store(true, Ordering::Relaxed);
        assert!(!is_drawn(&mut app), "a file is not there");
        assert!(!is_drawn(&mut app), "and it still is not");
        waits.store(false, Ordering::Relaxed);
        assert!(is_drawn(&mut app));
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
