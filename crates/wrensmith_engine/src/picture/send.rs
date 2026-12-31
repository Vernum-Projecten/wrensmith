// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use bevy::render::render_resource::{Buffer, MapMode, PollType};
use bevy::render::renderer::RenderDevice;
use tracing::{error, warn};
use wrensmith_link::engine::{Drawing, PixelFormat};
use wrensmith_link::message::{InputNumber, PixelSize, ReasonCode};

use super::marks;
use super::pool::GiveBack;
use crate::start::explain;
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
    /// The last drawing that it shows. The marks of the drawings come after the pixels.
    drawing: u64,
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
        drawing: u64,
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
            drawing,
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
        let (pixels, marks) = view.split_last_chunk().ok_or(Failed::Unreadable)?;
        if let Some(lost) = marks::find_lost(marks, self.drawing) {
            error!(
                drawing = self.drawing,
                lost, "the graphics card ignored work"
            );
            return Err(Failed::Ignored);
        }
        let end = pixels.len();
        let pixels = Pixels {
            view: Some(view),
            end,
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
    /// The graphics card did not do the work and said nothing, so the memory holds something old.
    Ignored,
}

/// The memory of the graphics card, until the picture is sent or a newer one takes its place.
struct Pixels<V: AsRef<[u8]>> {
    view: Option<V>,
    /// How many bytes are pixels.
    end: usize,
    buffer: Buffer,
    give_back: GiveBack,
}

impl<V: AsRef<[u8]>> AsRef<[u8]> for Pixels<V> {
    fn as_ref(&self) -> &[u8] {
        let all = self.view.as_ref().map_or(&[][..], AsRef::as_ref);
        all.get(..self.end).unwrap_or_default()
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
    mut show: impl FnMut(Drawing),
) -> Result<(), Trouble> {
    for copied in pictures {
        match copied.wait(device) {
            Ok(drawing) => show(drawing),
            Err(Failed::Unreadable) => {
                warn!("a picture could not be read from the graphics card");
            }
            // Every picture after this one would be as old, and only another engine helps.
            Err(Failed::Ignored) => return Err(explain(ReasonCode::GraphicsLost)),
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

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use wrensmith_link::message::{InputNumber, PixelSize, ReasonCode};

    use bevy::render::render_resource::CommandEncoderDescriptor;

    use super::{Copied, hand_over};
    use crate::picture::marks::Marks;
    use crate::picture::pool::Pool;
    use crate::start::explain;
    use crate::start::tests::open_card;

    /// Two rows of 64 pixels.
    const PIXELS: u64 = 512;

    #[test]
    fn a_picture_that_the_card_did_not_copy_is_never_shown() {
        let (device, queue) = open_card();
        let mut pool = Pool::new();
        let mut marks = Marks::default();
        // Draws so many times, and copies the last one or not. Says what the app gets then.
        let mut copy = |drawings: u64, is_copied: bool| {
            for _ in 0..drawings {
                marks.add(&device, &queue);
            }
            let from = marks.buffer().expect("a drawing");
            let (buffer, give_back) = pool.take(&device, PIXELS + from.size()).expect("a buffer");
            let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor::default());
            if is_copied {
                encoder.copy_buffer_to_buffer(from, 0, &buffer, PIXELS, from.size());
            }
            queue.submit([encoder.finish()]);
            let size = PixelSize::new(64, 2).expect("a size");
            let shows = InputNumber::default();
            let (send, pictures) = channel();
            let picture = Copied::new(buffer, give_back, size, 256, shows, marks.last());
            send.send(picture).expect("somebody listens");
            drop(send);
            let mut count = 0;
            let ended = hand_over(&device, &pictures, |_| count += 1);
            (count, ended.err())
        };
        let lost = Some(explain(ReasonCode::GraphicsLost));
        assert_eq!(copy(1, false), (0, lost.clone()), "fresh memory");
        assert_eq!(copy(1, true), (1, None));
        assert_eq!(copy(3, true), (1, None), "two of them were not sent");
        assert_eq!(copy(1, false), (0, lost), "the memory of the one before");
    }
}
