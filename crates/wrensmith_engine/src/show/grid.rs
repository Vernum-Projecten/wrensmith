// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The grid on the ground.
//!
//! Bevy has `InfiniteGridPlugin`, in a crate that also brings sound and the interface of games
//! into every program that uses it. On Linux the engine would then need the sound library of the
//! system. So its shader is here, as a material.

use bevy::app::{App, Startup, Update};
use bevy::asset::{Asset, Assets, RenderAssetUsages, embedded_asset};
use bevy::camera::Camera3d;
use bevy::camera::visibility::{NoFrustumCulling, Visibility};
use bevy::color::{Color, LinearRgba};
use bevy::ecs::change_detection::{Res, ResMut};
use bevy::ecs::component::Component;
use bevy::ecs::query::With;
use bevy::ecs::system::{Commands, Query};
use bevy::gizmos::transform_gizmo::{COLOR_X, COLOR_Y, COLOR_Z};
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::material::AlphaMode;
use bevy::math::Vec3;
use bevy::mesh::{Mesh, Mesh3d, MeshVertexBufferLayoutRef, PrimitiveTopology};
use bevy::pbr::wireframe::NoWireframe;
use bevy::pbr::{Material, MaterialPipeline, MaterialPipelineKey, MaterialPlugin, MeshMaterial3d};
use bevy::reflect::TypePath;
use bevy::render::render_resource::{
    AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
};
use bevy::shader::ShaderRef;

use super::{Helper, Shown};
use crate::view::ViewCamera;

const SHADER: &str = "embedded://wrensmith_engine/show/grid.wesl";

pub(super) fn add_to(app: &mut App) {
    embedded_asset!(app, "grid.wesl");
    app.add_plugins(MaterialPlugin::<GridLook>::default())
        .add_systems(Startup, lay)
        .add_systems(Update, show);
}

/// The colours of the grid.
#[derive(Clone, Debug, ShaderType)]
struct Colours {
    x_axis: LinearRgba,
    y_axis: LinearRgba,
    z_axis: LinearRgba,
    small: LinearRgba,
    large: LinearRgba,
}

/// How the grid looks.
#[derive(AsBindGroup, Asset, Clone, Debug, TypePath)]
pub(crate) struct GridLook {
    #[uniform(0)]
    colours: Colours,
}

impl Material for GridLook {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }

    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    fn specialize(
        _: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        _: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let place = Mesh::ATTRIBUTE_POSITION.at_shader_location(0);
        descriptor.vertex.buffers = vec![layout.0.get_layout(&[place])?];
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

#[derive(Component, Debug)]
struct Grid;

fn lay(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut looks: ResMut<Assets<GridLook>>,
) {
    // In the places of the screen, where the whole view goes from -1 to 1.
    let triangle = vec![
        Vec3::new(-1.0, -1.0, 0.0),
        Vec3::new(3.0, -1.0, 0.0),
        Vec3::new(-1.0, 3.0, 0.0),
    ];
    let mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    );
    let mesh = mesh.with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, triangle);
    let grey = |light, strength| Color::srgba(light, light, light, strength).to_linear();
    let look = GridLook {
        colours: Colours {
            // The handles have these, and Bevy lets nobody choose them.
            x_axis: COLOR_X.to_linear(),
            y_axis: COLOR_Y.to_linear(),
            z_axis: COLOR_Z.to_linear(),
            small: grey(0.5, 0.35),
            large: grey(0.6, 0.6),
        },
    };
    commands.spawn((
        Grid,
        Helper,
        Mesh3d(meshes.add(mesh)),
        MeshMaterial3d(looks.add(look)),
        Visibility::Hidden,
        NoFrustumCulling,
        NoWireframe,
        NotShadowCaster,
        NotShadowReceiver,
    ));
}

/// Shows the grid in a view with depth. A flat scene has no ground.
fn show(
    shown: Res<Shown>,
    views: Query<(), (With<ViewCamera>, With<Camera3d>)>,
    mut grids: Query<&mut Visibility, With<Grid>>,
) {
    let wanted = if shown.grid && !views.is_empty() {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    for mut visible in &mut grids {
        if *visible != wanted {
            *visible = wanted;
        }
    }
}
