// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The messages of the app, each from the files that cause it, in a temporary folder.

use std::error::Error;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, SystemTime};

use gpui_kit::{AnyWindowHandle, HeadlessAppContext, platform, px, size};
use wrensmith::theme::{InterfaceSize, Look, set_look};
use wrensmith_desktop::run::{Run, RunId};
use wrensmith_desktop::start::{self, Request};
use wrensmith_project::{Build, Folders};

use super::{LOOKS, newest, picture, resize};

pub(crate) type Made = Result<(), Box<dyn Error>>;

/// What stands in the settings when a message needs it to be wrong.
const WRONG: &str = "[interface]\ntheme = \"blue\"\ncontrast = 1\ntext_size = 500\n\
                     language = \"xx\"\n[updates]\ncheck = 5\n";

/// Prepares the files that cause a message.
type Cause = fn(&Path) -> Made;

pub(crate) fn draw_all(to: &Path) -> Made {
    let causes: [(&str, Cause); 8] = [
        ("stopped", |around| crash(around, 1)),
        ("stopped-log", |around| {
            crash(around, 1)?;
            no_report(around)
        }),
        ("broken-file", |around| write(around, "[interface\n")),
        ("wrong-values", |around| {
            crash(around, 2)?;
            write(around, WRONG)
        }),
        ("newer-file", |around| write(around, "version = 99\n")),
        ("folder", |around| {
            Ok(fs::create_dir_all(around.join("settings/settings.toml"))?)
        }),
        ("part-stopped", |around| {
            let run = Run::begin(&folders(around), RunId::new(SystemTime::UNIX_EPOCH, 7))?;
            Ok(run.end_with_problem()?)
        }),
        ("start", |around| {
            fs::write(around.join("data"), "in the way")?;
            Ok(fs::write(around.join("logs"), "in the way")?)
        }),
    ];
    for (name, cause) in causes {
        let around = tempfile::tempdir()?;
        cause(around.path())?;
        let mut cx = open(around.path());
        let window = newest(&mut cx, 1)?;
        in_every_look(&mut cx, window, name, (800., 500.), to)?;
    }
    not_saved(to)?;
    already_open(to)
}

fn folders(around: &Path) -> Folders {
    Folders::inside(around, Build::Release)
}

pub(crate) fn open(around: &Path) -> HeadlessAppContext {
    let text = platform::current_platform(true).text_system();
    let mut cx = HeadlessAppContext::with_platform(
        text,
        Arc::new(wrensmith::Icons),
        platform::current_headless_renderer,
    );
    cx.update(wrensmith::start);
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        wrensmith::open_in(&folders(around), cx);
    });
    // The log tells from a thread of its own that it cannot be written.
    thread::sleep(Duration::from_millis(500));
    cx.run_until_parked();
    // The files are read once more a moment after the start.
    cx.advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    cx
}

#[expect(clippy::disallowed_methods, reason = "the sizes of windows are pixels")]
fn in_every_look(
    cx: &mut HeadlessAppContext,
    window: AnyWindowHandle,
    name: &str,
    (width, height): (f32, f32),
    to: &Path,
) -> Made {
    resize(cx, window, size(px(width), px(height)))?;
    for (brightness, contrast, percent, look) in LOOKS {
        let size = InterfaceSize::new(percent);
        cx.update(|cx| {
            set_look(
                Look {
                    brightness,
                    contrast,
                    size,
                },
                cx,
            );
        });
        // A message comes in with a movement.
        cx.advance_clock(Duration::from_secs(1));
        picture(cx, window, &to.join(format!("message-{name}-{look}.png")))?;
    }
    Ok(())
}

fn write(around: &Path, text: &str) -> Made {
    fs::create_dir_all(around.join("settings"))?;
    Ok(fs::write(around.join("settings/settings.toml"), text)?)
}

/// Leaves what runs leave that never came to their end.
fn crash(around: &Path, times: u64) -> Made {
    fs::create_dir_all(around.join("logs"))?;
    for minutes in 0..times {
        let id = RunId::new(SystemTime::UNIX_EPOCH + Duration::from_mins(minutes), 7);
        drop(Run::begin(&folders(around), id.clone())?);
        for file in ["0001.log", "crash-1.txt"] {
            fs::write(around.join(format!("logs/{id}.{file}")), "")?;
        }
    }
    Ok(())
}

fn no_report(around: &Path) -> Made {
    for file in fs::read_dir(around.join("logs"))? {
        let path = file?.path();
        if path.extension().is_some_and(|kind| kind == "txt") {
            fs::remove_file(path)?;
        }
    }
    Ok(())
}

fn not_saved(to: &Path) -> Made {
    let around = tempfile::tempdir()?;
    write(around.path(), "version = 1\n")?;
    let file = around.path().join("settings/settings.toml");
    let mut permissions = fs::metadata(&file)?.permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&file, permissions)?;
    let mut cx = open(around.path());
    let window = newest(&mut cx, 1)?;
    let dark = cx.update(|cx| cx.build_action("wrensmith::Dark", None))?;
    cx.update(|cx| cx.dispatch_action(dark.as_ref()));
    cx.run_until_parked();
    in_every_look(&mut cx, window, "not-saved", (800., 500.), to)
}

/// The window of a second start, while the first app hangs.
fn already_open(to: &Path) -> Made {
    let around = tempfile::tempdir()?;
    let hangs = |incoming| {
        thread::park();
        drop(incoming);
    };
    let limit = start::USUAL_LIMIT;
    let first = start::start(
        &folders(around.path()),
        &Request::default(),
        limit,
        |_| {},
        hangs,
    )?;
    let mut cx = open(around.path());
    let window = newest(&mut cx, 1)?;
    in_every_look(&mut cx, window, "already-open", (480., 240.), to)?;
    drop(first);
    Ok(())
}
