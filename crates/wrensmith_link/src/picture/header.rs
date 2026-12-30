// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::message::{InputNumber, PixelSize};
use crate::wire::Rubbish;

/// Marks the start of a picture, so that the two sides notice when they lose their place.
const START: [u8; 4] = *b"WPIC";

/// The start, the format, the width, the height, the number and the input.
pub(super) const HEADER: usize = 4 + 4 + 4 + 4 + 8 + 8;

/// The bytes of one pixel in every format that there is.
pub(super) const PIXEL: usize = 4;

/// What the four bytes of a pixel mean.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum PixelFormat {
    /// Blue, green, red and alpha, one byte each, in sRGB. Bevy calls it `Bgra8UnormSrgb`, and
    /// GPUI draws it as it is.
    Bgra8Srgb,
}

impl PixelFormat {
    fn code(self) -> u32 {
        match self {
            Self::Bgra8Srgb => 1,
        }
    }

    fn of(code: u32) -> Option<Self> {
        (code == 1).then_some(Self::Bgra8Srgb)
    }
}

/// What stands before the pixels of a picture.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Header {
    pub(super) format: PixelFormat,
    pub(super) size: PixelSize,
    pub(super) number: u64,
    pub(super) input: InputNumber,
}

impl Header {
    /// Returns how many bytes the pixels take.
    pub(super) fn bytes(self) -> usize {
        row_bytes(self.size).saturating_mul(rows(self.size))
    }

    pub(super) fn write(self) -> [u8; HEADER] {
        let mut header = [0; HEADER];
        let parts: [&[u8]; 6] = [
            &START,
            &self.format.code().to_be_bytes(),
            &self.size.width().to_be_bytes(),
            &self.size.height().to_be_bytes(),
            &self.number.to_be_bytes(),
            &self.input.0.to_be_bytes(),
        ];
        let bytes = parts.into_iter().flatten();
        for (to, from) in header.iter_mut().zip(bytes) {
            *to = *from;
        }
        header
    }

    pub(super) fn read(header: &[u8; HEADER]) -> Result<Self, Rubbish> {
        let mut rest = header.as_slice();
        Self::read_parts(&mut rest).ok_or(Rubbish::NoPicture)
    }

    fn read_parts(rest: &mut &[u8]) -> Option<Self> {
        if next(rest)? != START {
            return None;
        }
        let format = PixelFormat::of(u32::from_be_bytes(next(rest)?))?;
        let width = u32::from_be_bytes(next(rest)?);
        let height = u32::from_be_bytes(next(rest)?);
        Some(Self {
            format,
            size: PixelSize::new(width, height)?,
            number: u64::from_be_bytes(next(rest)?),
            input: InputNumber(u64::from_be_bytes(next(rest)?)),
        })
    }
}

fn next<const N: usize>(rest: &mut &[u8]) -> Option<[u8; N]> {
    let (part, after) = rest.split_first_chunk::<N>()?;
    *rest = after;
    Some(*part)
}

/// Returns the bytes in one row without space after it.
pub(super) fn row_bytes(size: PixelSize) -> usize {
    usize::try_from(size.width())
        .unwrap_or(usize::MAX)
        .saturating_mul(PIXEL)
}

pub(super) fn rows(size: PixelSize) -> usize {
    usize::try_from(size.height()).unwrap_or(usize::MAX)
}
