// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::sync::mpsc::Sender;

use bevy::asset::AssetId;
use bevy::ecs::change_detection::{Res, ResMut};
use bevy::ecs::resource::Resource;
use bevy::image::Image;
use bevy::render::Extract;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::{
    CommandEncoderDescriptor, TexelCopyBufferInfo, TexelCopyBufferLayout,
};
use bevy::render::renderer::{RenderDevice, RenderQueue};
use bevy::render::texture::GpuImage;
use wrensmith_link::message::{InputNumber, PixelSize};

use super::pool::Pool;
use super::send::Copied;
use crate::view::View;

/// The bytes of a pixel in the format of the view.
const PIXEL: u32 = 4;

/// Copies the view out of the graphics card.
#[derive(Resource)]
pub(crate) struct Copier {
    pool: Pool,
    to: Sender<Copied>,
    view: Option<AssetId<Image>>,
    shows: InputNumber,
    missed: bool,
}

impl Copier {
    pub(super) fn new(to: Sender<Copied>) -> Self {
        Self {
            pool: Pool::new(),
            to,
            view: None,
            shows: InputNumber::default(),
            missed: false,
        }
    }

    /// Whether the last picture was drawn and never copied.
    pub(crate) const fn missed(&self) -> bool {
        self.missed
    }
}

pub(super) fn note_view(view: Extract<Res<View>>, mut copier: ResMut<Copier>) {
    copier.view = view.image();
    copier.shows = view.shows();
}

/// Tells the graphics card to copy the picture after it is drawn. It returns before that is done.
pub(super) fn copy(
    mut copier: ResMut<Copier>,
    images: Res<RenderAssets<GpuImage>>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
) {
    let Some(view) = copier.view else {
        return;
    };
    copier.missed = start_copy(&mut copier, images.get(view), &device, &queue).is_none();
}

fn start_copy(
    copier: &mut Copier,
    image: Option<&GpuImage>,
    device: &RenderDevice,
    queue: &RenderQueue,
) -> Option<()> {
    let image = image?;
    let extent = image.texture_descriptor.size;
    let size = PixelSize::new(extent.width, extent.height)?;
    let row = usize::try_from(extent.width.checked_mul(PIXEL)?).ok()?;
    let step = RenderDevice::align_copy_bytes_per_row(row);
    let bytes_per_row = u32::try_from(step).ok()?;
    let bytes = u64::from(bytes_per_row).checked_mul(u64::from(extent.height))?;
    let (buffer, give_back) = copier.pool.take(device, bytes)?;
    let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor {
        label: Some("picture for the app"),
    });
    encoder.copy_texture_to_buffer(
        image.texture.as_image_copy(),
        TexelCopyBufferInfo {
            buffer: &buffer,
            layout: TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bytes_per_row),
                rows_per_image: None,
            },
        },
        extent,
    );
    queue.submit([encoder.finish()]);
    // It ends when the app does, and then nobody needs the picture.
    let picture = Copied::new(buffer, give_back, size, step, copier.shows);
    copier.to.send(picture).ok()
}
