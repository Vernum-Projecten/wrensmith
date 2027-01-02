// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The whole engine without a graphics card, to find out what it draws again.

use std::any::{TypeId, type_name};
use std::sync::mpsc::channel;
use std::thread;
use std::time::{Duration, Instant};

use bevy::app::App;
use bevy::asset::{Asset, AssetEvent, AssetId, Assets};
use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::{DynamicSkinnedMeshBounds, Visibility};
use bevy::camera::{Camera2d, Camera3d, ClearColor};
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::reflect::{AppTypeRegistry, ReflectComponent, ReflectResource};
use bevy::ecs::world::World;
use bevy::gizmos::GizmoAsset;
use bevy::image::{Image, TextureAtlasLayout};
use bevy::light::atmosphere::ScatteringMedium;
use bevy::light::{DirectionalLight, PointLight, PointLightShadowMap, SpotLight};
use bevy::math::Mat4;
use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy::mesh::{Mesh, Mesh3d, VertexAttributeValues};
use bevy::pbr::decal::ForwardDecalMaterial;
use bevy::pbr::{MeshMaterial3d, StandardMaterial};
use bevy::prelude::Cuboid;
use bevy::reflect::std_traits::ReflectDefault;
use bevy::render::settings::{RenderCreation, WgpuSettings};
use bevy::render::storage::ShaderBuffer;
use bevy::shader::Shader;
use bevy::sprite_render::{ColorMaterial, SpriteMeshMaterial, TilemapChunkMaterial};
use bevy::text::Font;
use bevy::transform::components::Transform;
use bevy::utils::default;
use bevy::window::{PrimaryWindow, Window};
use bevy::world_serialization::DynamicWorldRoot;
use wrensmith_link::message::{Input, InputNumber};

use super::decide;
use super::redraw::is_worked_out;
use crate::input;
use crate::picture::Outlook;
use crate::scene::Files;
use crate::show::{GridLook, Plain};
use crate::start::plugins;

pub(super) const READY: Outlook = Outlook {
    owes: false,
    can_send: true,
    is_whole: true,
    is_late: false,
    lacks_tools: false,
    has_all: true,
};

pub(crate) fn engine() -> App {
    let settings = WgpuSettings {
        backends: None,
        ..default()
    };
    let nowhere = channel().0;
    let graphics = RenderCreation::Automatic(Box::new(settings));
    let mut app = plugins::app(graphics, nowhere, Files::default(), |_| {});
    app.finish();
    app.cleanup();
    settle(&mut app);
    app
}

/// Works until nothing comes any more. Bevy loads its own shaders on other threads, also for the first camera of a
/// scene, and each one that arrives asks for a picture.
pub(crate) fn settle(app: &mut App) {
    let (began, mut quiet) = (Instant::now(), Instant::now());
    while quiet.elapsed() < Duration::from_millis(300) && began.elapsed() < Duration::from_secs(30)
    {
        if round(app) {
            quiet = Instant::now();
        }
        thread::sleep(Duration::from_millis(2));
    }
}

/// Lets the engine work once, and says whether it wants to draw.
pub(crate) fn round(app: &mut App) -> bool {
    app.main_mut().run_default_schedule();
    let world = app.world_mut();
    let draws = decide(world, READY);
    if draws {
        world.clear_trackers();
    }
    draws
}

/// Lets the engine hear inputs that came together, and works as many rounds as they need.
pub(crate) fn hear(app: &mut App, inputs: &[Input]) {
    for input in inputs {
        input::add(app.world_mut(), InputNumber::default(), Some(input.clone()));
    }
    let mut more = input::give_round(app.world_mut());
    round(app);
    while more {
        more = input::give_round(app.world_mut());
        round(app);
    }
}

/// Works until nothing asks for a picture, and says whether that happens.
pub(crate) fn rests(app: &mut App) -> bool {
    (0..30).any(|_| !round(app))
}

