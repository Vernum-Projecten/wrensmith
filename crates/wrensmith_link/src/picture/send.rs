// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;
use std::io::{self, Write};

use super::PixelFormat;
use super::header::{Header, PIXEL, row_bytes, rows};
use crate::channel::ROOM_FOR_PICTURES;
use crate::message::{InputNumber, PixelSize};
use crate::queue::Queue;

/// A picture that the engine drew.
///
/// It holds the memory with the pixels until they are sent, or until a newer picture takes
/// its place. This can be the memory that the graphics card wrote to, so nothing is copied
/// on the thread that draws. Dropping it gives that memory back.
pub struct Drawing {
    size: PixelSize,
    format: PixelFormat,
    input: InputNumber,
    /// The bytes from the start of one row to the next. Graphics cards put space between them.
    step: usize,
    pixels: Box<dyn AsRef<[u8]> + Send>,
}

/// The pixels do not fit the size of the picture.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
#[error("the pixels do not fit the size of the picture")]
pub struct DrawingError;

impl Drawing {
    /// Describes a picture that starts with its top row.
    ///
    /// `step` is the number of bytes from the start of one row to the start of the next.
    /// `input` is the last input that this picture shows.
    ///
    /// # Errors
    ///
    /// Returns an error when `pixels` is too short, or a row is longer than `step`.
    pub fn new(
        size: PixelSize,
        format: PixelFormat,
        step: usize,
        pixels: impl AsRef<[u8]> + Send + 'static,
        input: InputNumber,
    ) -> Result<Self, DrawingError> {
        let row = row_bytes(size);
        let needed = step
            .checked_mul(rows(size).saturating_sub(1))
            .and_then(|before| before.checked_add(row));
        let there = pixels.as_ref().len();
        if step < row || !step.is_multiple_of(PIXEL) || needed.is_none_or(|needed| there < needed) {
            return Err(DrawingError);
        }
        Ok(Self {
            size,
            format,
            input,
            step,
            pixels: Box::new(pixels),
        })
    }
}

impl fmt::Debug for Drawing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Drawing")
            .field("size", &self.size)
            .field("input", &self.input)
            .finish_non_exhaustive()
    }
}

impl Drawing {
    /// The last input that it shows.
    pub(crate) const fn input(&self) -> InputNumber {
        self.input
    }
}

/// A picture with its number. A number that is missing at the other side was skipped.
#[derive(Debug)]
pub(crate) struct Numbered {
    pub(crate) number: u64,
    pub(crate) drawing: Drawing,
}

/// Sends the newest picture each time, until the queue closes or the connection breaks.
pub(crate) fn send(mut to: impl Write, waiting: &Queue<Numbered>) -> io::Result<()> {
    let mut packed = Vec::new();
    while let Some(Numbered { number, drawing }) = waiting.take_waiting() {
        let header = Header {
            format: drawing.format,
            size: drawing.size,
            number,
            input: drawing.input,
        };
        to.write_all(&header.write())?;
        write_pixels(&mut to, &drawing, header.bytes(), &mut packed)?;
    }
    Ok(())
}

/// Writes the rows without the space between them.
fn write_pixels(
    to: &mut impl Write,
    drawing: &Drawing,
    bytes: usize,
    packed: &mut Vec<u8>,
) -> io::Result<()> {
    let pixels = drawing.pixels.as_ref().as_ref();
    let row = row_bytes(drawing.size);
    if drawing.step == row {
        // More than fits on its way at once would have to wait in the memory of the system.
        for part in pixels
            .get(..bytes)
            .unwrap_or(pixels)
            .chunks(ROOM_FOR_PICTURES)
        {
            to.write_all(part)?;
        }
        return Ok(());
    }
    packed.clear();
    let all_rows = pixels.chunks(drawing.step).take(rows(drawing.size));
    for line in all_rows {
        packed.extend_from_slice(line.get(..row).unwrap_or(line));
        if packed.len() >= ROOM_FOR_PICTURES {
            to.write_all(packed)?;
            packed.clear();
        }
    }
    to.write_all(packed)
}
