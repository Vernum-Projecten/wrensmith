// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use bevy::render::render_resource::{Buffer, BufferDescriptor, BufferUsages};
use bevy::render::renderer::{RenderDevice, RenderQueue};

/// So many drawings have a mark of their own, and a loss further back stays unseen. While shaders are being
/// made, many go by before one is sent.
const MOST: u64 = 1024;

/// The bytes of one mark.
const MARK: u64 = 8;

/// All marks together.
pub(super) const BYTES: usize = 8192;

/// Numbers that prove that the graphics card got what the engine wrote for each drawing.
///
/// NOTE: macOS can lose a piece of work after a fault, and wgpu 30.0.2 says nothing (its issue 9545). wgpu
/// sends all that is written before a drawing as one piece, so its mark is lost together with the meshes,
/// pictures and values beside it. Each pass of the drawing is a piece by itself, and nothing here notices a
/// lost one. All of this goes when wgpu tells such a fault, see `docs/research.md`.
#[derive(Default)]
pub(super) struct Marks {
    /// The number of the last drawing. The first one is 1, because fresh memory holds zeros.
    last: u64,
    buffer: Option<Buffer>,
}

impl Marks {
    /// Writes the next number to its place, where the one from [`MOST`] drawings before stands.
    pub(super) fn add(&mut self, device: &RenderDevice, queue: &RenderQueue) {
        self.last = self.last.wrapping_add(1);
        let buffer = self.buffer.get_or_insert_with(|| {
            device.create_buffer(&BufferDescriptor {
                label: Some("numbers of the drawings"),
                size: MOST * MARK,
                usage: BufferUsages::COPY_SRC | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        });
        queue.write_buffer(buffer, self.last % MOST * MARK, &self.last.to_le_bytes());
    }

    /// Returns all of them, after the first drawing.
    pub(super) const fn buffer(&self) -> Option<&Buffer> {
        self.buffer.as_ref()
    }

    pub(super) const fn last(&self) -> u64 {
        self.last
    }
}

/// Returns the first drawing whose mark did not come, when this one was the last.
pub(super) fn find_lost(marks: &[u8; BYTES], last: u64) -> Option<u64> {
    let first = last.saturating_sub(MOST - 1).max(1);
    let (marks, _) = marks.as_chunks();
    (first..=last).find(|number| {
        let place = usize::try_from(number % MOST).ok();
        let mark = place.and_then(|place| marks.get(place));
        mark.is_none_or(|mark| u64::from_le_bytes(*mark) != *number)
    })
}

#[cfg(test)]
mod tests {
    use super::{BYTES, MARK, MOST, find_lost};

    /// Writes the marks of these drawings, in their order.
    fn marks(drawings: impl IntoIterator<Item = u64>) -> [u8; BYTES] {
        let mut all = [0; BYTES];
        for number in drawings {
            let place = usize::try_from(number % MOST).unwrap();
            all.as_chunks_mut().0[place] = number.to_le_bytes();
        }
        all
    }

    #[test]
    fn a_lost_drawing_is_found_also_when_later_ones_came() {
        assert_eq!(usize::try_from(MOST * MARK), Ok(BYTES));
        for last in [1, 2, 700, MOST - 1, MOST, MOST + 1, 5000] {
            assert_eq!(find_lost(&marks(1..=last), last), None, "{last}");
            assert_eq!(find_lost(&marks(1..last), last), Some(last), "the last one");
            for lost in [1, 2, 699, 4500].into_iter().filter(|lost| *lost < last) {
                let found = find_lost(&marks((1..=last).filter(|it| *it != lost)), last);
                let is_kept = last - lost < MOST;
                assert_eq!(found, is_kept.then_some(lost), "{lost} of {last}");
            }
        }
    }

    #[test]
    fn memory_that_nobody_wrote_is_found() {
        assert_eq!(find_lost(&[0; BYTES], 1), Some(1));
        assert_eq!(find_lost(&marks(1..=9), 12), Some(10), "all is ignored");
    }
}