/// Something of each kind that Bevy works on in every round.
fn furnish(app: &mut App) {
    let world = app.world_mut();
    let mesh = world.resource_mut::<Assets<Mesh>>();
    let mesh = mesh.into_inner().add(Cuboid::default());
    let look = world.resource_mut::<Assets<StandardMaterial>>();
    let look = look.into_inner().add(StandardMaterial::default());
    let shadow_maps_enabled = true;
    world.spawn((Mesh3d(mesh), MeshMaterial3d(look), Transform::default()));
    world.spawn((Camera3d::default(), Transform::from_xyz(0.0, 1.0, 5.0)));
    world.spawn(Camera2d);
    world.spawn(DirectionalLight {
        shadow_maps_enabled,
        ..default()
    });
    world.spawn(PointLight {
        shadow_maps_enabled,
        ..default()
    });
    world.spawn(SpotLight {
        shadow_maps_enabled,
        ..default()
    });
}

fn shape_with_a_joint() -> Mesh {
    let mesh = Mesh::from(Cuboid::default());
    let points = mesh.count_vertices();
    mesh.with_inserted_attribute(
        Mesh::ATTRIBUTE_JOINT_INDEX,
        VertexAttributeValues::Uint16x4(vec![[0; 4]; points]),
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_JOINT_WEIGHT,
        vec![[1.0, 0.0, 0.0, 0.0]; points],
    )
    .with_generated_skinned_mesh_bounds()
    .expect("a mesh with joints")
}

/// A figure whose parts come later or change is drawn, and the view rests after each change.
#[test]
fn a_model_with_a_skeleton_is_drawn_when_something_of_it_changes() {
    let mut app = engine();
    furnish(&mut app);
    let world = app.world_mut();
    let mesh = world.resource::<Assets<Mesh>>().reserve_handle();
    let poses = world.resource::<Assets<SkinnedMeshInverseBindposes>>();
    let poses = poses.reserve_handle();
    let parent = world.spawn(Transform::default()).id();
    let joint = world.spawn((Transform::default(), ChildOf(parent))).id();
    let other = world.spawn(Transform::from_xyz(7.0, 0.0, 0.0)).id();
    let skin = SkinnedMesh {
        inverse_bindposes: poses.clone(),
        joints: vec![joint],
    };
    let model = (Mesh3d(mesh.clone()), skin, DynamicSkinnedMeshBounds);
    let model = world.spawn((model, Aabb::default(), Transform::default()));
    let model = model.id();
    let mut check = |what: &str, middle: f32, change: &mut dyn FnMut(&mut World)| {
        change(app.world_mut());
        assert!(round(&mut app), "{what} is not drawn");
        let around = app.world().get::<Aabb>(model).expect("a box");
        assert_eq!(around.center.x.to_bits(), middle.to_bits(), "{what}");
        assert!(rests(&mut app), "it never rests: {what}");
    };
    check("the new model", 0.0, &mut |_| {});
    check("the shape that comes late", 0.0, &mut |world| {
        let mut meshes = world.resource_mut::<Assets<Mesh>>();
        meshes.insert(&mesh, shape_with_a_joint()).expect("a place");
    });
    check("the poses that come late", 0.0, &mut |world| {
        let mut all = world.resource_mut::<Assets<SkinnedMeshInverseBindposes>>();
        all.insert(&poses, vec![Mat4::IDENTITY].into())
            .expect("a place");
    });
    let move_to = |world: &mut World, thing, x| {
        let mut place = world.get_mut::<Transform>(thing);
        place.as_mut().expect("a place").translation.x = x;
    };
    check("what holds the joint", 2.0, &mut |world| {
        move_to(world, parent, 2.0);
    });
    check("the hidden model", 2.0, &mut |world| {
        world.entity_mut(model).insert(Visibility::Hidden);
    });
    check("a joint of a hidden model", 3.0, &mut |world| {
        move_to(world, joint, 1.0);
    });
    check("the model that is shown again", 3.0, &mut |world| {
        world.entity_mut(model).insert(Visibility::Visible);
    });
    check("another joint", 7.0, &mut |world| {
        let mut skin = world.get_mut::<SkinnedMesh>(model);
        skin.as_mut().expect("a skin").joints = vec![other];
    });
    check("a joint that is gone", 7.0, &mut |world| {
        world.despawn(other);
    });
}

