// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The logo, for inside the windows and for the window list of X11.

use std::sync::Arc;

use gpui_kit::{App, Image, ImageFormat};
use image::RgbaImage;

const LARGE: &[u8] = include_bytes!("../../../../docs/design/brand/icon.svg");
/// The drawing without the anvil, for below 48 pixels.
const SMALL: &[u8] = include_bytes!("../../../../docs/design/brand/icon-small.svg");

/// A quarter of the 512 pixels of the drawing.
const WINDOW_ICON_SCALE: f32 = 0.25;

pub(crate) fn large() -> Arc<Image> {
    Arc::new(Image::from_bytes(ImageFormat::Svg, LARGE.to_vec()))
}

pub(crate) fn small() -> Arc<Image> {
    Arc::new(Image::from_bytes(ImageFormat::Svg, SMALL.to_vec()))
}

/// Returns the icon of a window where the window itself carries it, which is X11.
pub(crate) fn window_icon(cx: &App) -> Option<Arc<RgbaImage>> {
    if cfg!(target_os = "linux") {
        draw(cx).map(Arc::new)
    } else {
        None
    }
}

// NOTE: no specification governs this: our own design. A window without its icon still
// works, so a failure leaves the icon out.
fn draw(cx: &App) -> Option<RgbaImage> {
    let drawn = cx
        .svg_renderer()
        .render_single_frame(LARGE, WINDOW_ICON_SCALE)
        .ok()?;
    let size = drawn.size(0);
    let mut pixels = drawn.as_bytes(0)?.to_vec();
    // GPUI keeps blue first, and the icon has red first.
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let width = u32::try_from(i32::from(size.width)).ok()?;
    let height = u32::try_from(i32::from(size.height)).ok()?;
    RgbaImage::from_raw(width, height, pixels)
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;

    use super::draw;

    #[gpui_kit::test]
    fn the_window_icon_has_the_colours_of_the_logo(cx: &mut TestAppContext) {
        let icon = cx.update(|cx| draw(cx)).expect("the logo can be drawn");
        assert_eq!(icon.width(), icon.height());
        assert!(icon.width() >= 128);
        let [red, _, blue, alpha] = icon.get_pixel(64, 4).0;
        assert_eq!(alpha, 255);
        assert!(blue > red, "the background is blue: {red} {blue}");
        assert_eq!(icon.get_pixel(0, 0).0[3], 0, "the corners are round");
    }
}
