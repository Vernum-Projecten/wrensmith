// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A model in front of a camera of its own.

use std::f32::consts::{FRAC_PI_6, PI};
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use bevy::app::App;
use bevy::asset::{Assets, Handle, RenderAssetUsages, UntypedHandle};
use bevy::camera::{
    Camera, Camera3d, ClearColorConfig, ImageRenderTarget, PerspectiveProjection, Projection,
    RenderTarget,
};
use bevy::color::{Color, ColorToPacked as _, LinearRgba};
use bevy::ecs::change_detection::Res;
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::Children;
use bevy::ecs::observer::On;
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::IntoScheduleConfigs as _;
use bevy::ecs::system::SystemState;
use bevy::ecs::world::World;
use bevy::gltf::Gltf;
use bevy::image::Image;
use bevy::light::{DirectionalLight, EnvironmentMapLight, PointLight, SpotLight};
use bevy::math::{EulerRot, Quat, Vec3};
use bevy::render::gpu_readback::{Readback, ReadbackComplete};
use bevy::render::render_resource::{
    Extent3d, PipelineCache, TextureDimension, TextureFormat, TextureUsages,
};
use bevy::render::renderer::RenderDevice;
use bevy::render::{Render, RenderApp, RenderSystems};
use bevy::transform::components::Transform;
use bevy::utils::default;
use bevy::world_serialization::{WorldAsset, WorldAssetRoot, WorldInstanceReady};
use image::RgbaImage;
use wrensmith_link::Trouble;
use wrensmith_link::message::ReasonCode;

use super::{Step, shrink};
use crate::pace::Redraw;
use crate::scene::leave_out_missing;
use crate::select::Bodies;

/// After so many rounds Bevy knows how large each shape is.
const MEASURED: u8 = 3;

/// So many whole pictures in a row have every texture in them.
const SETTLED: u8 = 4;

/// The fewest pixels that somebody can see something in. A flagpole covers only one in two hundred.
const FEWEST: usize = 8;

/// How strong the sun is, and the light from all sides.
const SUN: f32 = 4500.0;
const AROUND: f32 = 450.0;

/// How wide the camera looks. Little of it keeps straight things straight.
const LENS: f32 = FRAC_PI_6;

/// A little room around the ball in which the model fits.
const ROOM: f32 = 1.03;

pub(super) fn add_to(app: &mut App) {
    let whole = Whole::default();
    app.insert_resource(Whole(Arc::clone(&whole.0)));
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render
            .insert_resource(whole)
            .add_systems(Render, note_whole.after(RenderSystems::Render));
    }
}

/// How many drawings in a row had everything that Bevy wanted to draw. Both sides of Bevy share it. A round that draws
/// nothing does not count, and there are some when the graphics card is behind.
#[derive(Default, Resource)]
struct Whole(Arc<AtomicU8>);

fn note_whole(cache: Res<PipelineCache>, whole: Res<Whole>) {
    let is_whole = cache.waiting_pipelines().next().is_none();
    let before = whole.0.load(Ordering::Relaxed);
    let now = if is_whole {
        before.saturating_add(1)
    } else {
        0
    };
    whole.0.store(now, Ordering::Relaxed);
}

/// Bevy made the things of the model.
#[derive(Component)]
struct Stands;

/// The pixels of the picture, from the graphics card.
#[derive(Component)]
struct Pixels(Vec<u8>);

/// What the small picture shows, until it is made.
pub(super) struct Model {
    root: Entity,
    camera: Entity,
    sun: Entity,
    picture: Handle<Image>,
    side: u32,
    stage: Stage,
    /// It looks from behind, because nothing was there from the front.
    is_behind: bool,
}

enum Stage {
    /// Bevy makes the things of the model, and then measures them.
    Measures {
        rounds: u8,
    },
    Draws,
    /// The picture comes from the graphics card to this thing.
    Copies(Entity),
}

/// Returns what a model shows when a game names no part of it.
pub(super) fn scene_of(world: &World, file: &UntypedHandle) -> Option<Handle<WorldAsset>> {
    let models = world.resource::<Assets<Gltf>>();
    let model = models.get(&file.clone().typed::<Gltf>())?;
    model
        .default_scene
        .as_ref()
        .or(model.scenes.first())
        .cloned()
}

