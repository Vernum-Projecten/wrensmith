// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The picture of the open scene, the camera in it, and the window that Bevy believes in.

mod camera;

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

use crate::input;
#[cfg(test)]
pub(crate) use camera::ViewCamera;
pub(crate) use camera::{Stand, first_stand, look};

pub(crate) struct ViewPlugin;

impl Plugin for ViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<View>();
        camera::add_to(app);
    }
}

/// The picture that the app sees. It is closed until the app says how large it is.
#[derive(Default, Resource)]
pub(crate) struct View {
    target: Option<ImageRenderTarget>,
    shows: InputNumber,
}

impl View {
    pub(crate) fn image(&self) -> Option<AssetId<Image>> {
        self.target.as_ref().map(|target| target.handle.id())
    }

    /// Returns the last input that Bevy heard of.
    pub(crate) const fn shows(&self) -> InputNumber {
        self.shows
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

/// Gives the view another size, from the next picture on.
pub(crate) fn resize(world: &mut World, size: ViewSize) {
    let (width, height) = (size.pixels().width(), size.pixels().height());
    let same_size = world.resource::<View>().target.clone().filter(|target| {
        let images = world.resource::<Assets<Image>>();
        let image = images.get(&target.handle);
        image.is_some_and(|image| image.width() == width && image.height() == height)
    });
    let handle = same_size.map_or_else(|| new_picture(world, width, height), |same| same.handle);
    let target = ImageRenderTarget {
        handle,
        scale_factor: size.scale(),
    };
    world.resource_mut::<View>().target = Some(target);
    resize_window(world, size);
    camera::follow_view(world);
}

fn new_picture(world: &mut World, width: u32, height: u32) -> Handle<Image> {
    let extent = Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let format = TextureFormat::Bgra8UnormSrgb;
    // It exists on the graphics card only, so nothing fills or uploads it.
    let usage = RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD;
    let mut image = Image::new_uninit(extent, TextureDimension::D2, format, usage);
    image.texture_descriptor.usage =
        TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_SRC;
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
