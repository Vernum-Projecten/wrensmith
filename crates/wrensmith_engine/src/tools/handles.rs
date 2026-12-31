// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The handles that move, turn and scale what is selected.
//!
//! They are Bevy's, and they move one thing in the world of Bevy. Here that is a helper in the
//! middle of the selection. What it does becomes an edit of the scene, so a whole drag is one step
//! of undo, and things inside others move right too.

use bevy::app::{App, PostStartup, PostUpdate, Startup};
use bevy::camera::visibility::{RenderLayers, VisibilitySystems};
use bevy::camera::{
    Camera, Camera2d, CameraMainTextureUsages, CameraOutputMode, ClearColorConfig, Projection,
    RenderTarget,
};
use bevy::color::Color;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::ecs::change_detection::{DetectChanges as _, DetectChangesMut as _, Ref, Res, ResMut};
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::query::{Has, Or, With, Without};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs as _, SystemSet};
use bevy::ecs::system::{Commands, Local, Query};
use bevy::ecs::world::World;
use bevy::gizmos::transform_gizmo::{
    TransformGizmoAxis, TransformGizmoCamera, TransformGizmoFocus, TransformGizmoMeshMarker,
    TransformGizmoMode, TransformGizmoPlugin, TransformGizmoRoot, TransformGizmoSettings,
    TransformGizmoSpace, TransformGizmoState, TransformGizmoSystems, effective_space,
    gizmo_rotation,
};
use bevy::gizmos_render::transform_gizmo_render::TransformGizmoRenderPlugin;
use bevy::math::{Quat, Vec3};
use bevy::pbr::wireframe::NoWireframe;
use bevy::render::render_resource::{BlendState, TextureUsages};
use bevy::transform::TransformSystems;
use bevy::transform::components::{GlobalTransform, Transform};
use bevy::transform::systems::{
    mark_dirty_trees, propagate_parent_transforms, sync_simple_transforms,
};
use wrensmith_link::message::{HandleSpace, HandleTool, PathInProject, SelectHow};
use wrensmith_scene::{Author, Gesture, ThingId};

use super::Tools;
use super::hand::Hand;
use super::outside::go_on_outside;
use super::preview;
use super::shift::{Group, Shift, duplicate, remove, shift};
use crate::pace::Redraw;
use crate::scene::{self, SceneCopy, Scenes, split_done};
use crate::select::{self, DeepOutline, Selected};
use crate::show::{Helper, Samples, unit_at};
use crate::view::ViewCamera;

/// How long a handle is, in units of the interface.
const LENGTH: f32 = 90.0;

/// How near the pointer has to be to a handle, in units of the interface. Bevy has 35, which
/// takes many clicks away from what stands beside.
const NEAR: f32 = 10.0;

/// The gestures of the app count from 1. The ones that begin in this engine have this bit.
const OURS: u64 = 1 << 63;

/// The layer of Bevy's handles.
pub(crate) const LAYER: usize = 15;

/// Everything about the handles that has to happen after Bevy moved them.
#[derive(Clone, Debug, Eq, Hash, PartialEq, SystemSet)]
pub(super) struct AfterHandles;

/// The thing that the handles really move.
#[derive(Component, Debug)]
pub(super) struct Pivot;

/// The camera that draws the handles over everything else.
#[derive(Component, Debug)]
struct HandleCamera;

/// A drag that goes on, in a scene that the engine holds. It goes when the app uses `wrensmith_desk`.
#[derive(Debug, Default, Resource)]
struct Dragging {
    now: Option<Drag>,
    /// How many there were.
    count: u64,
}

#[derive(Clone, Debug)]
struct Drag {
    scene: PathInProject,
    group: Group,
    gesture: Gesture,
    /// Whether a copy has to be made before the first move.
    copies: bool,
    /// What was selected before, and the copies that move in its place.
    copied: Option<(Vec<ThingId>, Vec<ThingId>)>,
    done: Option<Shift>,
}

