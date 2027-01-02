// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Draws the real windows of the app into pictures, without a screen, to hold them beside
//! the design. It works on macOS and Linux. GPUI makes no pictures this way on Windows.
//!
//! ```sh
//! cargo run -p wrensmith --example pictures -- <folder>
//! cargo run -p wrensmith --release --example pictures -- --speed
//! ```
//!
//! The second one times the frames of the main window and makes no pictures. With `view` behind it,
//! it times the 3D view on its whole way through the engine and the app. With `projects`
//! behind the folder, only the screens around opening a project are drawn, with `library` only those about the library
//! of a game, with `settings` only
//! the editor settings, with `contrast` the app with what the system asks for, with `updates` only those about a new
//! version, with `inspector` only that panel, with `tips` only its tips, with `background` only the list of work in the background, with `project-menu` only the menu of projects, with `scenes` only those with the 3D view, and
//! with `add` only the window for adding, with `work` only those of adding and saving, with `tree` those of the tree, with `unsaved` the question before something closes,
//! with `files` those about making and renaming scenes, with `gone` those of a file that went, with
//! `folders` those of a folder that went or was replaced and with
//! `circle` those of scenes inside each other, with `cameras` those of the cameras of a scene, with `assets` those of the files of the game, and
//! with `in-sight` the plus of the tree, the tip with the keys and the line for a camera without room.
//! These need the engine: `cargo build -p wrensmith_engine`.
//!
//! Only `disks` connects a test disk to this computer, on macOS, and nothing else draws those pictures.

mod add;
mod assets;
mod cameras;
mod compare;
mod contrast;
mod desk;
mod editor_settings;
mod folders;
mod frame;
mod gallery;
mod in_sight;
mod inspector;
mod messages;
mod pace;
mod projects;
#[path = "../../../wrensmith_engine/tests/it/project.rs"]
#[expect(
    dead_code,
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "the tests of the engine own it, and the pictures need a part"
)]
mod sample;
mod scenes;
#[expect(dead_code, reason = "the tests also ask what the app wanted")]
mod stand_in;
mod updates;
mod work;

use std::cell::RefCell;
use std::error::Error;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::WindowExt;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    AnyWindowHandle, AppContext, Entity, HeadlessAppContext, Pixels, Size, WindowOptions, platform,
    px, size,
};
use wrensmith::theme::{Brightness, Contrast, InterfaceSize, Look, set_look};
use wrensmith::{About, MainWindow};

use gallery::Gallery;

/// How often the windows get the chance to open the next one.
const STEPS: u32 = 10;

/// Every theme at the normal size, and the smallest and the largest size.
const LOOKS: [(Brightness, Contrast, u16, &str); 7] = [
    (Brightness::Light, Contrast::Normal, 100, "light"),
    (Brightness::Dark, Contrast::Normal, 100, "dark"),
    (Brightness::Light, Contrast::Strong, 100, "light-strong"),
    (Brightness::Dark, Contrast::Strong, 100, "dark-strong"),
    (Brightness::Dark, Contrast::Normal, 75, "dark-75"),
    (Brightness::Light, Contrast::Normal, 200, "light-200"),
    (Brightness::Dark, Contrast::Normal, 200, "dark-200"),
];

#[expect(clippy::disallowed_methods, reason = "the sizes of windows are pixels")]
fn main() -> Result<(), Box<dyn Error>> {
    // The app starts other programs through itself, and here this program is the app.
    if wrensmith_process::guard::stand_when_asked(std::env::args_os()) {
        return Ok(());
    }
    let wanted = std::env::args().nth(1).ok_or("say in which folder")?;
    if wanted == "--speed" {
        if std::env::args().any(|word| word == "view") {
            return pace::measure();
        }
        if std::env::args().any(|word| word == "work") {
            return work::measure();
        }
        return frame::measure();
    }
    let folder = PathBuf::from(wanted);
    std::fs::create_dir_all(&folder)?;
    let one = std::env::args().nth(2);
    if let Some(drawn) = one.and_then(|name| draw_only(&name, &folder)) {
        return drawn;
    }
    let text = platform::current_platform(true).text_system();
    let mut cx = HeadlessAppContext::with_platform(
        text,
        Arc::new(wrensmith::Icons),
        platform::current_headless_renderer,
    );
    cx.update(wrensmith::start);
    // A picture shows the end of a movement.
    cx.update(|cx| cx.set_reduce_motion(true));

    cx.update(|cx| MainWindow::open(cx).detach());
    let main = newest(&mut cx, 1)?;
    cx.update(|cx| cx.dispatch_action(&About));
    let about = newest(&mut cx, 2)?;
    let about = open_large_about(&mut cx, about, &folder)?;
    let (page, gallery) = open_gallery(&mut cx)?;

    let windows = [
        (main, "main", size(px(800.), px(500.))),
        (about, "about", size(px(360.), px(320.))),
        (page, "gallery", size(px(800.), px(500.))),
    ];
    for (window, name, smallest) in windows {
        for (brightness, contrast, percent, look) in LOOKS {
            // The person changed the size before, and the look has to survive that.
            for percent in [110, percent, percent] {
                let look = Look {
                    brightness,
                    contrast,
                    size: InterfaceSize::new(percent),
                };
                cx.update(|cx| set_look(look, cx));
            }
            // With large text its button is outside the picture.
            cx.update(|cx| {
                gallery.update(cx, |page, cx| {
                    page.popover = percent == 100;
                    cx.notify();
                });
            });
            picture(&mut cx, window, &folder.join(format!("{name}-{look}.png")))?;
        }
        // The last look has the largest text.
        resize(&mut cx, window, smallest)?;
        let file = format!("{name}-smallest-200.png");
        picture(&mut cx, window, &folder.join(file))?;
    }

    cx.update(|cx| {
        set_look(
            Look {
                brightness: Brightness::Dark,
                ..Look::default()
            },
            cx,
        );
    });
    resize(&mut cx, page, size(px(1000.), px(600.)))?;
    cx.update_window(page, |_, window, cx| gallery::notify(window, cx))?;
    picture(&mut cx, page, &folder.join("gallery-message.png"))?;
    cx.update_window(page, |_, window, cx| {
        window.clear_notifications(cx);
        gallery::ask(window, cx);
    })?;
    picture(&mut cx, page, &folder.join("gallery-dialog.png"))?;
    frame::draw_all(&folder)?;
    messages::draw_all(&folder)?;
    editor_settings::draw_all(&folder)?;
    updates::draw_all(&folder)?;
    work::draw_all(&folder)?;
    projects::draw_all(&folder)
}

