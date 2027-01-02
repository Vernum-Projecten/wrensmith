// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The picture of the open scene, the camera in it, and the window that Bevy believes in.

mod camera;
mod small;

use bevy::app::{App, Plugin};
use bevy::asset::{AssetId, Assets, Handle, RenderAssetUsages};
use bevy::camera::{ImageRenderTarget, NormalizedRenderTarget};
use bevy::ecs::entity::Entity;
use bevy::ecs::query::With;
use bevy::ecs::resource::Resource;
use bevy::ecs::world::World;
use bevy::image::Image;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages};
use bevy::window::{
    PrimaryWindow, Window, WindowBackendScaleFactorChanged, WindowEvent, WindowResized,
    WindowScaleFactorChanged,
};
use wrensmith_link::message::{InputNumber, ViewSize};

use crate::gaze::Journey;
use crate::input;
use crate::tools;
pub(crate) use camera::{Kind, Stand, ViewCamera, first_stand, look};
use small::Small;

pub(crate) struct ViewPlugin;

impl Plugin for ViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<View>().init_resource::<Journey>();
        camera::add_to(app);
        small::add_to(app);
    }
}

/// The picture that the app sees. It is closed until the app says how large it is.
#[derive(Default, Resource)]
pub(crate) struct View {
    picture: Option<Handle<Image>>,
    /// The same picture, when the app wants to see it.
    target: Option<ImageRenderTarget>,
    shows: InputNumber,
    small: Small,
}

impl View {
    /// Returns how many pixels one unit of the interface is.
    pub(crate) fn scale(&self) -> f32 {
        let target = self.target.as_ref();
        target.map_or(1.0, |target| target.scale_factor)
    }

    pub(crate) fn image(&self) -> Option<AssetId<Image>> {
        self.target.as_ref().map(|target| target.handle.id())
    }

    /// Returns the last input that Bevy heard of.
    pub(crate) const fn shows(&self) -> InputNumber {
        self.shows
    }

    /// Returns the small picture of what the selected camera sees.
    pub(crate) const fn small(&self) -> &Small {
        &self.small
    }

    pub(crate) const fn small_mut(&mut self) -> &mut Small {
        &mut self.small
    }

    /// Returns where the pointer of Bevy's picking is, which is the picture and not the window.
    pub(crate) fn picking_target(&self) -> Option<NormalizedRenderTarget> {
        self.target.clone().map(NormalizedRenderTarget::Image)
    }
}

pub(crate) fn note_input(world: &mut World, number: InputNumber) {
    world.resource_mut::<View>().shows = number;
}

/// Returns the window that stands for the view.
pub(crate) fn window(world: &mut World) -> Option<Entity> {
    let mut windows = world.query_filtered::<Entity, With<PrimaryWindow>>();
    windows.single(world).ok()
}

/// Returns how many pixels one unit of the interface is.
pub(crate) fn scale(world: &World) -> f32 {
    world.resource::<View>().scale()
}

/// Returns how high the view is, in units of the interface.
pub(crate) fn height(world: &mut World) -> f32 {
    let window = window(world).and_then(|window| world.get::<Window>(window));
    window.map_or(1.0, |window| window.resolution.height().max(1.0))
}

/// Makes the picture before anything is drawn into it.
///
/// Bevy looks up the format of the picture in what the graphics card has from the round before.
/// It takes another format when it finds nothing, and then has to make every pipeline twice.
pub(crate) fn prepare(world: &mut World) {
    if world.resource::<View>().picture.is_none() {
        let (picture, small) = (new_picture(world), new_picture(world));
        let mut view = world.resource_mut::<View>();
        view.picture = Some(picture);
        view.small.picture = Some(small);
    }
}

/// Gives the view another size, from the next picture on.
pub(crate) fn resize(world: &mut World, size: ViewSize) {
    prepare(world);
    let Some(handle) = world.resource::<View>().picture.clone() else {
        return;
    };
    let extent = Extent3d {
        width: size.pixels().width(),
        height: size.pixels().height(),
        depth_or_array_layers: 1,
    };
    let mut images = world.resource_mut::<Assets<Image>>();
    let old = images
        .get(&handle)
        .map(|image| image.texture_descriptor.size);
    // It stays the same picture for Bevy, see `prepare`. Asking for it to change it is a change.
    if old != Some(extent)
        && let Some(mut image) = images.get_mut(&handle)
    {
        image.texture_descriptor.size = extent;
    }
    let target = ImageRenderTarget {
        handle,
        scale_factor: size.scale(),
    };
    let before = world.resource_mut::<View>().target.replace(target);
    // Where the pointer was means another place now, so nothing can follow it from there.
    if old != Some(extent)
        || before.is_none_or(|before| before.scale_factor.to_bits() != size.scale().to_bits())
    {
        tools::let_go(world);
    }
    resize_window(world, size);
    camera::follow_view(world);
    let area = size.camera();
    small::place(world, area.filter(|area| area.is_in(size.pixels())));
}

fn new_picture(world: &mut World) -> Handle<Image> {
    let extent = Extent3d::default();
    let format = TextureFormat::Bgra8UnormSrgb;
    // It exists on the graphics card only, so nothing fills or uploads it.
    let usage = RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD;
    let mut image = Image::new_uninit(extent, TextureDimension::D2, format, usage);
    // The small picture is copied into the large one.
    image.texture_descriptor.usage = TextureUsages::RENDER_ATTACHMENT
        | TextureUsages::TEXTURE_BINDING
        | TextureUsages::COPY_SRC
        | TextureUsages::COPY_DST;
    world.resource_mut::<Assets<Image>>().add(image)
}

/// Does what `bevy_winit` does when a real window changes.
fn resize_window(world: &mut World, size: ViewSize) {
    let Some(entity) = window(world) else {
        return;
    };
    let Some(mut window) = world.get_mut::<Window>(entity) else {
        return;
    };
    let pixels = size.pixels();
    let new_scale = window.resolution.scale_factor().to_bits() != size.scale().to_bits();
    window.resolution.set_scale_factor(size.scale());
    window
        .resolution
        .set_physical_resolution(pixels.width(), pixels.height());
    let (width, height) = (window.resolution.width(), window.resolution.height());
    let scale_factor = f64::from(size.scale());
    if new_scale {
        input::write(
            world,
            WindowEvent::WindowBackendScaleFactorChanged(WindowBackendScaleFactorChanged {
                window: entity,
                scale_factor,
            }),
        );
        input::write(
            world,
            WindowEvent::WindowScaleFactorChanged(WindowScaleFactorChanged {
                window: entity,
                scale_factor,
            }),
        );
    }
    let resized = WindowResized {
        window: entity,
        width,
        height,
    };
    input::write(world, WindowEvent::WindowResized(resized));
}
