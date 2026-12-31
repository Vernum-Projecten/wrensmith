// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The logo, for inside the windows and for the window list of X11.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::{App, DevicePixels, Img, Rems, RenderImage, Styled, SvgSize, Window, img, size};
use image::RgbaImage;

const LARGE: &[u8] = include_bytes!("../../../../docs/design/brand/icon.svg");
/// The drawing without the anvil, for below 48 pixels.
const SMALL: &[u8] = include_bytes!("../../../../docs/design/brand/icon-small.svg");

/// A quarter of the 512 pixels of the drawing.
const WINDOW_ICON_SCALE: f32 = 0.25;

/// Is the logo in a window.
///
/// GPUI draws an SVG once at twice its own size, and then leaves out most of those pixels in a small place. That
/// makes jagged lines on a screen without a high resolution. This draws it with the pixels that it gets.
#[derive(Clone)]
pub(crate) struct Logo {
    drawing: &'static [u8],
    /// The last one, which stays until the text size or the screen changes.
    drawn: Rc<RefCell<Option<Drawn>>>,
}

/// A logo and the side that it was drawn for.
type Drawn = (DevicePixels, Arc<RenderImage>);

impl Logo {
    pub(crate) fn large() -> Self {
        Self::of(LARGE)
    }

    pub(crate) fn small() -> Self {
        Self::of(SMALL)
    }

    fn of(drawing: &'static [u8]) -> Self {
        Self {
            drawing,
            drawn: Rc::default(),
        }
    }

    /// Returns a square element that shows it.
    pub(crate) fn show(&self, side: Rems) -> Img {
        let this = self.clone();
        img(move |window: &mut Window, cx: &mut App| {
            let pixels = side
                .to_pixels(window.rem_size())
                .scale(window.scale_factor());
            this.at(pixels.into(), window, cx).map(Ok)
        })
        .size(side)
    }

    /// Returns nothing when it cannot be drawn. The window still works without it.
    fn at(
        &self,
        side: DevicePixels,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Arc<RenderImage>> {
        let mut drawn = self.drawn.borrow_mut();
        if let Some((_, image)) = drawn.as_ref().filter(|(drawn, _)| *drawn == side) {
            return Some(Arc::clone(image));
        }
        let renderer = cx.svg_renderer();
        let drawing = renderer.parse_svg(self.drawing).ok()?;
        let image = renderer
            .render_parsed(&drawing, SvgSize::Size(size(side, side)))
            .ok()?;
        if let Some((_, old)) = drawn.replace((side, Arc::clone(&image))) {
            cx.drop_image(old, Some(window));
        }
        Some(image)
    }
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
    use std::sync::Arc;

    use gpui_kit::{DevicePixels, Empty, TestAppContext, size};

    use super::{Logo, draw};

    /// Any other number would leave pixels out, or make some up.
    #[gpui_kit::test]
    fn the_logo_has_the_pixels_of_its_place(cx: &mut TestAppContext) {
        let window = cx.add_window(|_, _| Empty);
        let logo = Logo::large();
        window
            .update(cx, |_, window, cx| {
                let mut at = |side| logo.at(DevicePixels(side), window, cx).unwrap();
                let first = at(74);
                assert_eq!(first.size(0), size(DevicePixels(74), DevicePixels(74)));
                assert!(Arc::ptr_eq(&first, &at(74)), "it is drawn once");
                assert_eq!(at(148).size(0), size(DevicePixels(148), DevicePixels(148)));
            })
            .unwrap();
    }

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
