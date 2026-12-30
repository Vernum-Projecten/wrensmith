// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;
use std::io::Read;

use super::PixelFormat;
use super::header::{HEADER, Header};
use crate::message::{InputNumber, PixelSize};
use crate::queue::Queue;
use crate::wire::ReadError;

/// A picture that arrived in the app.
#[derive(Clone, Eq, PartialEq)]
pub struct Picture {
    header: Header,
    pixels: Vec<u8>,
}

impl Picture {
    /// Returns the number of the picture. A gap means that pictures were skipped, because
    /// newer ones were there.
    #[must_use]
    pub const fn number(&self) -> u64 {
        self.header.number
    }

    /// Returns the last input that the picture shows.
    #[must_use]
    pub const fn input(&self) -> InputNumber {
        self.header.input
    }

    /// Returns how many pixels it has. After a change of the view, some pictures still have
    /// the old size.
    #[must_use]
    pub const fn size(&self) -> PixelSize {
        self.header.size
    }

    /// Returns what the bytes of a pixel mean.
    #[must_use]
    pub const fn format(&self) -> PixelFormat {
        self.header.format
    }

    /// Returns the pixels from the top row on, without space between the rows.
    #[must_use]
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// Hands over the pixels without a copy.
    #[must_use]
    pub fn into_pixels(self) -> Vec<u8> {
        self.pixels
    }
}

impl fmt::Debug for Picture {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Picture")
            .field("number", &self.header.number)
            .field("size", &self.header.size)
            .field("input", &self.header.input)
            .finish_non_exhaustive()
    }
}

/// Reads every picture that comes and keeps the newest, until the connection ends. `arrived`
/// hears of each one.
pub(crate) fn receive(
    mut from: impl Read,
    newest: &Queue<Picture>,
    arrived: impl Fn(&Picture),
) -> ReadError {
    // The memory of a picture that nobody took serves the next one.
    let mut spare = Vec::new();
    loop {
        match receive_one(&mut from, std::mem::take(&mut spare)) {
            Ok(picture) => {
                arrived(&picture);
                if let Some(old) = newest.put_newest(picture) {
                    spare = old.pixels;
                }
            }
            Err(error) => return error,
        }
    }
}

fn receive_one(from: &mut impl Read, mut pixels: Vec<u8>) -> Result<Picture, ReadError> {
    let mut header = [0; HEADER];
    from.read_exact(&mut header)?;
    let header = Header::read(&header)?;
    let bytes = header.bytes();
    if pixels.capacity() < bytes {
        // The system gives such memory full of zeros, and only when it is written to.
        pixels = vec![0; bytes];
    } else {
        pixels.resize(bytes, 0);
    }
    from.read_exact(&mut pixels)?;
    Ok(Picture { header, pixels })
}
