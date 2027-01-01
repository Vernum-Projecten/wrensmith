// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The things of the small game to which `prove` adds a part, by the words in `prove.toml`.

use bevy::camera::visibility::DynamicSkinnedMeshBounds;
use bevy::camera::{CameraMainTextureUsages, Hdr, RenderTarget};
use bevy::camera_controller::free_camera::FreeCamera;
use bevy::camera_controller::pan_orbit_camera::controller::component::PanOrbitCamera;
use bevy::input_focus::tab_navigation::{TabGroup, TabIndex};
use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy::mesh::{Indices, VertexAttributeValues};
use bevy::pbr::wireframe::Wireframe;
use bevy::prelude::*;
use bevy::render::render_resource::{
    Extent3d, TextureDimension, TextureFormat, TextureUsages, TextureViewDescriptor,
    TextureViewDimension,
};
use bevy::solari::scene::RaytracingMesh3d;
use bevy::sprite_render::{TilemapChunkTileData, Wireframe2d};
use bevy::ui::IsDefaultUiCamera;

/// The camera that draws the shape, the lamp and every menu.
#[derive(Component)]
struct View;

/// The shape.
#[derive(Component)]
struct Thing;

/// The camera for flat pictures.
#[derive(Component)]
struct FlatView;

/// Makes a shape, a lamp, a box of a menu, a flat picture, and two cameras that draw them.
pub fn scene(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut target = || {
        let picture = Image::new_target_texture(256, 256, TextureFormat::Rgba8UnormSrgb, None);
        RenderTarget::Image(images.add(picture).into())
    };
    commands.spawn((
        Camera3d::default(),
        target(),
        Transform::from_xyz(0.0, 2.0, 5.0).looking_at(Vec3::ZERO, Vec3::Y),
        IsDefaultUiCamera,
        View,
    ));
    commands.spawn((Camera2d, target(), FlatView));
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::default())),
        MeshMaterial3d(materials.add(StandardMaterial::default())),
        Thing,
    ));
    commands.spawn((PointLight::default(), Transform::from_xyz(2.0, 4.0, 2.0)));
    commands.spawn(a_box());
    commands.spawn(Sprite::from_color(Color::WHITE, Vec2::splat(20.0)));
}

/// Returns a box of a menu that everybody can see.
fn a_box() -> impl Bundle {
    let node = Node {
        width: Val::Px(60.0),
        height: Val::Px(40.0),
        border: UiRect::all(Val::Px(2.0)),
        ..default()
    };
    (node, BackgroundColor(Color::WHITE))
}

/// Returns the camera of the scene.
pub fn view(world: &mut World) -> Entity {
    the_one_with::<View>(world)
}

fn the_one_with<T: Component>(world: &mut World) -> Entity {
    let mut them = world.query_filtered::<Entity, With<T>>();
    them.single(world).expect("the scene has one")
}

/// Keeps a value of the game, such as a picture, and returns what leads to it.
pub fn asset<A: Asset>(world: &mut World, value: A) -> Handle<A> {
    world.resource_mut::<Assets<A>>().add(value)
}

/// Returns a picture with layers. Six are the sides of a sky, and another number are tiles.
pub fn layers(world: &mut World, count: u32) -> Handle<Image> {
    let size = Extent3d {
        width: 1,
        height: 1,
        depth_or_array_layers: count,
    };
    let format = TextureFormat::Rgba8UnormSrgb;
    let mut picture = Image::new_fill(size, TextureDimension::D2, &[0; 4], format, default());
    let dimension = if count == 6 {
        TextureViewDimension::Cube
    } else {
        TextureViewDimension::D2Array
    };
    picture.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(dimension),
        ..default()
    });
    asset(world, picture)
}

