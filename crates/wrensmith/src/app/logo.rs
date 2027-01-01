// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The logo, for inside the windows and for the window list of X11.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::{App, DevicePixels, Img, Rems, RenderImage, Styled, SvgSize, Window, img, px, size};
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
            let side = device_pixels(side, window);
            this.at(side, window, cx).map(Ok)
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

/// Returns the pixels that the layout of GPUI gives to a side: the nearest number, and half goes down.
#[expect(
    clippy::disallowed_methods,
    reason = "half a pixel of the screen, which no text size changes"
)]
fn device_pixels(side: Rems, window: &Window) -> DevicePixels {
    let side = side.to_pixels(window.rem_size()) * window.scale_factor();
    // NOTE: `round_half_toward_zero` in `util.rs` of gpui 0.3.0 is private, and `DevicePixels::from` rounds up.
    (side - px(0.5)).scale(1.).into()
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

    use gpui_kit::base::TestSupportExt;
    use gpui_kit::test::TestWindowExt;
    use gpui_kit::{
        AppContext, Context, DevicePixels, Empty, InteractiveElement, IntoElement, ParentElement,
        Rems, Render, Styled, TestAppContext, Window, div, px, rems,
    };

    use super::{Logo, draw};

    struct Shows(Logo, Rems);

    impl Render for Shows {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let Self(logo, side) = self;
            let place = div().id("place").test_support().absolute();
            div().size_full().child(place.child(logo.show(*side)))
        }
    }

    /// Any other number would leave pixels out, or make some up.
    #[gpui_kit::test]
    #[expect(clippy::disallowed_methods, reason = "the text size is in pixels")]
    fn the_logo_has_the_pixels_of_its_place(cx: &mut TestAppContext) {
        for side in [rems(1.25), rems(5.306), rems(4.)] {
            let logo = Logo::large();
            let window = cx.add_window(|_, _| Shows(logo.clone(), side));
            for scale in [1., 1.25, 1.5, 2.] {
                cx.simulate_window_scale_factor_change(window.into(), scale);
                for rem in 12..=32_u8 {
                    let place = cx.update_window(window.into(), |_, window, cx| {
                        window.set_rem_size(px(f32::from(rem)));
                        window.render_frame(cx);
                        window.find("place").bounds().size.width * scale
                    });
                    let drawn = logo.drawn.borrow().as_ref().unwrap().1.size(0).width;
                    let drawn = f32::from(i16::try_from(i32::from(drawn)).unwrap());
                    let place = f32::from(place.unwrap());
                    assert!(
                        (place - drawn).abs() < 0.01,
                        "{side:?} of {rem} at {scale}: {drawn} for {place}"
                    );
                }
            }
        }
    }

    #[gpui_kit::test]
    fn the_logo_is_drawn_once(cx: &mut TestAppContext) {
        let window = cx.add_window(|_, _| Empty);
        let logo = Logo::large();
        let same = window.update(cx, |_, window, cx| {
            let mut at = || logo.at(DevicePixels(74), window, cx).unwrap();
            Arc::ptr_eq(&at(), &at())
        });
        assert!(same.unwrap());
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