pub(super) fn add_to(app: &mut App) {
    if !app.is_plugin_added::<TransformGizmoRenderPlugin>() {
        // Bevy adds it by itself where there is a graphics card.
        app.add_plugins(TransformGizmoRenderPlugin);
    }
    app.add_plugins(TransformGizmoPlugin)
        .init_resource::<Dragging>()
        .add_systems(Startup, make_pivot)
        .add_systems(PostStartup, take_over)
        .configure_sets(PostUpdate, TransformGizmoSystems.run_if(is_free))
        .add_systems(
            PostUpdate,
            (set_up, place_pivot, see_handles, go_on_outside)
                .chain()
                .before(TransformSystems::Propagate)
                .before(TransformGizmoSystems),
        )
        .add_systems(
            PostUpdate,
            (move_things, face_eye, ask)
                .chain()
                .in_set(AfterHandles)
                .after(TransformGizmoSystems)
                .after(TransformSystems::Propagate)
                .before(VisibilitySystems::UpdateFrusta)
                .before(bevy::app::TransformGizmoRenderStep),
        );
}

/// Whether the pointer is not busy with something else.
fn is_free(hand: Res<Hand>) -> bool {
    matches!(*hand, Hand::Idle | Hand::Handles(_))
}

fn make_pivot(mut commands: Commands) {
    commands.spawn((Pivot, Helper, Transform::default()));
}

type Meshes = Or<(With<TransformGizmoRoot>, With<TransformGizmoMeshMarker>)>;

/// Bevy writes the places of its handles in each round, and its camera looks at a window.
fn take_over(
    meshes: Query<Entity, Meshes>,
    mut cameras: Query<(Entity, &mut Camera, &RenderLayers), Without<ViewCamera>>,
    mut commands: Commands,
) {
    for mesh in &meshes {
        commands.entity(mesh).insert((Helper, NoWireframe));
    }
    for (entity, mut camera, layers) in &mut cameras {
        if layers.intersects(&RenderLayers::layer(LAYER)) {
            // After the line around the selection, which has order 1.
            camera.order = 2;
            camera.is_active = false;
            camera.clear_color = ClearColorConfig::Custom(Color::NONE);
            // What the edges of a handle cover in part is darker already.
            camera.output_mode = CameraOutputMode::Write {
                blend_state: Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                clear_color: ClearColorConfig::None,
            };
            // Neither the view nor the line around the selection has these usages. With the same
            // ones Bevy would let them draw into one texture.
            let own = TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING;
            let own = CameraMainTextureUsages(own);
            // The colours are right as they are, and this is one program less for the card.
            let marks = (HandleCamera, Helper, Tonemapping::None);
            commands.entity(entity).insert((marks, own));
        }
    }
}

fn set_up(tools: Res<Tools>, mut settings: ResMut<TransformGizmoSettings>) {
    if !tools.is_changed() {
        return;
    }
    settings.mode = match tools.tool {
        HandleTool::Turn => TransformGizmoMode::Rotate,
        HandleTool::Scale => TransformGizmoMode::Scale,
        _ => TransformGizmoMode::Translate,
    };
    settings.space = match tools.space {
        HandleSpace::Local => TransformGizmoSpace::Local,
        _ => TransformGizmoSpace::World,
    };
    settings.axis_hit_distance = NEAR;
    // The pointer is free to leave the view, and the app tells of it there too.
    settings.confine_cursor = false;
    let step = |step: f32| tools.snaps.then_some(step);
    settings.snap_translate = step(tools.steps.distance.get());
    settings.snap_rotate = step(tools.steps.angle.get().to_radians());
    settings.snap_scale = step(tools.steps.scale.get());
}

