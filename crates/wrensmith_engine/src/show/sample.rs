// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the first click needs, made while the scene opens.
//!
//! Bevy makes the programs of the graphics card when something is drawn for the first time, and on
//! Windows that takes a while. So the cameras of the selection and of the handles draw a mesh
//! without a size until the view rests for the first time.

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

/// The lenses through which no view rested yet.
#[derive(Debug, Default, Resource)]
pub(crate) struct Samples(HashSet<Lens>);

impl Samples {
    /// Whether the cameras that help draw now, although they may have nothing to show.
    pub(crate) fn are_needed(&self, is_flat: bool, lens: &Projection) -> bool {
        self.0.contains(&Lens::of(is_flat, lens))
    }
}

pub(super) fn add_to(app: &mut App) {
    app.init_resource::<Samples>();
    if app.get_sub_app(RenderApp).is_some() {
        app.insert_resource(Samples([Lens::Flat, Lens::Straight, Lens::Deep].into()))
            .add_systems(Startup, lay)
            .add_systems(First, finish);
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

/// Ends it for a lens when everything is drawn.
fn finish(
    views: Query<(Ref<Projection>, Has<Camera2d>), With<ViewCamera>>,
    redraw: Res<Redraw>,
    mut samples: ResMut<Samples>,
) {
    for (lens, is_flat) in &views {
        if redraw.rests() && !lens.is_changed() && samples.are_needed(is_flat, &lens) {
            samples.0.remove(&Lens::of(is_flat, &lens));
        }
    }
}