/// The box around such a model comes from its joints, and Bevy writes it in every round.
#[test]
fn a_model_with_a_skeleton_rests_until_a_joint_moves() {
    let mut app = engine();
    furnish(&mut app);
    let world = app.world_mut();
    let mesh = world.resource_mut::<Assets<Mesh>>();
    let mesh = mesh.into_inner().add(shape_with_a_joint());
    let bind = world.resource_mut::<Assets<SkinnedMeshInverseBindposes>>();
    let inverse_bindposes = bind.into_inner().add(vec![Mat4::IDENTITY]);
    let joint = world.spawn(Transform::default()).id();
    let model = world.spawn((
        Mesh3d(mesh),
        SkinnedMesh {
            inverse_bindposes,
            joints: vec![joint],
        },
        DynamicSkinnedMeshBounds,
        Transform::default(),
    ));
    let model = model.id();
    assert!(rests(&mut app), "a still model is drawn for ever");
    let middle = |app: &App| app.world().get::<Aabb>(model).map(|around| around.center.x);
    assert_eq!(middle(&app), Some(0.0));
    let mut place = app.world_mut().get_mut::<Transform>(joint);
    place.as_mut().expect("a place").translation.x = 3.0;
    assert!(round(&mut app), "the joint moved");
    assert_eq!(
        middle(&app),
        Some(3.0),
        "the box follows in the same picture"
    );
    assert!(rests(&mut app));
}

#[test]
fn every_component_that_changes_is_drawn() {
    let mut app = engine();
    furnish(&mut app);
    assert!(rests(&mut app), "a still scene is drawn for ever");
    let registry = app.world().resource::<AppTypeRegistry>().clone();
    let registry = registry.read();
    let not_for_a_thing = [
        TypeId::of::<Window>(),
        TypeId::of::<PrimaryWindow>(),
        TypeId::of::<DynamicWorldRoot>(),
    ];
    let (mut wrong, mut taken_away, mut tried) = (Vec::new(), Vec::new(), 0);
    for kind in registry.iter() {
        let (Some(component), Some(value)) = (
            kind.data::<ReflectComponent>(),
            kind.data::<ReflectDefault>(),
        ) else {
            continue;
        };
        if kind.data::<ReflectResource>().is_some()
            || is_worked_out(Some(kind.type_id()))
            || not_for_a_thing.contains(&kind.type_id())
        {
            continue;
        }
        tried += 1;
        let name = kind.type_info().type_path();
        let mut check = |is_right, what| {
            if !is_right {
                wrong.push(format!("{name} {what}"));
            }
        };
        let thing = app.world_mut().spawn(Transform::default()).id();
        let put = |app: &mut App| {
            let value = value.default();
            let mut thing = app.world_mut().entity_mut(thing);
            component.insert(&mut thing, value.as_partial_reflect(), &registry);
        };
        put(&mut app);
        check(round(&mut app), "is not drawn when it is new");
        check(rests(&mut app), "never rests");
        if component.reflect(app.world().entity(thing)).is_none() {
            taken_away.push(name);
            clear(&mut app, thing);
            continue;
        }
        put(&mut app);
        check(round(&mut app), "is not drawn when it changes");
        check(rests(&mut app), "never rests after a change");
        component.remove(&mut app.world_mut().entity_mut(thing));
        check(round(&mut app), "is not drawn when it is gone");
        clear(&mut app, thing);
    }
    assert!(tried > 100, "only {tried} components");
    assert!(wrong.is_empty(), "{wrong:#?}");
    // Their usual picture is a flat one, and `scene/shapes` lets only the right shape in.
    taken_away.sort_unstable();
    let shaped = [
        "bevy_light::probe::EnvironmentMapLight",
        "bevy_light::probe::GeneratedEnvironmentMapLight",
        "bevy_light::probe::IrradianceVolume",
    ];
    assert_eq!(taken_away, shaped);
}

