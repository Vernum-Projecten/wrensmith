// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use bevy::asset::RenderAssetUsages;
use bevy::image::Image;
use bevy::render::render_resource::{
    Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension,
    WgpuFeatures, WgpuLimits,
};

use super::{Shape, can_draw};

fn picture(
    [width, height, depth_or_array_layers]: [u32; 3],
    dimension: TextureDimension,
    format: TextureFormat,
) -> Image {
    let size = Extent3d {
        width,
        height,
        depth_or_array_layers,
    };
    Image::new_fill(size, dimension, &[0; 16], format, RenderAssetUsages::all())
}

fn flat(width: u32, height: u32) -> Image {
    let format = TextureFormat::Rgba8UnormSrgb;
    picture([width, height, 1], TextureDimension::D2, format)
}

fn seen_as(mut picture: Image, dimension: TextureViewDimension) -> Image {
    picture.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(dimension),
        ..TextureViewDescriptor::default()
    });
    picture
}

#[test]
fn a_place_takes_only_its_shape() {
    let format = TextureFormat::Rgba8UnormSrgb;
    let volume = picture([4, 4, 4], TextureDimension::D3, format);
    let layers = |side| picture([side, side, 6], TextureDimension::D2, format);
    let cube = |side| seen_as(layers(side), TextureViewDimension::Cube);
    let shapes = |picture: &Image| {
        [Shape::Flat, Shape::Cube, Shape::EvenCube, Shape::Volume].map(|shape| shape.fits(picture))
    };
    assert_eq!(shapes(&flat(4, 4)), [true, false, false, false]);
    assert_eq!(shapes(&cube(4)), [false, true, true, false]);
    assert_eq!(shapes(&cube(5)), [false, true, false, false]);
    assert_eq!(shapes(&volume), [false, false, false, true]);
    assert_eq!(
        shapes(&layers(4)),
        [false; 4],
        "nobody says that it is a cube"
    );
}

#[test]
fn the_graphics_card_gets_only_what_it_can_draw() {
    let limits = WgpuLimits::default();
    let can = |picture: &Image| can_draw(picture, &limits, WgpuFeatures::empty());
    assert!(can(&flat(4, 4)));
    let mut short = flat(4, 4);
    short.data = Some(vec![0; 63]);
    assert!(!can(&short), "it holds less than it says");
    let mut copies = flat(4, 4);
    copies.texture_descriptor.mip_level_count = 3;
    copies.data = Some(vec![0; 64 + 16 + 4]);
    assert!(can(&copies));
    copies.texture_descriptor.mip_level_count = 4;
    assert!(!can(&copies), "a side of 4 has two halves");
    let long = limits.max_texture_dimension_2d + 1;
    assert!(!can(&flat(long, 1)));
    let depth = limits.max_texture_dimension_3d + 1;
    let deep = picture(
        [1, 1, depth],
        TextureDimension::D3,
        TextureFormat::Rgba8Unorm,
    );
    assert!(!can(&deep));
    let numbers = picture([4, 4, 1], TextureDimension::D2, TextureFormat::R32Uint);
    assert!(!can(&numbers), "these are no colours");
    let packed = picture([4, 4, 1], TextureDimension::D2, TextureFormat::Bc7RgbaUnorm);
    assert!(!can(&packed), "this card has no part for it");
}
