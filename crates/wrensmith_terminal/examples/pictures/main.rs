// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Draws the terminal into pictures, without a screen, with a real program in it.
//!
//! ```sh
//! cargo run -p wrensmith_terminal --example pictures -- <folder>
//! ```
//!
//! It works on macOS and Linux. GPUI makes no pictures this way on Windows.

#[path = "../look/mod.rs"]
mod look;
mod scenes;

use std::error::Error;
use std::io::{self, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::assets::Assets;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, Entity, Focusable as _, HeadlessAppContext, Pixels, Size,
    WindowOptions, platform, size,
};
use wrensmith_process::{Environment, Folder, Program, Programs, Setup, Start, Word};
use wrensmith_terminal::{Run, State, TerminalPanel};

use look::Contrast;
use scenes::{SCENES, Scene, Tool};

/// The argument that makes this program the one in the terminal.
const SHOW: &str = "--show";

const LOOKS: [(bool, Contrast, u16, &str); 6] = [
    (false, Contrast::Normal, 100, "light"),
    (true, Contrast::Normal, 100, "dark"),
    (false, Contrast::Strong, 100, "light-strong"),
    (true, Contrast::Strong, 100, "dark-strong"),
    (true, Contrast::Normal, 75, "dark-75"),
    (true, Contrast::Normal, 200, "dark-200"),
];

fn main() -> Result<(), Box<dyn Error>> {
    if wrensmith_process::guard::stand_when_asked(std::env::args_os()) {
        return Ok(());
    }
    let mut arguments = std::env::args_os().skip(1);
    let wanted = arguments.next().ok_or("say in which folder")?;
    if wanted == SHOW {
        let file = arguments.next().ok_or("say which file")?;
        return Ok(show(Path::new(&file))?);
    }
    let folder = PathBuf::from(wanted);
    std::fs::create_dir_all(&folder)?;
    let own = tempfile::tempdir()?;
    let environment: Environment = std::env::vars_os().collect();
    let app = std::env::current_exe()?;
    let setup = Setup::new(environment, app.clone(), own.path().join("records"));
    let programs = Arc::new(Programs::open(setup)?);

    let text = platform::current_platform(true).text_system();
    let mut cx = HeadlessAppContext::with_platform(
        text,
        Arc::new(Assets),
        platform::current_headless_renderer,
    );
    cx.update(|cx| {
        gpui_kit::init(cx);
        wrensmith_terminal::init(cx);
        cx.set_reduce_motion(true);
        look::add_fonts(cx)
    })?;
    for scene in SCENES {
        let file = own.path().join(scene.name);
        std::fs::write(&file, scene.text)?;
        let start = if scene.program == Tool::IsMissing {
            Start::new(Program::named("some-tool"), Folder::elsewhere(own.path())?)
        } else {
            let start = Start::new(
                Program::of_the_system(&app)?,
                Folder::elsewhere(own.path())?,
            )
            .argument(Word::fixed(SHOW))
            .argument(Word::path(&file)?);
            if scene.program == Tool::Ends {
                start.set("ENDS", Word::fixed("3"))
            } else {
                start
            }
        };
        draw(&scene, start, &programs, &folder, &mut cx)?;
    }
    programs.end_all(Duration::ZERO)?;
    Ok(())
}

/// Is the program in the terminal: it writes a file and waits.
fn show(file: &Path) -> io::Result<()> {
    let mut out = io::stdout().lock();
    out.write_all(&std::fs::read(file)?)?;
    out.flush()?;
    if std::env::var_os("ENDS").is_some() {
        return Err(io::Error::other("the build failed"));
    }
    io::stdin().read_exact(&mut [0; 1])
}

/// Opens a window for a scene and draws it in every look.
fn draw(
    scene: &Scene,
    start: Start,
    programs: &Arc<Programs>,
    folder: &Path,
    cx: &mut HeadlessAppContext,
) -> Result<(), Box<dyn Error>> {
    let run = Run::new(Arc::clone(programs), "Terminal", move || start.clone());
    let made = std::rc::Rc::new(std::cell::RefCell::new(None));
    let panel = std::rc::Rc::clone(&made);
    cx.update(|cx| {
        look::show(true, Contrast::Normal, 100, cx);
        gpui_kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            let view = cx.new(|cx| TerminalPanel::new(run, window, cx));
            window.focus(&view.focus_handle(cx), cx);
            window.activate_window();
            *panel.borrow_mut() = Some(view.clone());
            view
        })
        .detach();
    });
    cx.run_until_parked();
    let window = *cx.update(|cx| cx.windows()).last().ok_or("no window")?;
    let panel = made.take().ok_or("no panel")?;
    let normal = size(Pixels::from(760.), Pixels::from(420.));
    resize(cx, window, normal)?;
    until_ready(cx, window, &panel)?;
    if let Some(act) = scene.act {
        cx.update_window(window, |_, window, cx| act(window, cx))?;
        settle(cx, window)?;
    }
    for (is_dark, contrast, percent, look) in LOOKS {
        if scene.only_dark && look != "dark" && look != "light" {
            continue;
        }
        cx.update(|cx| look::show(is_dark, contrast, percent, cx));
        settle(cx, window)?;
        let file = folder.join(format!("{}-{look}.png", scene.name));
        cx.capture_screenshot(window)?.save(file)?;
    }
    cx.update(|cx| look::show(true, Contrast::Normal, 200, cx));
    // A question needs the smallest window of the app, and the rest only a small panel.
    let smallest = if scene.asks {
        size(Pixels::from(800.), Pixels::from(500.))
    } else {
        size(Pixels::from(260.), Pixels::from(220.))
    };
    resize(cx, window, smallest)?;
    settle(cx, window)?;
    let file = folder.join(format!("{}-smallest-200.png", scene.name));
    cx.capture_screenshot(window)?.save(file)?;
    cx.update_window(window, |_, window, _| window.remove_window())?;
    cx.run_until_parked();
    Ok(())
}

/// Waits for the program, which runs beside this one.
fn until_ready(
    cx: &mut HeadlessAppContext,
    window: AnyWindowHandle,
    panel: &Entity<TerminalPanel>,
) -> Result<(), Box<dyn Error>> {
    let begun = Instant::now();
    loop {
        settle(cx, window)?;
        let state = cx.update(|cx| panel.read(cx).state().clone());
        if !matches!(state, State::Starting) {
            break;
        }
        if begun.elapsed() > Duration::from_secs(30) {
            return Err("the program did not start".into());
        }
    }
    settle(cx, window)?;
    settle(cx, window)
}

/// Lets the threads of the terminal answer, and draws what they say.
fn settle(cx: &mut HeadlessAppContext, window: AnyWindowHandle) -> Result<(), Box<dyn Error>> {
    for _ in 0..12 {
        std::thread::sleep(Duration::from_millis(15));
        cx.run_until_parked();
        cx.update_window(window, |_, window, cx| window.draw(cx).clear(cx))?;
    }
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
    settle(cx, window)
}
