// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The line around what is selected.
//!
//! Bevy 0.20 has no outline. A second camera sees only the selected things, wherever they stand, each
//! mesh in the colour of its thing, and an effect of ours turns its picture into lines. All pieces of that are Bevy's: a layer, a
//! camera that adds to the picture of another one, and a material for the whole screen. The camera
//! rests while nothing is selected.

use std::collections::HashSet;

use bevy::app::{App, PostUpdate};
use bevy::asset::embedded_asset;
use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::RenderLayers;
use bevy::camera::{
    Camera, Camera2d, Camera3d, CameraMainTextureUsages, CameraOutputMode, CameraUpdateSystems,
    ClearColorConfig, Projection, RenderTarget,
};
use bevy::color::{Color, ColorToComponents as _};
use bevy::core_pipeline::fullscreen_material::{FullscreenMaterial, FullscreenMaterialPlugin};
use bevy::core_pipeline::schedule::{Core2d, Core2dSystems};
use bevy::core_pipeline::tonemapping::{Tonemapping, tonemapping};
use bevy::ecs::change_detection::{DetectChanges, DetectChangesMut as _, Ref, Res};
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::query::{Added, Changed, Has, Or, With, Without};
use bevy::ecs::schedule::{IntoScheduleConfigs as _, ScheduleConfigs, ScheduleLabel};
use bevy::ecs::system::{BoxedSystem, Commands, EntityCommands, Query};
use bevy::math::Vec4;
use bevy::mesh::Mesh3d;
use bevy::render::RenderApp;
use bevy::render::extract_component::ExtractComponent;
use bevy::render::render_resource::{BlendState, ShaderType, TextureUsages};
use bevy::shader::ShaderRef;
use bevy::transform::components::Transform;

use super::body::Bodies;
use super::{SelectedHere, Twin};
use crate::show::{Helper, Samples};
use crate::view::ViewCamera;

/// Only selected things are on this layer. Bevy's handles are on layer 15.
pub(crate) const LAYER: usize = 30;

/// The colour of the line in the design.
pub(crate) const COLOUR: Color = Color::srgb(1.0, 0.6, 0.15);

/// What lies around each line, so that it also shows on something light or orange.
pub(crate) const EDGE: Color = Color::srgba(0.0, 0.0, 0.0, 0.9);

const SHADER: &str = "embedded://wrensmith_engine/select/outline.wesl";

pub(super) fn add_to(app: &mut App) {
    embedded_asset!(app, "outline.wesl");
    app.add_plugins((
        FullscreenMaterialPlugin::<DeepOutline>::default(),
        FullscreenMaterialPlugin::<FlatOutline>::default(),
    ))
    .add_systems(
        PostUpdate,
        (put_on_layer, see_selection)
            .chain()
            .before(CameraUpdateSystems),
    );
}

/// How the line looks, for a view with depth.
#[derive(Clone, Component, Copy, Debug, Default, ExtractComponent, PartialEq, ShaderType)]
#[extract_app(RenderApp)]
pub(crate) struct DeepOutline {
    line: Vec4,
    edge: Vec4,
    width: f32,
    edge_width: f32,
    /// Whether another colour means another thing.
    has_numbers: u32,
    /// Whether the things show too, with only the dark edge around them.
    keeps_things: u32,
}

/// The same for a flat view, which Bevy draws in steps of its own.
#[derive(Clone, Component, Copy, Debug, Default, ExtractComponent, PartialEq, ShaderType)]
#[extract_app(RenderApp)]
struct FlatOutline {
    line: Vec4,
    edge: Vec4,
    width: f32,
    edge_width: f32,
    has_numbers: u32,
    /// Whether the things show too, with only the dark edge around them.
    keeps_things: u32,
}

impl DeepOutline {
    /// The line is as wide on a fine screen as on any other.
    fn new(scale: f32) -> Self {
        Self {
            line: COLOUR.to_linear().to_vec4(),
            edge: EDGE.to_linear().to_vec4(),
            width: (1.5 * scale).max(1.0),
            edge_width: (0.75 * scale).max(1.0),
            has_numbers: 1,
            keeps_things: 0,
        }
    }

    /// Only a dark edge, around things that show in their own colours. The camera has to add its
    /// picture with colours that are multiplied already.
    pub(crate) fn edge_only(scale: f32) -> Self {
        Self {
            keeps_things: 1,
            ..Self::new(scale)
        }
    }
}

impl From<DeepOutline> for FlatOutline {
    fn from(deep: DeepOutline) -> Self {
        let DeepOutline {
            line,
            edge,
            width,
            edge_width,
            ..
        } = deep;
        Self {
            line,
            edge,
            width,
            edge_width,
            // A picture has many colours of its own.
            has_numbers: 0,
            keeps_things: 0,
        }
    }
}

impl FullscreenMaterial for DeepOutline {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
}

impl FullscreenMaterial for FlatOutline {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn schedule() -> impl ScheduleLabel + Clone {
        Core2d
    }

    fn schedule_configs(system: ScheduleConfigs<BoxedSystem>) -> ScheduleConfigs<BoxedSystem> {
        system
            .in_set(Core2dSystems::PostProcess)
            .before(tonemapping)
    }
}

/// Something on the layer of the outline, with the layers that the scene gave it.
#[derive(Component, Debug)]
pub(crate) struct Outlined(pub(crate) Option<RenderLayers>);

type OtherLayers = (With<Outlined>, Changed<RenderLayers>);