/// Draws the pictures with this name, or nothing when there are none.
fn draw_only(name: &str, folder: &Path) -> Option<Result<(), Box<dyn Error>>> {
    Some(match name {
        "bottom" => frame::bottom(folder).and_then(|()| assets::bottom(folder)),
        "projects" => projects::draw_all(folder),
        "library" => projects::library(folder),
        "project-menu" => projects::menu(folder),
        "places" => scenes::places(folder),
        "scenes" => scenes::draw_all(folder),
        "work" => scenes::work(folder),
        "unsaved" => scenes::unsaved(folder),
        "gone" => scenes::gone(folder),
        "folders" => folders::folders(folder),
        "files" => scenes::files(folder),
        "circle" => scenes::circle(folder),
        "compare" => compare::compare(folder),
        #[cfg(target_os = "macos")]
        "disks" => folders::disks(folder),
        "coming" => scenes::coming(folder),
        "tree" => scenes::tree(folder),
        "add" => add::draw_all(folder),
        "cameras" => cameras::draw_all(folder),
        "in-sight" => in_sight::draw_all(folder),
        "add-component" => inspector::add_component(folder),
        "sky" => inspector::sky(folder),
        "tips" => inspector::tips(folder),
        "shades" => inspector::shades(folder),
        "inspector" => inspector::draw_all(folder),
        "settings" => editor_settings::draw_all(folder),
        "assets" => assets::draw_all(folder),
        "contrast" => contrast::draw_all(folder),
        "updates" => updates::draw_all(folder),
        "background" => work::draw_all(folder),
        _ => return None,
    })
}

/// Draws About at the size with which it opens for a person with the largest text, and returns a
/// new one of the normal size.
fn open_large_about(
    cx: &mut HeadlessAppContext,
    mut about: AnyWindowHandle,
    folder: &Path,
) -> Result<AnyWindowHandle, Box<dyn Error>> {
    for (brightness, percent, name) in [
        (Brightness::Light, 200, Some("about-opens-light-200.png")),
        (Brightness::Dark, 200, Some("about-opens-dark-200.png")),
        (Brightness::Dark, 100, None),
    ] {
        cx.update_window(about, |_, window, _| window.remove_window())?;
        let look = Look {
            brightness,
            size: InterfaceSize::new(percent),
            ..Look::default()
        };
        cx.update(|cx| {
            set_look(look, cx);
            cx.dispatch_action(&About);
        });
        about = newest(cx, 2)?;
        if let Some(name) = name {
            picture(cx, about, &folder.join(name))?;
            cx.update_window(about, |_, window, cx| window.click("copy", cx))?;
            picture(cx, about, &folder.join(format!("copied-{name}")))?;
        }
    }
    Ok(about)
}

#[expect(clippy::disallowed_methods, reason = "the sizes of windows are pixels")]
fn open_gallery(
    cx: &mut HeadlessAppContext,
) -> Result<(AnyWindowHandle, Entity<Gallery>), Box<dyn Error>> {
    let gallery = Rc::new(RefCell::new(None));
    let made = Rc::clone(&gallery);
    cx.update(|cx| {
        let opening = gpui_kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            let page = cx.new(|cx| Gallery::new(window, cx));
            *made.borrow_mut() = Some(page.clone());
            page
        });
        opening.detach();
    });
    let page = newest(cx, 3)?;
    resize(cx, page, size(px(1690.), px(1950.)))?;
    let gallery = gallery.take().ok_or("the page did not open")?;
    Ok((page, gallery))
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
    cx.update_window(window, |_, window, cx| {
        window.resize(to);
        // Without a screen, nothing tells the window about its new size.
        window.bounds_changed(cx);
    })?;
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