/// Returns the thing with this name in `prove.toml`.
pub fn place(name: &str, world: &mut World) -> Entity {
    let inside = |world: &mut World, around: Entity| world.spawn((a_box(), ChildOf(around))).id();
    match name {
        "empty" => world
            .spawn((Transform::default(), Visibility::default()))
            .id(),
        "shape" => the_one_with::<Thing>(world),
        "shape with lines" => {
            let shape = the_one_with::<Thing>(world);
            world.entity_mut(shape).insert(Wireframe);
            shape
        }
        "shape with bones" => {
            let shape = the_one_with::<Thing>(world);
            // Each corner says which bones move it.
            let mut form = Mesh::from(Cuboid::default());
            let corners = form.count_vertices();
            let first = VertexAttributeValues::Uint16x4(vec![[0; 4]; corners]);
            form.insert_attribute(Mesh::ATTRIBUTE_JOINT_INDEX, first);
            form.insert_attribute(
                Mesh::ATTRIBUTE_JOINT_WEIGHT,
                vec![[1.0, 0.0, 0.0, 0.0]; corners],
            );
            let form = asset(world, form);
            world.entity_mut(shape).insert(Mesh3d(form));
            let bones = SkinnedMeshInverseBindposes::from(vec![Mat4::IDENTITY]);
            let bones = SkinnedMesh {
                inverse_bindposes: asset(world, bones),
                joints: vec![world.spawn(Transform::default()).id()],
            };
            world.entity_mut(shape).insert(bones);
            shape
        }
        "shape whose box follows its bones" => {
            let shape = place("shape with bones", world);
            world.entity_mut(shape).insert(DynamicSkinnedMeshBounds);
            shape
        }
        "shape for rays" => shape_for_rays(world),
        "flat shape" | "flat shape with lines" => {
            let shape = asset(world, Mesh::from(Rectangle::new(20.0, 20.0)));
            let look = asset(world, ColorMaterial::default());
            let shape = world.spawn((Mesh2d(shape), MeshMaterial2d(look))).id();
            if name == "flat shape with lines" {
                world.entity_mut(shape).insert(Wireframe2d);
            }
            shape
        }
        "tiles" => world.spawn(TilemapChunkTileData(vec![None])).id(),
        "lamp" => world.spawn(PointLight::default()).id(),
        "spotlight" => world.spawn(SpotLight::default()).id(),
        "sun" => world.spawn(DirectionalLight::default()).id(),
        "probe" => world.spawn(LightProbe::default()).id(),
        "probe with pictures" => {
            let light = EnvironmentMapLight {
                diffuse_map: layers(world, 6),
                specular_map: layers(world, 6),
                ..default()
            };
            world.spawn((LightProbe::default(), light)).id()
        }
        "camera" => view(world),
        "flat camera" => the_one_with::<FlatView>(world),
        "camera for the sky" | "camera that turns" | "camera that flies" => {
            let view = view(world);
            match name {
                "camera that turns" => world.entity_mut(view).insert(PanOrbitCamera::default()),
                "camera that flies" => world.entity_mut(view).insert(FreeCamera::default()),
                _ => world
                    .entity_mut(view)
                    .insert(bevy::pbr::AtmosphereSettings::default()),
            };
            view
        }
        "camera among shapes for rays" | "camera for rays" => {
            shape_for_rays(world);
            world.spawn(DirectionalLight::default());
            let view = view(world);
            if name == "camera for rays" {
                // Vulkan has no such use for a picture without `Hdr`, and then the game ends.
                let usages = CameraMainTextureUsages::default();
                let usages = usages.with(TextureUsages::STORAGE_BINDING);
                world.entity_mut(view).insert((Msaa::Off, Hdr, usages));
            }
            view
        }
        "grid" => {
            let grid = bevy::dev_tools::infinite_grid::InfiniteGrid;
            world.spawn(grid).id()
        }
        "text" => world.spawn(Text::new("a text")).id(),
        "underlined text" => world
            .spawn((Text::new("a text"), bevy::text::Underline))
            .id(),
        "struck text" => world
            .spawn((Text::new("a text"), bevy::text::Strikethrough))
            .id(),
        "flat text" => world.spawn(Text2d::new("a text")).id(),
        "box in a text" => {
            let text = world.spawn(Text::new("a text")).id();
            world.spawn(ChildOf(text)).id()
        }
        "typed text" => world
            .spawn((a_box(), bevy::text::EditableText::default()))
            .id(),
        "box" => world.spawn(a_box()).id(),
        "button" => world.spawn((a_box(), bevy::ui_widgets::Button)).id(),
        "thing with clips" => {
            let clips = asset(world, AnimationGraph::new());
            let clips = AnimationGraphHandle(clips);
            world.spawn((clips, AnimationPlayer::default())).id()
        }
        "window" => world.spawn(Window::default()).id(),
        "group with a button" => {
            let group = world.spawn((a_box(), TabGroup::modal())).id();
            let button = inside(world, group);
            world.entity_mut(button).insert(TabIndex(0));
            group
        }
        "slider" | "box in a slider" => {
            let slider = bevy::ui_widgets::Slider::default();
            let slider = world.spawn((a_box(), slider)).id();
            if name == "slider" {
                slider
            } else {
                inside(world, slider)
            }
        }
        "list" => world.spawn((a_box(), bevy::ui_widgets::ListBox)).id(),
        "box in a list" => {
            let list = place("list", world);
            inside(world, list)
        }
        "box in a scroll bar" => {
            let target = place("box", world);
            let vertical = bevy::ui_widgets::ControlOrientation::Vertical;
            let bar = bevy::ui_widgets::Scrollbar::new(target, vertical, 8.0);
            let bar = world.spawn((a_box(), bar)).id();
            inside(world, bar)
        }
        "box in a row of tabs" => {
            let tabs = bevy::ui_widgets::TabList::default();
            let tabs = world.spawn((a_box(), tabs)).id();
            inside(world, tabs)
        }
        "box in a radio group" => {
            let group = world.spawn((a_box(), bevy::ui_widgets::RadioGroup)).id();
            inside(world, group)
        }
        "box in a menu" => {
            let menu = bevy::ui_widgets::MenuPopup::default();
            let menu = world.spawn((a_box(), menu)).id();
            inside(world, menu)
        }
        "box in a dialog" => {
            let dialog = world.spawn((a_box(), bevy::ui_widgets::Dialog)).id();
            inside(world, dialog)
        }
        "box in a box" => {
            let around = place("box", world);
            inside(world, around)
        }
        other => panic!("no place has this name: {other}"),
    }
}

/// Makes a shape as the light with rays needs it: with normals, places for pictures, tangents and large numbers.
fn shape_for_rays(world: &mut World) -> Entity {
    let mut shape = Mesh::from(Cuboid::default());
    shape.generate_tangents().expect("a box has all it needs");
    let corners = shape.indices().expect("a box has corners");
    let corners: Vec<u32> = corners
        .iter()
        .map(|it| u32::try_from(it).expect("a few"))
        .collect();
    shape.insert_indices(Indices::U32(corners));
    let shape = asset(world, shape);
    let look = asset(world, StandardMaterial::default());
    let shape = (
        RaytracingMesh3d(shape.clone()),
        Mesh3d(shape),
        MeshMaterial3d(look),
    );
    world.spawn(shape).id()
}