pub(super) fn nothing() -> Trouble {
    Trouble::new(ReasonCode::NothingToSee, "This model shows nothing.")
}

impl Model {
    pub(super) fn place(world: &mut World, scene: Handle<WorldAsset>, side: u32) -> Self {
        let picture = new_picture(world, side);
        let root = world.spawn((WorldAssetRoot(scene), Transform::default()));
        let root = root.id();
        world.entity_mut(root).observe(
            |ready: On<WorldInstanceReady>, mut commands: bevy::ecs::system::Commands| {
                commands.entity(ready.entity).insert(Stands);
            },
        );
        // Things of metal show only what is around them.
        let sky = EnvironmentMapLight::hemispherical_gradient(
            &mut world.resource_mut::<Assets<Image>>(),
            grey(1.0),
            grey(0.55),
            grey(0.25),
        );
        let target = ImageRenderTarget {
            handle: picture.clone(),
            scale_factor: 1.0,
        };
        let camera = world.spawn((
            Camera3d::default(),
            Camera {
                clear_color: ClearColorConfig::Custom(Color::NONE),
                ..default()
            },
            RenderTarget::Image(target),
            Projection::Perspective(PerspectiveProjection {
                fov: LENS,
                ..default()
            }),
            stand(false),
            sky.with_intensity(AROUND),
        ));
        let camera = camera.id();
        let sun = world.spawn((sun(), sun_from(false))).id();
        Self {
            root,
            camera,
            sun,
            picture,
            side,
            stage: Stage::Measures { rounds: 0 },
            is_behind: false,
        }
    }

    /// Goes one step on.
    pub(super) fn go_on(&mut self, world: &mut World) -> Step {
        // Nothing else asks for a picture when nothing moves.
        world.resource_mut::<Redraw>().ask();
        match &mut self.stage {
            Stage::Measures { rounds } => {
                if !world.entity(self.root).contains::<Stands>() {
                    return Step::Waits;
                }
                if *rounds == 0 {
                    keep_only_shapes(world, self.root);
                    leave_out_missing(world);
                }
                *rounds = rounds.saturating_add(1);
                if *rounds < MEASURED {
                    return Step::Waits;
                }
                if !fit(world, self.root) {
                    return Step::Done(Err(nothing()));
                }
                self.draw(world);
            }
            Stage::Draws => {
                if world.resource::<Whole>().0.load(Ordering::Relaxed) > SETTLED {
                    self.stage = Stage::Copies(copy(world, self.picture.clone()));
                }
            }
            Stage::Copies(to) => {
                let Ok(mut to) = world.get_entity_mut(*to) else {
                    return Step::Waits;
                };
                let Some(Pixels(pixels)) = to.take::<Pixels>() else {
                    return Step::Waits;
                };
                to.despawn();
                self.stage = Stage::Draws;
                return self.look_at(world, &pixels);
            }
        }
        Step::Waits
    }

    /// Keeps a picture in which something is. A flat shape can have only one side, so it looks from behind too.
    fn look_at(&mut self, world: &mut World, pixels: &[u8]) -> Step {
        let Some(picture) = unpack(pixels, self.side) else {
            return Step::Done(Err(nothing()));
        };
        if picture.pixels().filter(|pixel| pixel.0[3] > 0).count() >= FEWEST {
            return Step::Done(shrink::png(&picture));
        }
        if self.is_behind {
            return Step::Done(Err(nothing()));
        }
        self.is_behind = true;
        world.entity_mut(self.camera).insert(stand(true));
        world.entity_mut(self.sun).insert(sun_from(true));
        self.draw(world);
        Step::Waits
    }

    /// Lets some whole pictures come from now on.
    fn draw(&mut self, world: &World) {
        world.resource::<Whole>().0.store(0, Ordering::Relaxed);
        self.stage = Stage::Draws;
    }

    pub(super) fn remove(&self, world: &mut World) {
        for thing in [self.root, self.camera, self.sun] {
            world.despawn(thing);
        }
        if let Stage::Copies(to) = self.stage {
            world.despawn(to);
        }
    }
}

const fn grey(light: f32) -> LinearRgba {
    LinearRgba::rgb(light, light, light)
}

