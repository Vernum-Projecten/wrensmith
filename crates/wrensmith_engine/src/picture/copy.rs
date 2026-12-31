// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::sync::mpsc::Sender;
use std::time::Instant;

use bevy::asset::AssetId;
use bevy::ecs::change_detection::{Mut, Res, ResMut};
use bevy::ecs::resource::Resource;
use bevy::ecs::world::World;
use bevy::image::Image;
use bevy::render::Extract;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::{
    Buffer, BufferDescriptor, BufferUsages, CommandEncoderDescriptor, PipelineCache,
    TexelCopyBufferInfo, TexelCopyBufferLayout,
};
use bevy::render::renderer::{RenderDevice, RenderQueue};
use bevy::render::texture::GpuImage;
use wrensmith_link::message::{InputNumber, PixelSize};

use super::pipelines::{Pipelines, Progress};
use super::pool::Pool;
use super::send::Copied;
use crate::show::Samples;
use crate::view::View;

/// The bytes of a pixel in the format of the view.
const PIXEL: u32 = 4;

/// The bytes of the number that comes after the pixels.
const NUMBER: u64 = 8;

/// Copies the view out of the graphics card.
#[derive(Resource)]
pub(crate) struct Copier {
    pool: Pool,
    to: Sender<Copied>,
    view: Option<AssetId<Image>>,
    shows: InputNumber,
    /// The number of the last copy. The first one is 1, because fresh memory holds zeros.
    number: u64,
    /// Where the number waits on the graphics card.
    mark: Option<Buffer>,
    last: Last,
    /// Whether only what the tools need later is being made. The scene shows whole meanwhile.
    prepares: bool,
}

/// What became of the last picture.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Last {
    /// The app gets it.
    Sent,
    /// The app gets it, and something is missing in it.
    SentWithGaps,
    /// The app does not get it.
    HeldBack,
}

/// What the main loop has to know before it draws.
#[derive(Clone, Copy, Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each one is an answer by itself"
)]
pub(crate) struct Outlook {
    /// Whether the app lacks something that can be drawn now.
    pub(crate) owes: bool,
    /// Whether a picture that is drawn now would reach the app. When not, it soon does.
    pub(crate) can_send: bool,
    /// Whether everything is ready that Bevy wants to draw.
    pub(crate) is_whole: bool,
    /// Whether the view lacks something for a long time, because it is still being prepared.
    pub(crate) is_late: bool,
    /// Whether the app has every picture that was drawn.
    pub(crate) has_all: bool,
}

impl Copier {
    pub(super) fn new(to: Sender<Copied>) -> Self {
        Self {
            pool: Pool::new(),
            to,
            view: None,
            shows: InputNumber::default(),
            number: 0,
            mark: None,
            last: Last::Sent,
            prepares: false,
        }
    }

    fn outlook(&mut self, progress: Progress) -> Outlook {
        let has_room = self.pool.has_room();
        if self.pool.lost_one() {
            self.last = Last::HeldBack;
        }
        let owes = match self.last {
            Last::Sent => false,
            // A shader only comes in while something is drawn.
            Last::SentWithGaps if self.prepares => {
                matches!(progress, Progress::Complete | Progress::NotBegun)
            }
            Last::SentWithGaps => progress == Progress::Complete,
            Last::HeldBack => true,
        };
        Outlook {
            owes,
            can_send: has_room && (self.prepares || progress != Progress::Making),
            is_whole: progress == Progress::Complete,
            is_late: progress == Progress::Late && !self.prepares,
            has_all: self.pool.is_idle(),
        }
    }
}

/// Moves the pipelines on, and says whether it makes sense to draw. Drawing while something is
/// not ready would take the time of the processor that makes it.
pub(crate) fn look_ahead(render: &mut World) -> Outlook {
    let now = Instant::now();
    render.resource_scope(|render, mut copier: Mut<Copier>| {
        render.resource_mut::<PipelineCache>().process_queue();
        if copier.view.is_none() {
            // Nobody waits for a picture, so nothing is late.
            return copier.outlook(Progress::Complete);
        }
        let progress = render.resource_scope(|render, mut pipelines: Mut<Pipelines>| {
            pipelines.look(render.resource::<PipelineCache>(), now)
        });
        copier.outlook(progress)
    })
}

