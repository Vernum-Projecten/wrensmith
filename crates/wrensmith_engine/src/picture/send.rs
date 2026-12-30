// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use bevy::render::render_resource::{Buffer, MapMode, PollType};
use bevy::render::renderer::RenderDevice;
use tracing::warn;
use wrensmith_link::engine::{Drawing, Link, PixelFormat};
use wrensmith_link::message::{InputNumber, PixelSize, ReasonCode};

use super::pool::GiveBack;
use crate::trouble::Trouble;

/// How long to wait for the graphics card before the log says so.
const SLOW: Duration = Duration::from_secs(5);

/// How long the graphics card may take for one picture. A driver that draws with the processor
/// can need many seconds, and one that hangs never comes back.
const LONGEST: Duration = Duration::from_secs(60);

/// A picture that the graphics card copies into a buffer.
pub(crate) struct Copied {
    buffer: Buffer,
    give_back: GiveBack,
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
        give_back: GiveBack,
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
    fn wait(self, device: &RenderDevice) -> Result<Drawing, Failed> {
        let limit = PollType::Wait {
            submission_index: None,
            timeout: Some(SLOW),
        };
        let start = Instant::now();
        // The only thing that can go wrong here is the time limit.
        while device.poll(limit.clone()).is_err() {
            if start.elapsed() > LONGEST {
                return Err(Failed::Hangs);
            }
            warn!(waited = ?start.elapsed(), "the graphics card is slow");
        }
        // Bevy also asks the graphics card, so the answer can come while another thread does.
        let view = match self.ready.recv_timeout(SLOW) {
            Ok(true) => self.buffer.slice(..).get_mapped_range().ok(),
            _ => None,
        };
        let Some(view) = view else {
            // NOTE: our own design; the pool may be gone when the engine ends.
            drop(self.give_back.send(None));
            return Err(Failed::Unreadable);
        };
        let pixels = Pixels {
            view: Some(view),
            buffer: self.buffer,
            give_back: self.give_back,
        };
        let format = PixelFormat::Bgra8Srgb;
        Drawing::new(self.size, format, self.step, pixels, self.shows)
            .map_err(|_error| Failed::Unreadable)
    }
}

/// Why a picture does not reach the app.
enum Failed {
    /// Only this one is lost.
    Unreadable,
    /// The graphics card does nothing any more.
    Hangs,
}

/// The memory of the graphics card, until the picture is sent or a newer one takes its place.
struct Pixels<V: AsRef<[u8]>> {
    view: Option<V>,
    buffer: Buffer,
    give_back: GiveBack,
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
        // NOTE: our own design; the pool may be gone when the engine ends.
        drop(self.give_back.send(Some(self.buffer.clone())));
    }
}

/// Hands each picture to the app when the graphics card is done with it. It ends with the Bevy
/// app, or with what to tell the user when the graphics card hangs.
pub(crate) fn hand_over(
    device: &RenderDevice,
    pictures: &Receiver<Copied>,
    link: &Link,
) -> Result<(), Trouble> {
    for copied in pictures {
        match copied.wait(device) {
            Ok(drawing) => link.show(drawing),
            Err(Failed::Unreadable) => {
                warn!("a picture could not be read from the graphics card");
            }
            Err(Failed::Hangs) => {
                return Err(Trouble::new(
                    ReasonCode::GraphicsHang,
                    "The graphics card does not answer any more, so the view stopped.",
                ));
            }
        }
    }
    Ok(())
}
