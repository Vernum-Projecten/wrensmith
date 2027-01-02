// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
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
    CommandEncoder, CommandEncoderDescriptor, PipelineCache, PollType, TexelCopyBufferInfo,
    TexelCopyBufferLayout,
};
use bevy::render::renderer::{RenderDevice, RenderQueue};
use bevy::render::texture::GpuImage;
use wrensmith_link::message::{InputNumber, PixelArea, PixelSize};

use super::marks::Marks;
use super::pipelines::{Look, Pipelines, Progress};
use super::pool::Pool;
use super::send::Copied;
use crate::select::SelectedHere;
use crate::show::Samples;
use crate::view::View;

/// The bytes of a pixel in the format of the view.
const PIXEL: u32 = 4;

/// Copies the view out of the graphics card.
#[derive(Resource)]
pub(crate) struct Copier {
    pool: Pool,
    to: Sender<Copied>,
    view: Option<AssetId<Image>>,
    /// The small picture of a camera, and where in the view it goes.
    small: Option<(AssetId<Image>, PixelArea)>,
    shows: InputNumber,
    marks: Marks,
    last: Last,
    /// What is drawn without a view, such as the small pictures of files.
    unseen: Unseen,
    /// Whether only what the tools need later is missing. The scene shows whole meanwhile.
    prepares: bool,
    /// Whether the tools have something to show.
    uses_tools: bool,
}

/// What became of the last picture.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Last {
    /// The app gets it.
    Sent,
    /// The app gets it, and something is missing in it, of the scene or only of the tools.
    SentWithGaps { of_scene: bool },
    /// The app does not get it.
    HeldBack,
}

/// The drawings without a view that the graphics card did not finish yet.
///
/// A view has a limit of its own, the buffers of its pictures. Without one, a computer that draws with its processor got
/// sixty new drawings a second and finished far fewer, until they filled its memory.
#[derive(Default)]
struct Unseen {
    under_way: Arc<AtomicUsize>,
}

impl Unseen {
    /// One is drawn, and the next one waits so that the graphics card never rests.
    const MOST: usize = 2;

    fn has_room(&self) -> bool {
        self.under_way.load(Ordering::Relaxed) < Self::MOST
    }

    /// Notes that a drawing was handed in.
    fn begin(&self, queue: &RenderQueue) {
        self.under_way.fetch_add(1, Ordering::Relaxed);
        let under_way = Arc::clone(&self.under_way);
        queue.on_submitted_work_done(move || {
            under_way.fetch_sub(1, Ordering::Relaxed);
        });
    }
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
    /// Whether the view lacks the line around the selection or the handles for a long time.
    pub(crate) lacks_tools: bool,
    /// Whether the app has every picture that was drawn.
    pub(crate) has_all: bool,
}

impl Copier {
    pub(super) fn new(to: Sender<Copied>) -> Self {
        Self {
            pool: Pool::new(),
            to,
            view: None,
            small: None,
            shows: InputNumber::default(),
            marks: Marks::default(),
            last: Last::Sent,
            unseen: Unseen::default(),
            prepares: false,
            uses_tools: false,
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
            Last::SentWithGaps { of_scene } if self.prepares => {
                // The scene is whole now, and the app has to see that before the tools are ready.
                of_scene || matches!(progress, Progress::Complete | Progress::NotBegun)
            }
            Last::SentWithGaps { .. } => progress == Progress::Complete,
            Last::HeldBack => true,
        };
        Outlook {
            owes,
            can_send: has_room && (self.prepares || progress != Progress::Making),
            is_whole: progress == Progress::Complete,
            is_late: progress == Progress::Late && !self.prepares,
            lacks_tools: progress == Progress::Late && self.prepares && self.uses_tools,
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
            // Nobody else asks the graphics card how far it is. When it is gone, `CardWatch` says so.
            drop(render.resource::<RenderDevice>().poll(PollType::Poll));
            // Nobody waits for a picture, so nothing is late.
            let outlook = copier.outlook(Progress::Complete);
            let can_send = outlook.can_send && copier.unseen.has_room();
            return Outlook {
                can_send,
                ..outlook
            };
        }
        let look = render.resource_scope(|render, mut pipelines: Mut<Pipelines>| {
            pipelines.look(render.resource::<PipelineCache>(), now)
        });
        copier.prepares = look.only_samples;
        copier.outlook(look.progress)
    })
}

pub(super) fn note_view(
    view: Extract<Res<View>>,
    samples: Extract<Res<Samples>>,
    selected: Extract<SelectedHere>,
    mut copier: ResMut<Copier>,
    mut pipelines: ResMut<Pipelines>,
    cache: Res<PipelineCache>,
) {
    pipelines.sort(cache.pipelines().count());
    // The view waits for no program that only the small picture of a camera needs.
    pipelines.draw_samples(samples.are_drawn() || view.small().is_new());
    copier.uses_tools = selected.entities().next().is_some();
    copier.view = view.image();
    copier.small = view.small().shown();
    copier.shows = view.shows();
}

