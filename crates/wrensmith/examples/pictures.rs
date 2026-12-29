// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Draws the real windows of the app into pictures, without a screen, to hold them beside
//! the design. It works on macOS and Linux. GPUI makes no pictures this way on Windows.
//!
//! ```sh
//! cargo run -p wrensmith --example pictures -- <folder>
//! ```

use std::error::Error;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::{
    AnyWindowHandle, HeadlessAppContext, Pixels, Size, assets::Assets, platform, px, size,
};
use wrensmith::{About, MainWindow};

/// How often the windows get the chance to open the next one.
const STEPS: u32 = 10;

/// A light or dark window at a text size. The last one uses twice the normal size.
const LOOKS: [(ThemeMode, f32, &str); 3] = [
    (ThemeMode::Light, 16., "light"),
    (ThemeMode::Dark, 16., "dark"),
    (ThemeMode::Dark, 32., "dark-200"),
];

#[expect(
    clippy::disallowed_methods,
    reason = "the sizes of windows and of the text itself are pixels"
)]
fn main() -> Result<(), Box<dyn Error>> {
    let folder = PathBuf::from(std::env::args().nth(1).ok_or("say in which folder")?);
    std::fs::create_dir_all(&folder)?;
    let text = platform::current_platform(true).text_system();
    let mut cx = HeadlessAppContext::with_platform(
        text,
        Arc::new(Assets),
        platform::current_headless_renderer,
    );
    cx.update(wrensmith::start);

    cx.update(|cx| MainWindow::open(cx).detach());
    let main = newest(&mut cx, 1)?;
    cx.update(|cx| cx.dispatch_action(&About));
    let about = newest(&mut cx, 2)?;

    let smallest = size(px(800.), px(500.));
    for (window, name, small) in [(main, "main", Some(smallest)), (about, "about", None)] {
        for (mode, text_size, look) in LOOKS {
            cx.update(|cx| {
                Theme::change(mode, None, cx);
                Theme::update(cx, |theme| theme.font_size = px(text_size));
            });
            picture(&mut cx, window, &folder.join(format!("{name}-{look}.png")))?;
        }
        if let Some(small) = small {
            resize(&mut cx, window, small)?;
            picture(
                &mut cx,
                window,
                &folder.join(format!("{name}-smallest.png")),
            )?;
        }
    }
    Ok(())
}

/// Waits until there are so many windows, and returns the last one.
fn newest(cx: &mut HeadlessAppContext, count: usize) -> Result<AnyWindowHandle, Box<dyn Error>> {
    // A menu command reaches a window only after that window has drawn.
    for _ in 0..STEPS {
        cx.run_until_parked();
        let windows = cx.update(|cx| cx.windows());
        if let Some(last) = windows.last().filter(|_| windows.len() == count) {
            return Ok(*last);
        }
        for window in windows {
            draw(cx, window)?;
        }
    }
    Err(format!("there are no {count} windows after {STEPS} steps").into())
}

fn draw(cx: &mut HeadlessAppContext, window: AnyWindowHandle) -> Result<(), Box<dyn Error>> {
    cx.update_window(window, |_, window, cx| window.draw(cx).clear(cx))?;
    Ok(())
}

fn resize(
    cx: &mut HeadlessAppContext,
    window: AnyWindowHandle,
    to: Size<Pixels>,
) -> Result<(), Box<dyn Error>> {
    cx.update_window(window, |_, window, _| window.resize(to))?;
    cx.run_until_parked();
    Ok(())
}

fn picture(
    cx: &mut HeadlessAppContext,
    window: AnyWindowHandle,
    to: &Path,
) -> Result<(), Box<dyn Error>> {
    // The first frame asks for pictures and icons, and the second one has them.
    for _ in 0..2 {
        cx.run_until_parked();
        draw(cx, window)?;
    }
    cx.capture_screenshot(window)?.save(to)?;
    Ok(())
}