fn clear(app: &mut App, thing: Entity) {
    app.world_mut().despawn(thing);
    rests(app);
}

/// Says that an asset changed, and takes its kind from the list when that draws.
fn draws<A: Asset>(app: &mut App, kinds: &mut Vec<String>) {
    rests(app);
    let id = AssetId::<A>::default();
    app.world_mut().write_message(AssetEvent::Modified { id });
    if round(app) {
        let kind = type_name::<Assets<A>>();
        kinds.retain(|name| name != kind);
    }
}

/// Bevy has no way to hear of every kind of asset. A new one in a later Bevy fails here, and gets
/// its place in `redraw::add_to` or among those that nothing draws.
#[test]
fn every_kind_of_asset_has_its_place() {
    let mut app = engine();
    let components = app.world().components();
    let mut kinds: Vec<String> = components
        .iter_registered()
        .map(|(_, component)| component.name().to_string())
        .filter(|name| name.starts_with("bevy_asset::assets::Assets<"))
        .collect();
    let all = kinds.len();
    let left = &mut kinds;
    draws::<Image>(&mut app, left);
    draws::<TextureAtlasLayout>(&mut app, left);
    draws::<Mesh>(&mut app, left);
    draws::<SkinnedMeshInverseBindposes>(&mut app, left);
    draws::<Font>(&mut app, left);
    draws::<GizmoAsset>(&mut app, left);
    draws::<ScatteringMedium>(&mut app, left);
    draws::<Shader>(&mut app, left);
    draws::<ShaderBuffer>(&mut app, left);
    draws::<StandardMaterial>(&mut app, left);
    draws::<ForwardDecalMaterial<StandardMaterial>>(&mut app, left);
    draws::<ColorMaterial>(&mut app, left);
    draws::<SpriteMeshMaterial>(&mut app, left);
    draws::<TilemapChunkMaterial>(&mut app, left);
    draws::<GridLook>(&mut app, left);
    draws::<Plain>(&mut app, left);
    assert_eq!(all - kinds.len(), 16, "one of these has another name");
    kinds.sort_unstable();
    // Things are made from these, or they move things, and that is seen on the things.
    let not_drawn = [
        "()",
        "bevy_animation::AnimationClip",
        "bevy_animation::graph::AnimationGraph",
        "bevy_asset::assets::LoadedUntypedAsset",
        "bevy_asset::folder::LoadedFolder",
        "bevy_gltf::assets::Gltf",
        "bevy_gltf::assets::GltfMesh",
        "bevy_gltf::assets::GltfNode",
        "bevy_gltf::assets::GltfPrimitive",
        "bevy_gltf::assets::GltfSkin",
        "bevy_gltf::material::GltfMaterial",
        // Whoever changes the edges of the triangles asks, see `show/shading.rs`.
        "bevy_pbr::wireframe::WireframeMaterial",
        "bevy_scene::scene_patch::SceneListPatch",
        "bevy_scene::scene_patch::ScenePatch",
        "bevy_world_serialization::dynamic_world::DynamicWorld",
        "bevy_world_serialization::world_asset::WorldAsset",
    ];
    assert_eq!(
        kinds,
        not_drawn.map(|kind| format!("bevy_asset::assets::Assets<{kind}>"))
    );
}

/// `lib.rs` says that these need a word to be drawn.
#[test]
fn most_resources_are_not_watched() {
    let mut app = engine();
    app.insert_resource(PointLightShadowMap { size: 64 });
    assert!(!round(&mut app));
    app.insert_resource(ClearColor::default());
    assert!(round(&mut app));
}
