// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A small picture of a picture, which needs no graphics card.

use std::io::Cursor;

use bevy::asset::{Assets, UntypedHandle};
use bevy::ecs::world::World;
use bevy::image::Image;
use image::{DynamicImage, ImageFormat, RgbaImage};
use wrensmith_link::Trouble;
use wrensmith_link::message::ReasonCode;

/// Makes the picture smaller, as a PNG file. It keeps its form and its clear parts.
pub(super) fn picture(world: &World, file: &UntypedHandle, side: u32) -> Result<Vec<u8>, Trouble> {
    let pictures = world.resource::<Assets<Image>>();
    let picture = pictures.get(&file.clone().typed::<Image>());
    // Bevy keeps one that is packed for the graphics card as it is.
    let unpacked = picture.and_then(|picture| picture.clone().try_into_dynamic().ok());
    let unpacked = unpacked.ok_or_else(|| {
        Trouble::new(
            ReasonCode::FileOfUnknownKind,
            "Pictures that are packed for the graphics card have no small picture.",
        )
    })?;
    let small = if unpacked.width().max(unpacked.height()) > side {
        unpacked.thumbnail(side, side)
    } else {
        unpacked
    };
    png(&small.into_rgba8())
}

/// Writes a picture as a PNG file.
pub(super) fn png(picture: &RgbaImage) -> Result<Vec<u8>, Trouble> {
    let mut file = Cursor::new(Vec::new());
    let written = DynamicImage::from(picture.clone()).write_to(&mut file, ImageFormat::Png);
    written.map_err(|error| {
        let text = format!("The small picture cannot be written: {error}.");
        Trouble::new(ReasonCode::EngineBroke, text)
    })?;
    Ok(file.into_inner())
}