fn new_picture(world: &mut World, side: u32) -> Handle<Image> {
    let extent = Extent3d {
        width: side,
        height: side,
        depth_or_array_layers: 1,
    };
    let (flat, format) = (TextureDimension::D2, TextureFormat::Rgba8UnormSrgb);
    let mut picture = Image::new_uninit(extent, flat, format, RenderAssetUsages::all());
    picture.texture_descriptor.usage =
        TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_SRC;
    world.resource_mut::<Assets<Image>>().add(picture)
}

/// Where the camera stands: before the model, to the right and a little above. The model is in a ball with the radius 1.
fn stand(is_behind: bool) -> Transform {
    let distance = ROOM / bevy::math::ops::sin(LENS / 2.0);
    let turn = Quat::from_euler(EulerRot::YXZ, 0.6 + around(is_behind), -0.42, 0.0);
    Transform::from_translation(turn * Vec3::Z * distance).with_rotation(turn)
}

const fn around(is_behind: bool) -> f32 {
    if is_behind { PI } else { 0.0 }
}

fn sun() -> DirectionalLight {
    DirectionalLight {
        illuminance: SUN,
        ..default()
    }
}

/// It shines from the upper left of the picture.
fn sun_from(is_behind: bool) -> Transform {
    let turn = Quat::from_euler(EulerRot::YXZ, around(is_behind) - 0.35, -0.85, 0.0);
    Transform::from_rotation(turn)
}

/// A model can have lamps and cameras of its own. They would change the light, and draw into no window.
fn keep_only_shapes(world: &mut World, root: Entity) {
    let mut inside = vec![root];
    while let Some(thing) = inside.pop() {
        let mut thing = world.entity_mut(thing);
        inside.extend(thing.get::<Children>().into_iter().flatten().copied());
        thing.remove::<(Camera, PointLight, SpotLight, DirectionalLight)>();
    }
}

/// Brings the model into the ball in front of the camera, however large it is and wherever it stands. Returns false when
/// it has no size.
fn fit(world: &mut World, root: Entity) -> bool {
    let mut bodies = SystemState::<Bodies>::new(world);
    let Ok(bodies) = bodies.get(world) else {
        return false;
    };
    let Some(body) = bodies.body(root) else {
        return false;
    };
    let scale = body.radius().recip();
    if !scale.is_normal() {
        return false;
    }
    let place = Transform::from_translation(-body.middle() * scale);
    world
        .entity_mut(root)
        .insert(place.with_scale(Vec3::splat(scale)));
    true
}

/// Asks for the pixels with each drawing until they are here. `ReadbackOnce` of Bevy asks for one round alone, and would
/// be lost when that round draws nothing.
fn copy(world: &mut World, picture: Handle<Image>) -> Entity {
    let mut to = world.spawn(Readback::texture(picture));
    to.observe(
        |done: On<ReadbackComplete>, mut commands: bevy::ecs::system::Commands| {
            commands
                .entity(done.entity)
                .insert(Pixels(done.data.clone()));
        },
    );
    to.id()
}

/// Takes the space between the rows out, and lets the colour at an edge be that of the model alone.
fn unpack(pixels: &[u8], side: u32) -> Option<RgbaImage> {
    let row = usize::try_from(side).ok()?.checked_mul(4)?;
    let step = RenderDevice::align_copy_bytes_per_row(row);
    let rows = pixels.chunks(step).take(usize::try_from(side).ok()?);
    let packed: Vec<u8> = rows
        .filter_map(|one| one.get(..row))
        .flatten()
        .copied()
        .collect();
    let mut picture = RgbaImage::from_raw(side, side, packed)?;
    for pixel in picture.pixels_mut() {
        let [red, green, blue, strength] = pixel.0;
        if (1..u8::MAX).contains(&strength) {
            let strength = f32::from(strength) / 255.0;
            let mixed = Color::srgb_u8(red, green, blue).to_linear() * strength.recip();
            let whole = Color::from(mixed).to_srgba().to_u8_array_no_alpha();
            let [red, green, blue] = whole;
            pixel.0 = [red, green, blue, pixel.0[3]];
        }
    }
    Some(picture)
}
