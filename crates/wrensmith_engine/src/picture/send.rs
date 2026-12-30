// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use bevy::render::render_resource::{Buffer, MapMode, PollType};
use bevy::render::renderer::RenderDevice;
use tracing::warn;
use wrensmith_link::engine::{Drawing, Link, PixelFormat};
use wrensmith_link::message::{InputNumber, PixelSize};

/// How long the graphics card may take before the picture is given up.
const LONGEST: Duration = Duration::from_secs(5);

/// A picture that the graphics card copies into a buffer.
pub(crate) struct Copied {
    buffer: Buffer,
    give_back: Sender<Buffer>,
    size: PixelSize,
    /// The bytes from one row to the next.
    step: usize,
    shows: InputNumber,
    /// Hears whether the buffer can be read.
    ready: Receiver<bool>,
}

impl Copied {
    /// Asks to read the buffer when the work that was handed in before this is done.
    pub(super) fn new(
        buffer: Buffer,
        give_back: Sender<Buffer>,
        size: PixelSize,
        step: usize,
        shows: InputNumber,
    ) -> Self {
        let (tell, ready) = channel();
        buffer.slice(..).map_async(MapMode::Read, move |mapped| {
            if tell.send(mapped.is_ok()).is_err() {
                // NOTE: our own design; nobody waits for it any more when the engine ends.
            }
        });
        Self {
            buffer,
            give_back,
            size,
            step,
            shows,
            ready,
        }
    }

    /// Waits for the graphics card.
    fn wait(self, device: &RenderDevice) -> Option<Drawing> {
        let limit = PollType::Wait {
            submission_index: None,
            timeout: Some(LONGEST),
        };
        // Bevy also asks the graphics card, so the answer can come while another thread does.
        if device.poll(limit).is_err() || self.ready.recv_timeout(LONGEST) != Ok(true) {
            return None;
        }
        let view = self.buffer.slice(..).get_mapped_range().ok()?;
        let pixels = Pixels {
            view: Some(view),
            buffer: self.buffer,
            give_back: self.give_back,
        };
        let format = PixelFormat::Bgra8Srgb;
        Drawing::new(self.size, format, self.step, pixels, self.shows).ok()
    }
}

/// The memory of the graphics card, until the picture is sent or a newer one takes its place.
struct Pixels<V: AsRef<[u8]>> {
    view: Option<V>,
    buffer: Buffer,
    give_back: Sender<Buffer>,
}

impl<V: AsRef<[u8]>> AsRef<[u8]> for Pixels<V> {
    fn as_ref(&self) -> &[u8] {
        self.view.as_ref().map_or(&[], AsRef::as_ref)
    }
}

impl<V: AsRef<[u8]>> Drop for Pixels<V> {
    fn drop(&mut self) {
        // The graphics card may only write again when nobody can read.
        drop(self.view.take());
        self.buffer.unmap();
        // NOTE: our own design; a buffer of an old size has nowhere to go and is freed.
        drop(self.give_back.send(self.buffer.clone()));
    }
}

/// Hands each picture to the app when the graphics card is done with it. It ends with the Bevy
/// app.
pub(crate) fn hand_over(device: &RenderDevice, pictures: &Receiver<Copied>, link: &Link) {
    for copied in pictures {
        if let Some(drawing) = copied.wait(device) {
            link.show(drawing);
        } else {
            warn!("a picture could not be read from the graphics card");
        }
    }
}
