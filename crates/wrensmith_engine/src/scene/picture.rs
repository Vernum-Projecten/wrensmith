// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a picture unpacks to, from its first bytes. Bevy reads pictures without any limit.

use std::io::Cursor;

use image::{ImageFormat, ImageReader};
use ktx2::SupercompressionScheme;

use super::limits::{Beyond, LARGEST_FILE};

/// Refuses a picture that would take too much memory, or that the graphics card cannot take.
/// Returns how many bytes it unpacks to.
///
/// Every file comes here. What is no picture, or a broken one, is for its reader to judge.
pub(super) fn check_picture(bytes: &[u8], longest: u32) -> Result<u64, Beyond> {
    let Some((sides, unpacked)) = measure(bytes) else {
        return Ok(0);
    };
    if sides.iter().any(|side| *side > longest) {
        return Err(Beyond::Side { longest });
    }
    if unpacked > LARGEST_FILE {
        return Err(Beyond::Picture { most: LARGEST_FILE });
    }
    Ok(unpacked)
}

fn measure(bytes: &[u8]) -> Option<([u32; 3], u64)> {
    if let Ok(picture) = ktx2::Reader::new(bytes) {
        return Some(measure_ktx2(&picture));
    }
    let reader = ImageReader::new(Cursor::new(bytes));
    let reader = reader.with_guessed_format().ok()?;
    let (width, height, pixel, beside) = match reader.format()? {
        ImageFormat::Png => {
            let (width, height, pixel) = measure_png(bytes)?;
            (width, height, pixel, packed_beside(bytes))
        }
        format => {
            let pixel = if format == ImageFormat::Hdr { 16 } else { 4 };
            let (width, height) = reader.into_dimensions().ok()?;
            (width, height, pixel, 0)
        }
    };
    let pixels = u64::from(width).saturating_mul(height.into());
    let unpacked = pixels.saturating_mul(pixel).saturating_add(beside);
    Some(([width, height, 1], unpacked))
}

/// Returns the sides of a PNG file and what Bevy makes of a pixel. The library for it would first
/// unpack the notes beside the picture. The sides always stand at the start.
fn measure_png(bytes: &[u8]) -> Option<(u32, u32, u64)> {
    const SIDES: usize = 16;
    let (width, rest) = bytes.get(SIDES..)?.split_first_chunk()?;
    let (height, rest) = rest.split_first_chunk()?;
    let pixel = if rest.first()? == &16 { 8 } else { 4 };
    let side = |bytes: &[u8; 4]| u32::from_be_bytes(*bytes);
    Some((side(width), side(height), pixel))
}

/// Returns the most that the packed notes in a PNG file unpack to, such as its colour profile.
fn packed_beside(bytes: &[u8]) -> u64 {
    /// The best that the packing of PNG can do.
    const BEST: u64 = 1032;
    const FIRST: usize = 8;
    let (mut most, mut rest) = (0_u64, bytes.get(FIRST..).unwrap_or_default());
    while let Some((length, after)) = rest.split_first_chunk::<4>()
        && let Some((name, after)) = after.split_first_chunk::<4>()
    {
        let length = u32::from_be_bytes(*length);
        if matches!(name, b"iCCP" | b"zTXt" | b"iTXt") {
            most = most.saturating_add(u64::from(length).saturating_mul(BEST));
        }
        // Four bytes with a sum follow.
        let next = usize::try_from(length)
            .ok()
            .and_then(|at| at.checked_add(4));
        rest = next.and_then(|next| after.get(next..)).unwrap_or_default();
    }
    most
}

fn measure_ktx2(picture: &ktx2::Reader<&[u8]>) -> ([u32; 3], u64) {
    let header = picture.header();
    let is_zstandard = header.supercompression_scheme == Some(SupercompressionScheme::Zstandard);
    let unpacked = picture.levels().map(|level| {
        let real = if is_zstandard {
            most_of_zstandard(level.data)
        } else {
            0
        };
        real.max(level.uncompressed_byte_length)
    });
    let sides = [header.pixel_width, header.pixel_height, header.pixel_depth];
    (sides, unpacked.fold(0, u64::saturating_add))
}