/// Marks the picture that is drawn next.
pub(super) fn mark(mut copier: ResMut<Copier>, device: Res<RenderDevice>, queue: Res<RenderQueue>) {
    copier.marks.add(&device, &queue);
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
        copier.unseen.begin(&queue);
        return;
    };
    let now = Instant::now();
    let Look {
        progress,
        only_samples,
    } = pipelines.look(&cache, now);
    copier.prepares = only_samples;
    if progress == Progress::Complete {
        pipelines.done(&cache, now);
    } else if only_samples {
        pipelines.scene_done();
    }
    let is_sent = (copier.prepares || progress.is_worth_sending())
        && start_copy(&mut copier, &images, view, &device, &queue).is_some();
    copier.last = match progress {
        _ if !is_sent => Last::HeldBack,
        Progress::Complete => Last::Sent,
        _ => Last::SentWithGaps {
            of_scene: !only_samples,
        },
    };
}

fn start_copy(
    copier: &mut Copier,
    images: &RenderAssets<GpuImage>,
    view: AssetId<Image>,
    device: &RenderDevice,
    queue: &RenderQueue,
) -> Option<()> {
    let image = images.get(view)?;
    let extent = image.texture_descriptor.size;
    let size = PixelSize::new(extent.width, extent.height)?;
    let row = usize::try_from(extent.width.checked_mul(PIXEL)?).ok()?;
    let step = RenderDevice::align_copy_bytes_per_row(row);
    let bytes_per_row = u32::try_from(step).ok()?;
    let bytes = u64::from(bytes_per_row).checked_mul(u64::from(extent.height))?;
    let marks = copier.marks.buffer()?;
    let (buffer, give_back) = copier.pool.take(device, bytes.checked_add(marks.size())?)?;
    let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor {
        label: Some("picture for the app"),
    });
    if let Some((small, area)) = copier.small
        && let Some(small) = images.get(small)
    {
        lay_over(&mut encoder, small, image, area);
    }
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
    encoder.copy_buffer_to_buffer(marks, 0, &buffer, bytes, marks.size());
    queue.submit([encoder.finish()]);
    // It ends when the app does, and then nobody needs the picture.
    let picture = Copied::new(
        buffer,
        give_back,
        size,
        step,
        copier.shows,
        copier.marks.last(),
    );
    copier.to.send(picture).ok()
}

/// Lays the small picture over its part of the view. One of another size does not go there, and the next one fits.
fn lay_over(encoder: &mut CommandEncoder, small: &GpuImage, view: &GpuImage, area: PixelArea) {
    let (whole, extent) = (view.texture_descriptor.size, small.texture_descriptor.size);
    let fits = PixelSize::new(whole.width, whole.height).is_some_and(|whole| area.is_in(whole));
    if !fits || (extent.width, extent.height) != (area.size.width(), area.size.height()) {
        return;
    }
    let mut to = view.texture.as_image_copy();
    (to.origin.x, to.origin.y) = (area.left, area.top);
    encoder.copy_texture_to_texture(small.texture.as_image_copy(), to, extent);
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use bevy::render::render_resource::PollType;

    use super::{Copier, Last, Progress, Unseen};
    use crate::start::tests::open_card;

    #[test]
    fn a_graphics_card_that_is_behind_gets_no_more_drawings() {
        let (device, queue) = open_card();
        let unseen = Unseen::default();
        for _ in 0..Unseen::MOST {
            assert!(unseen.has_room());
            unseen.begin(&queue);
        }
        assert!(!unseen.has_room());
        device
            .poll(PollType::wait_indefinitely())
            .expect("it finishes");
        assert!(unseen.has_room());
    }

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
        copier.last = Last::SentWithGaps { of_scene: false };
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
    fn the_last_part_of_the_scene_does_not_wait_for_the_tools() {
        let mut copier = Copier::new(channel().0);
        copier.last = Last::SentWithGaps { of_scene: true };
        assert!(copier.outlook(Progress::Late).is_late);
        copier.prepares = true;
        for progress in [Progress::Making, Progress::Late] {
            let outlook = copier.outlook(progress);
            assert!(outlook.owes && outlook.can_send, "{progress:?}");
        }
    }

    /// The line around the selection is one of those programs.
    #[test]
    fn the_app_hears_that_the_tools_are_prepared_when_somebody_uses_them() {
        let mut copier = Copier::new(channel().0);
        copier.prepares = true;
        assert!(!copier.outlook(Progress::Late).lacks_tools);
        copier.uses_tools = true;
        assert!(
            !copier.outlook(Progress::Making).lacks_tools,
            "it may be ready at once"
        );
        let outlook = copier.outlook(Progress::Late);
        assert!(outlook.lacks_tools && outlook.can_send);
        copier.prepares = false;
        assert!(!copier.outlook(Progress::Complete).lacks_tools);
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
        copier.last = Last::SentWithGaps { of_scene: true };
        let outlook = copier.outlook(Progress::Late);
        assert!(
            !outlook.owes && outlook.can_send && outlook.is_late,
            "what the user does still shows"
        );
        let outlook = copier.outlook(Progress::Complete);
        assert!(outlook.owes && !outlook.is_late);
    }
}