pub(super) type NewParts = (Or<(Added<Aabb>, Changed<ChildOf>)>, Without<Twin>);

/// Puts each part of what is selected on the layer, and takes everything else off. A mesh in a view
/// with depth has a twin there.
fn put_on_layer(
    selected: SelectedHere,
    bodies: Bodies,
    new: Query<(), NewParts>,
    changed: Query<(Entity, &RenderLayers), OtherLayers>,
    outlined: Query<(Entity, &Outlined)>,
    all: Query<(Option<&RenderLayers>, Has<Mesh3d>)>,
    mut commands: Commands,
) {
    let layer = RenderLayers::layer(LAYER);
    for (entity, now) in &changed {
        // An edit of the scene gave it other layers.
        if !now.intersects(&layer) {
            commands
                .entity(entity)
                .insert((Outlined(Some(now.clone())), now.union(&layer)));
        }
    }
    if !selected.is_changed() && new.is_empty() {
        return;
    }
    let things = selected.entities();
    let wanted = things.flat_map(|thing| bodies.parts(thing));
    let wanted: HashSet<Entity> = wanted
        .filter(|part| all.get(*part).is_ok_and(|(_, is_mesh)| !is_mesh))
        .collect();
    for (entity, Outlined(before)) in &outlined {
        if !wanted.contains(&entity) {
            let mut entity = commands.entity(entity);
            entity.remove::<Outlined>();
            match before {
                Some(before) => entity.insert(before.clone()),
                None => entity.remove::<RenderLayers>(),
            };
        }
    }
    let mut wanted: Vec<Entity> = wanted.into_iter().collect();
    wanted.sort_unstable();
    for entity in wanted.into_iter().filter(|part| !outlined.contains(*part)) {
        let before = all.get(entity).ok().and_then(|(layers, _)| layers.cloned());
        let now = before.clone().unwrap_or_default().union(&layer);
        commands.entity(entity).insert((Outlined(before), now));
    }
}

/// The camera that sees only what is selected.
#[derive(Component, Debug)]
struct SelectionCamera;

type Watched = (
    Ref<'static, Camera>,
    Ref<'static, Transform>,
    Ref<'static, Projection>,
    Option<Ref<'static, RenderTarget>>,
    Has<Camera2d>,
);

type Follower = (
    Entity,
    &'static mut Camera,
    &'static mut Transform,
    &'static mut Projection,
    Has<Camera2d>,
);

type ShowsLine = Or<(With<Outlined>, With<Twin>)>;

/// Lets the second camera stand where the first one stands, while something is selected.
fn see_selection(
    views: Query<Watched, With<ViewCamera>>,
    mut followers: Query<Follower, (With<SelectionCamera>, Without<ViewCamera>)>,
    outlined: Query<(), ShowsLine>,
    samples: Res<Samples>,
    mut commands: Commands,
) {
    let Ok((view, view_place, view_lens, target, view_is_flat)) = views.single() else {
        return;
    };
    let is_needed = !outlined.is_empty() || samples.are_needed(view_is_flat, &view_lens);
    let is_active = view.is_active && is_needed;
    let Ok((entity, mut camera, mut place, mut lens, is_flat)) = followers.single_mut() else {
        if is_active {
            let mut follower = commands.spawn((
                (SelectionCamera, Helper),
                adding_camera(),
                *view_place,
                Projection::clone(&view_lens),
                RenderLayers::layer(LAYER),
                Tonemapping::None,
                // Cameras with the same usages and the same target draw into one texture, and only
                // the first one clears it. This one has to see nothing but the selection.
                CameraMainTextureUsages::default().with(TextureUsages::COPY_DST),
            ));
            if view_is_flat {
                follower.insert(Camera2d);
            } else {
                follower.insert(Camera3d::default());
            }
            draw_into(&mut follower, target.as_deref(), view_is_flat);
        }
        return;
    };
    if is_flat != view_is_flat {
        // The next round makes one of the other kind.
        commands.entity(entity).despawn();
        return;
    }
    if camera.is_active != is_active {
        camera.is_active = is_active;
    }
    place.set_if_neq(*view_place);
    if view_lens.is_changed() {
        *lens = Projection::clone(&view_lens);
    }
    if target.as_ref().is_some_and(DetectChanges::is_changed) {
        draw_into(&mut commands.entity(entity), target.as_deref(), is_flat);
    }
}

/// A camera that puts its picture over the one that is there.
fn adding_camera() -> Camera {
    Camera {
        order: 1,
        clear_color: ClearColorConfig::Custom(Color::NONE),
        output_mode: CameraOutputMode::Write {
            blend_state: Some(BlendState::ALPHA_BLENDING),
            clear_color: ClearColorConfig::None,
        },
        ..Camera::default()
    }
}

/// Returns how many pixels a unit of the interface has.
pub(crate) const fn scale_of(target: Option<&RenderTarget>) -> f32 {
    match target {
        Some(RenderTarget::Image(image)) => image.scale_factor,
        _ => 1.0,
    }
}

fn draw_into(follower: &mut EntityCommands<'_>, target: Option<&RenderTarget>, is_flat: bool) {
    let scale = scale_of(target);
    if let Some(target) = target {
        follower.insert(target.clone());
    }
    let outline = DeepOutline::new(scale);
    if is_flat {
        follower.insert(FlatOutline::from(outline));
    } else {
        follower.insert(outline);
    }
}