/// Puts the handles into the middle of what is selected, or takes them away.
fn place_pivot(world: &mut World, mut seen: Local<Option<(Vec3, Quat)>>) {
    if world.resource::<Dragging>().now.is_some() || preview::goes_on(world) {
        return;
    }
    let is_wanted = world.resource::<Tools>().tool != HandleTool::Select;
    let mut views = world.query_filtered::<(), (With<ViewCamera>, With<bevy::camera::Camera3d>)>();
    let is_deep = views.iter(world).next().is_some();
    let group = if is_wanted && is_deep {
        let selected = world.resource::<Selected>();
        let scene = scene::in_view(world);
        let things = scene.map_or_else(Vec::new, |scene| selected.of(scene).to_vec());
        (!things.is_empty())
            .then(|| Group::of(world, &things))
            .flatten()
    } else {
        None
    };
    let mut pivots = world.query_filtered::<Entity, With<Pivot>>();
    let Ok(pivot) = pivots.single(world) else {
        return;
    };
    let mut pivot = world.entity_mut(pivot);
    let place = group.map(|group| (group.middle, group.turn));
    if let Some((middle, turn)) = place {
        if let Some(mut now) = pivot.get_mut::<Transform>() {
            now.set_if_neq(Transform::from_translation(middle).with_rotation(turn));
        }
        if !pivot.contains::<TransformGizmoFocus>() {
            pivot.insert(TransformGizmoFocus);
        }
    } else if pivot.contains::<TransformGizmoFocus>() {
        pivot.remove::<TransformGizmoFocus>();
    }
    if *seen != place {
        *seen = place;
        world.resource_mut::<Redraw>().ask();
    }
}

type Seeing = (
    Entity,
    Ref<'static, Camera>,
    &'static GlobalTransform,
    Ref<'static, Projection>,
    Option<Ref<'static, RenderTarget>>,
    Has<Camera2d>,
);

type HandleEye = (Entity, &'static mut Camera, &'static mut Projection);

/// Lets the camera of the handles see what the view sees, and keeps the handles as large as they
/// are, however far away they stand.
fn see_handles(
    views: Query<Seeing, (With<ViewCamera>, Without<HandleCamera>)>,
    marked: Query<(), With<TransformGizmoCamera>>,
    pivots: Query<&Transform, (With<Pivot>, With<TransformGizmoFocus>)>,
    mut cameras: Query<HandleEye, (With<HandleCamera>, Without<ViewCamera>)>,
    samples: Res<Samples>,
    mut settings: ResMut<TransformGizmoSettings>,
    mut commands: Commands,
) {
    let (
        Ok((view, camera, eye, lens, target, is_flat)),
        Ok((entity, mut handles, mut handle_lens)),
    ) = (views.single(), cameras.single_mut())
    else {
        return;
    };
    if !marked.contains(view) {
        commands.entity(view).insert(TransformGizmoCamera);
    }
    let is_needed = !pivots.is_empty() || (!is_flat && samples.are_needed(is_flat, &lens));
    let is_active = camera.is_active && is_needed;
    if handles.is_active != is_active {
        handles.is_active = is_active;
    }
    if lens.is_changed() {
        *handle_lens = Projection::clone(&lens);
    }
    if let Some(target) = target
        && target.is_changed()
    {
        // It shows each colour on every ground.
        let edge = DeepOutline::edge_only(select::scale_of(Some(&target)));
        commands
            .entity(entity)
            .insert((RenderTarget::clone(&target), edge));
    }
    for pivot in &pivots {
        let distance = eye.translation().distance(pivot.translation);
        if let Some(unit) = unit_at(&camera, eye, pivot.translation)
            && distance > 0.0
        {
            settings.screen_scale_factor = unit * LENGTH / distance;
        }
    }
}

/// Moves the selected things as Bevy moved the handles.
fn move_things(world: &mut World) {
    let is_active = world.resource::<TransformGizmoState>().active;
    if world.resource::<SceneCopy>().shown().is_some() {
        // The app holds the scene, so nothing here is an edit.
        preview::follow(world, is_active);
        return;
    }
    let drag = world.resource_mut::<Dragging>().now.take();
    let drag = match (is_active, drag) {
        (true, Some(drag)) => drag,
        (true, None) => match begin(world) {
            Some(drag) => drag,
            None => return,
        },
        (false, Some(_)) => {
            world.resource_mut::<Redraw>().ask();
            return;
        }
        (false, None) => return,
    };
    let drag = go_on(world, drag);
    world.resource_mut::<Dragging>().now = Some(drag);
}