/// Returns the most that a frame of Zstandard unpacks to. The number beside it can lie, and the
/// reader of Bevy goes on until the end of the frame. The blocks say it without unpacking them
/// (RFC 8878, sections 3.1.1.1 and 3.1.1.2).
fn most_of_zstandard(frame: &[u8]) -> u64 {
    /// A packed block never holds more.
    const LARGEST_BLOCK: u64 = 128 * 1024;
    const MAGIC: usize = 4;
    let Some(about) = frame.get(MAGIC).copied() else {
        return 0;
    };
    let has_no_window = about & 0b10_0000 != 0;
    let dictionary = match about & 0b11 {
        3 => 4,
        size => usize::from(size),
    };
    let content = match (about >> 6_u32, has_no_window) {
        (0, false) => 0,
        (0, true) => 1,
        (1, _) => 2,
        (2, _) => 4,
        _ => 8,
    };
    let start = MAGIC + 1 + usize::from(!has_no_window) + dictionary + content;
    let (mut most, mut rest) = (0_u64, frame.get(start..).unwrap_or_default());
    while let Some((head, after)) = rest.split_first_chunk::<3>() {
        let head = u32::from_le_bytes([head[0], head[1], head[2], 0]);
        let size = head >> 3_u32;
        let (unpacked, stored) = match (head >> 1_u32) & 0b11 {
            0 => (u64::from(size), size),
            1 => (u64::from(size), 1),
            2 => (LARGEST_BLOCK, size),
            _ => return most,
        };
        most = most.saturating_add(unpacked);
        if head & 1 == 1 {
            return most;
        }
        let next = usize::try_from(stored).ok();
        rest = next.and_then(|next| after.get(next..)).unwrap_or_default();
    }
    most
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use image::ImageFormat;
    use ktx2::{Header, Index, LevelIndex, SupercompressionScheme};

    use super::{Beyond, LARGEST_FILE, check_picture, most_of_zstandard};
    use crate::scene::tests::png_header;

    const LONGEST: u32 = 16384;

    #[test]
    fn a_picture_may_be_large_but_not_without_end() {
        let check = |width, height, bits| check_picture(&png_header(width, height, bits), LONGEST);
        assert_eq!(check(8192, 8192, 8), Ok(256 * 1024 * 1024));
        assert_eq!(check(16384, 16384, 16), Ok(LARGEST_FILE));
        let side = Err(Beyond::Side { longest: LONGEST });
        assert_eq!(check(100_000, 100_000, 8), side);
        assert_eq!(check(1, 20_000, 8), side);
        assert_eq!(check_picture(b"text", LONGEST), Ok(0));
    }

    #[test]
    fn a_high_dynamic_picture_takes_more_for_each_pixel() {
        let hdr = |side| format!("#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y {side} +X {side}\n");
        let check = |side| check_picture(hdr(side).as_bytes(), LONGEST);
        assert_eq!(check(8192), Ok(1024 * 1024 * 1024));
        assert_eq!(check(16384), Err(Beyond::Picture { most: LARGEST_FILE }));
    }

    #[test]
    fn the_notes_in_a_picture_count_too() {
        let mut bytes = png_header(1, 1, 8);
        let length = 3 * 1024 * 1024_u32;
        bytes.extend(length.to_be_bytes());
        bytes.extend(b"iCCP");
        bytes.resize(bytes.len() + 3 * 1024 * 1024 + 4, 0);
        assert_eq!(
            check_picture(&bytes, LONGEST),
            Err(Beyond::Picture { most: LARGEST_FILE })
        );
    }

    #[test]
    fn a_jpeg_picture_says_its_sides_in_the_middle() -> image::ImageResult<()> {
        let mut bytes = Vec::new();
        let small = image::GrayImage::new(8, 8);
        small.write_to(&mut Cursor::new(&mut bytes), ImageFormat::Jpeg)?;
        assert_eq!(check_picture(&bytes, LONGEST), Ok(256));
        // The sides stand after the mark `ffc0`, two bytes of length and one for the depth.
        let mark = bytes.windows(2).position(|two| two == [0xff, 0xc0]);
        let sides = mark.expect("a mark") + 5;
        bytes[sides..sides + 4].fill(0xf0);
        let side = Err(Beyond::Side { longest: LONGEST });
        assert_eq!(check_picture(&bytes, LONGEST), side);
        Ok(())
    }

    /// A frame of Zstandard with four bytes for each two mebibytes.
    fn frame(blocks: u32) -> Vec<u8> {
        let mut frame = vec![0x28, 0xb5, 0x2f, 0xfd, 0, 0];
        for block in 1..=blocks {
            let head = (0x1f_ffff << 3_u32) | (1 << 1_u32) | u32::from(block == blocks);
            frame.extend(&head.to_le_bytes()[..3]);
            frame.push(7);
        }
        frame
    }

    #[test]
    fn a_packed_level_is_measured_without_unpacking_it() {
        assert_eq!(most_of_zstandard(&frame(10)), 10 * 0x1f_ffff);
        assert_eq!(most_of_zstandard(&frame(10)[..3]), 0);
        let ktx2 = |blocks, says: u64| {
            let level = frame(blocks);
            let start = Header::LENGTH + LevelIndex::LENGTH;
            let at = u32::try_from(start).expect("short");
            let header = Header {
                format: Some(ktx2::Format::R8G8B8A8_SRGB),
                type_size: 1,
                pixel_width: 4,
                pixel_height: 4,
                pixel_depth: 0,
                layer_count: 0,
                face_count: 1,
                level_count: 1,
                supercompression_scheme: Some(SupercompressionScheme::Zstandard),
                index: Index {
                    dfd_byte_offset: at,
                    dfd_byte_length: 4,
                    kvd_byte_offset: 0,
                    kvd_byte_length: 0,
                    sgd_byte_offset: 0,
                    sgd_byte_length: 0,
                },
            };
            let index = LevelIndex {
                byte_offset: u64::from(at) + 4,
                byte_length: level.len().try_into().expect("short"),
                uncompressed_byte_length: says,
            };
            let parts = [&header.as_bytes()[..], &index.as_bytes(), &[4, 0, 0, 0]];
            check_picture(&[&parts.concat()[..], &level].concat(), LONGEST)
        };
        assert_eq!(ktx2(1, 64), Ok(0x1f_ffff));
        let too_large = Err(Beyond::Picture { most: LARGEST_FILE });
        assert_eq!(ktx2(1100, 64), too_large, "it lies");
        assert_eq!(ktx2(1, LARGEST_FILE + 1), too_large);
    }
}
