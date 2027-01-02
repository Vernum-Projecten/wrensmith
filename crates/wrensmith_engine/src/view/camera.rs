// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use bevy::app::{App, PostUpdate};
use bevy::camera::visibility::RenderLayers;
use bevy::camera::{
    Camera, Camera2d, Camera3d, CameraUpdateSystems, PerspectiveProjection, Projection,
    RenderTarget,
};
use bevy::ecs::change_detection::{DetectChangesMut as _, Res};
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::query::{Changed, Has, With, Without};
use bevy::ecs::schedule::IntoScheduleConfigs as _;
use bevy::ecs::system::{Commands, Query};
use bevy::ecs::world::World;
use bevy::math::Vec3;
use bevy::transform::components::Transform;
use bevy::transform::helper::TransformHelper;

use super::View;
use crate::gaze::{self, Journey};
use crate::scene::ShownScene;
use crate::show::{IsOnInGame, LAYER, PartInGame};

/// The one camera that draws the view. The cameras of the scene never draw in the editor.
///
/// Its `Transform` and `Projection` say all there is about where it stands. Changing them moves
/// the view.
#[derive(Component, Debug)]
pub(crate) struct ViewCamera;

/// What a view shows. Bevy draws sprites for a flat camera only, and models for the other.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Kind {
    /// Straight at a flat scene, one unit for a pixel.
    Flat,
    /// Into a scene with depth.
    #[default]
    Deep,
}

/// Where a camera stands and how it looks.
#[derive(Clone, Debug)]
pub(crate) struct Stand {
    pub(crate) kind: Kind,
    pub(crate) place: Transform,
    pub(crate) lens: Projection,
}

impl Default for Stand {
    /// A little above the ground, looking at the middle of the scene.
    fn default() -> Self {
        Self {
            kind: Kind::Deep,
            place: Transform::from_xyz(6.0, 4.5, 9.0).looking_at(Vec3::ZERO, Vec3::Y),
            lens: Projection::Perspective(PerspectiveProjection::default()),
        }
    }
}

pub(super) fn add_to(app: &mut App) {
    app.add_systems(
        PostUpdate,
        hold_back_scene_cameras.before(CameraUpdateSystems),
    );
}

/// Lets the view look from here.
pub(crate) fn look(world: &mut World, from: Stand) {
    remove_camera(world);
    // A way that began in another scene leads nowhere in this one.
    world.resource_mut::<Journey>().stop();
    let controls = gaze::controls(&from.lens);
    let layers = RenderLayers::from_layers(&[0, LAYER]);
    let mut camera = world.spawn((ViewCamera, from.place, from.lens, controls, layers));
    match from.kind {
        Kind::Flat => camera.insert(Camera2d),
        Kind::Deep => camera.insert(Camera3d::default()),
    };
    follow_view(world);
}

fn remove_camera(world: &mut World) {
    let mut cameras = world.query_filtered::<Entity, With<ViewCamera>>();
    let old: Vec<Entity> = cameras.iter(world).collect();
    for camera in old {
        world.despawn(camera);
    }
}

/// Draws into the picture that the view has now. Without one, nothing is drawn.
pub(super) fn follow_view(world: &mut World) {
    let mut cameras = world.query_filtered::<Entity, With<ViewCamera>>();
    let Ok(camera) = cameras.single(world) else {
        if world.resource::<View>().target.is_some() {
            look(world, Stand::default());
        }
        return;
    };
    let target = world.resource::<View>().target.clone();
    let mut camera = world.entity_mut(camera);
    if let Some(mut camera) = camera.get_mut::<Camera>() {
        camera.is_active = target.is_some();
    }
    if let Some(target) = target {
        camera.insert(RenderTarget::Image(target));
    }
    // Bevy looks at the size of the picture again when this changes, and not for a new target.
    if let Some(mut lens) = camera.get_mut::<Projection>() {
        lens.set_changed();
    }
}

type SceneCamera = (
    Entity,
    &'static Camera,
    &'static Projection,
    Has<Camera2d>,
    Has<Camera3d>,
);

/// Finds where the view of a scene that was just opened begins: where its own camera stands.
///
/// The camera that draws first in the game wins, and then the first one in the file. A scene with
/// depth and flat parts shows the depth.
pub(crate) fn first_stand(
    scene: Res<ShownScene>,
    cameras: Query<SceneCamera, Without<ViewCamera>>,
    parents: Query<&ChildOf>,
    places: TransformHelper,
) -> Stand {
    let first = cameras
        .iter()
        .filter(|(entity, _, _, flat, deep)| (*flat || *deep) && scene.contains(*entity, &parents))
        .min_by_key(|(entity, camera, _, _, deep)| {
            // Bevy gives the numbers of things that are gone to new ones, in any order.
            let thing = scene.thing_of(*entity, &parents);
            (!*deep, !camera.is_active, camera.order, thing, *entity)
        });
    let Some((entity, _, lens, _, deep)) = first else {
        return Stand::default();
    };
    let place = places
        .compute_global_transform(entity)
        .map_or_else(|_| Transform::default(), |place| place.compute_transform());
    Stand {
        kind: if deep { Kind::Deep } else { Kind::Flat },
        place,
        lens: lens.clone(),
    }
}

type ChangedElsewhere = (Changed<Camera>, Without<ViewCamera>);

/// Keeps the cameras of the scene from drawing, also those in its models. They would draw for a
/// window that has no screen.
fn hold_back_scene_cameras(
    scene: Res<ShownScene>,
    mut cameras: Query<(Entity, &mut Camera), ChangedElsewhere>,
    parents: Query<&ChildOf>,
    mut commands: Commands,
) {
    for (entity, mut camera) in &mut cameras {
        if camera.is_active && scene.contains(entity, &parents) {
            camera.is_active = false;
            // It was just made, and Bevy did not cut its part to the view yet.
            let in_game = (IsOnInGame(true), PartInGame::of(&camera));
            commands.entity(entity).insert(in_game);
        }
    }
}