fn begin(world: &mut World) -> Option<Drag> {
    let scene = world.resource::<Scenes>().shown()?.clone();
    let things = world.resource::<Selected>().of(&scene).to_vec();
    let mut dragging = world.resource_mut::<Dragging>();
    dragging.count = dragging.count.saturating_add(1);
    let gesture = Gesture(OURS | dragging.count);
    let group = Group::of(world, &things)?;
    Some(Drag {
        scene,
        group,
        gesture,
        copies: super::hand::has_shift(world),
        copied: None,
        done: None,
    })
}

/// Lets copies of the things move from here on. The things stay where they are.
fn move_copies(world: &mut World, drag: &mut Drag) {
    let things = world.resource::<Selected>().of(&drag.scene).to_vec();
    let copies = duplicate(world, &drag.scene, &things, drag.gesture);
    if let Some(group) = Group::of(world, &copies) {
        select::select(world, &drag.scene, copies.clone(), SelectHow::Only);
        drag.group = group;
        drag.copied = Some((things, copies));
    }
}

/// Returns what the handles did since the press. Beyond the horizon there is nothing.
pub(super) fn pulled(world: &mut World) -> Option<Shift> {
    let start = world.resource::<TransformGizmoState>().start_transform;
    let tool = world.resource::<Tools>().tool;
    let mut pivots = world.query_filtered::<&Transform, With<Pivot>>();
    let now = pivots.single(world).copied().ok()?;
    let by = match tool {
        HandleTool::Turn => Shift::Turn(now.rotation * start.rotation.inverse()),
        HandleTool::Scale => Shift::Scale(now.scale / start.scale, start.rotation),
        _ => Shift::Move(now.translation - start.translation),
    };
    // The line below the pointer meets the axis behind the eye there.
    let is_beyond = matches!(by, Shift::Move(_)) && is_behind(world, now.translation);
    (!is_beyond).then_some(by)
}

/// Works out all places in the world again. Bevy did it before the things moved, and the handles would
/// run ahead of them.
pub(super) fn place_again(world: &mut World) {
    for system in [
        world.run_system_cached(mark_dirty_trees),
        world.run_system_cached(propagate_parent_transforms),
        world.run_system_cached(sync_simple_transforms),
    ] {
        if system.is_err() {
            // NOTE: our own design; the next round works them out anyway.
            world.resource_mut::<Redraw>().ask();
        }
    }
}

fn go_on(world: &mut World, mut drag: Drag) -> Drag {
    let Some(by) = pulled(world) else {
        return drag;
    };
    if drag.done == Some(by) || (drag.done.is_none() && by.is_nothing()) {
        return drag;
    }
    if std::mem::take(&mut drag.copies) {
        move_copies(world, &mut drag);
    }
    let done = shift(
        world,
        &drag.scene,
        &drag.group,
        by,
        Author::Person,
        Some(drag.gesture),
    );
    if let Some(Ok(_)) = done {
        drag.done = Some(by);
        place_again(world);
    }
    drag
}

fn is_behind(world: &mut World, place: Vec3) -> bool {
    let mut views = world.query_filtered::<&GlobalTransform, With<ViewCamera>>();
    let mut views = views.iter(world);
    views.any(|eye| (place - eye.translation()).dot(*eye.forward()) <= 0.0)
}