pub(super) fn note_view(
    view: Extract<Res<View>>,
    samples: Extract<Res<Samples>>,
    mut copier: ResMut<Copier>,
) {
    copier.prepares = samples.are_drawn();
    copier.view = view.image();
    copier.shows = view.shows();
}

/// Tells the graphics card to copy the picture after it is drawn. It returns before that is done.
pub(super) fn copy(
    mut copier: ResMut<Copier>,
    mut pipelines: ResMut<Pipelines>,
    cache: Res<PipelineCache>,
    images: Res<RenderAssets<GpuImage>>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
) {
    let Some(view) = copier.view else {
        copier.last = Last::Sent;
        return;
    };
    let now = Instant::now();
    let progress = pipelines.look(&cache, now);
    if progress == Progress::Complete {
        pipelines.done(&cache, now);
    }
    let is_sent = (copier.prepares || progress.is_worth_sending())
        && start_copy(&mut copier, images.get(view), &device, &queue).is_some();
    copier.last = match progress {
        _ if !is_sent => Last::HeldBack,
        Progress::Complete => Last::Sent,
        _ => Last::SentWithGaps,
    };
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
    let (buffer, give_back) = copier.pool.take(device, bytes.checked_add(NUMBER)?)?;
    // NOTE: macOS can ignore all work after a fault, and wgpu 30.0.2 says nothing (its issue 9545).
    // The number then stays an old one. It finds no single lost piece of work, and it goes when
    // wgpu tells such a fault, see `docs/research.md`.
    copier.number = copier.number.checked_add(1)?;
    let mark = copier.mark.get_or_insert_with(|| {
        device.create_buffer(&BufferDescriptor {
            label: Some("number of the picture"),
            size: NUMBER,
            usage: BufferUsages::COPY_SRC | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    });
    queue.write_buffer(mark, 0, &copier.number.to_le_bytes());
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
    encoder.copy_buffer_to_buffer(mark, 0, &buffer, bytes, NUMBER);
    queue.submit([encoder.finish()]);
    // It ends when the app does, and then nobody needs the picture.
    let picture = Copied::new(buffer, give_back, size, step, copier.shows, copier.number);
    copier.to.send(picture).ok()
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use super::{Copier, Last, Progress};

    #[test]
    fn a_picture_that_was_held_back_comes_when_it_is_complete() {
        let mut copier = Copier::new(channel().0);
        copier.last = Last::HeldBack;
        let outlook = copier.outlook(Progress::Making);
        assert!(outlook.owes && !outlook.can_send);
        for progress in [Progress::NotBegun, Progress::Complete] {
            let outlook = copier.outlook(progress);
            assert!(
                outlook.owes && outlook.can_send,
                "drawing brings the shader in"
            );
        }
    }

    #[test]
    fn the_scene_shows_while_the_tools_are_prepared() {
        let mut copier = Copier::new(channel().0);
        copier.prepares = true;
        copier.last = Last::SentWithGaps;
        for progress in [Progress::Making, Progress::Late] {
            let outlook = copier.outlook(progress);
            assert!(outlook.can_send && !outlook.is_late, "{progress:?}");
            assert!(!outlook.owes && !outlook.is_whole, "{progress:?}");
        }
        let outlook = copier.outlook(Progress::NotBegun);
        assert!(outlook.owes, "drawing brings the shader in");
        let outlook = copier.outlook(Progress::Complete);
        assert!(outlook.owes && outlook.is_whole);
    }

    #[test]
    fn a_picture_that_could_not_be_read_is_drawn_again() {
        let mut copier = Copier::new(channel().0);
        assert!(!copier.outlook(Progress::Complete).owes);
        copier.pool.give_back.send(None).expect("the pool listens");
        let outlook = copier.outlook(Progress::Complete);
        assert!(outlook.owes && outlook.can_send);
    }

    #[test]
    fn a_picture_with_gaps_is_sent_once_and_again_when_it_is_complete() {
        let mut copier = Copier::new(channel().0);
        copier.last = Last::HeldBack;
        let outlook = copier.outlook(Progress::Late);
        assert!(outlook.owes && outlook.can_send);
        copier.last = Last::SentWithGaps;
        let outlook = copier.outlook(Progress::Late);
        assert!(
            !outlook.owes && outlook.can_send && outlook.is_late,
            "what the user does still shows"
        );
        let outlook = copier.outlook(Progress::Complete);
        assert!(outlook.owes && !outlook.is_late);
    }
}