/// Turns the grey ring and the grey circle to the eye, where Bevy looks for the pointer.
///
/// Bevy 0.20.1 leaves them flat in `bevy_gizmos_render/src/transform_gizmo_render.rs`, and so did its
/// main branch on 30 December 2026, <https://github.com/bevyengine/bevy/tree/dcba42879860>. Nobody had
/// reported it. This goes when `bevy_leaves_the_grey_rings_flat` fails.
fn face_eye(
    settings: Res<TransformGizmoSettings>,
    views: Query<&GlobalTransform, With<TransformGizmoCamera>>,
    pivots: Query<&GlobalTransform, With<TransformGizmoFocus>>,
    mut meshes: Query<(&TransformGizmoMeshMarker, &mut Transform)>,
) {
    let (Ok(eye), Ok(pivot)) = (views.single(), pivots.single()) else {
        return;
    };
    // They are inside what Bevy turns like this.
    let around = gizmo_rotation(pivot, effective_space(&settings));
    let facing = Quat::from_rotation_arc(Vec3::Y, eye.back().as_vec3());
    let turn = around.inverse() * facing;
    for (mesh, mut place) in &mut meshes {
        // The third grey one is a cube, which goes with the arrows.
        let is_round = mesh.mode != TransformGizmoMode::Scale;
        if mesh.axis == TransformGizmoAxis::View && is_round {
            let new = place.with_rotation(turn);
            place.set_if_neq(new);
        }
    }
}

/// Whether the pointer is over a handle, or drags one.
pub(super) fn is_at_handle(world: &World) -> bool {
    let state = world.resource::<TransformGizmoState>();
    state.active || state.hovered_axis.is_some()
}

/// Ends a drag where it is. Bevy only does that while the pointer is in the view.
pub(super) fn end(world: &mut World) {
    world.resource_mut::<Dragging>().now = None;
    preview::let_go(world);
    let mut state = world.resource_mut::<TransformGizmoState>();
    state.active = false;
    state.axis = None;
    state.entity = None;
}

/// Works something out from the places that the things had before the drags of now.
///
/// What an agent does during a drag of the person stays when that drag is taken back, and the drag may not
/// be in it.
pub(crate) fn without_drags<T>(world: &mut World, work: impl FnOnce(&mut World) -> T) -> T {
    let mut moved: Vec<(Group, Shift)> = Vec::new();
    if let Some(drag) = world
        .get_resource::<Dragging>()
        .and_then(|all| all.now.as_ref())
    {
        moved.extend(drag.done.map(|by| (drag.group.clone(), by)));
    }
    if let Some(previews) = world.get_resource::<preview::Previews>() {
        moved.extend(previews.moved().map(|(group, by)| (group.clone(), by)));
    }
    for (group, by) in moved.iter().rev() {
        group.show(world, by.none());
    }
    let answer = work(world);
    for (group, by) in &moved {
        group.show(world, *by);
    }
    answer
}

/// Takes a drag back that goes on.
pub(super) fn cancel(world: &mut World) {
    preview::call_off(world);
    let drag = world.resource_mut::<Dragging>().now.take();
    end(world);
    let Some(Drag {
        scene,
        mut group,
        gesture,
        copied,
        done: Some(done),
        ..
    }) = drag
    else {
        return;
    };
    // An agent can have moved one of them after the last move here, and then it stays there.
    group.leave_others(world, done);
    scene::edit(world, &scene, |opened| {
        let done = opened.scene.cancel(gesture)?;
        let (_, changes) = split_done(done.unwrap_or_default());
        Ok::<_, wrensmith_scene::Broken>(((), changes))
    });
    // Somebody else can have edited or saved meanwhile. Then a part of the drag is still there, and
    // what they did stays.
    if let Some((things, copies)) = copied {
        remove(world, &scene, copies);
        select::select(world, &scene, things, SelectHow::Only);
    } else if !group.is_back(world, done) {
        shift(world, &scene, &group, done.none(), Author::Person, None);
    }
}

type Hover = (Option<TransformGizmoAxis>, bool);

/// Asks for a picture when another handle lights up.
fn ask(state: Res<TransformGizmoState>, mut seen: Local<Hover>, mut redraw: ResMut<Redraw>) {
    let now = (state.hovered_axis, state.active);
    if *seen != now {
        *seen = now;
        redraw.ask();
    }
}
