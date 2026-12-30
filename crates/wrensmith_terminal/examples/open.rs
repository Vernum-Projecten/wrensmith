// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Opens a window with your own shell in a terminal, to try it by hand.
//!
//! ```sh
//! cargo run -p wrensmith_terminal --release --example open
//! ```
//!
//! `--light` and `--strong` choose another theme, and `--seconds 5` closes the window by itself.

mod look;

use std::error::Error;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::assets::Assets;
use gpui_kit::{AppContext as _, Focusable as _, WindowOptions};
use wrensmith_process::{Environment, Folder, Program, Programs, Setup, Start};
use wrensmith_terminal::{Run, TerminalPanel};

use look::Contrast;

fn main() -> Result<(), Box<dyn Error>> {
    if wrensmith_process::guard::stand_when_asked(std::env::args_os()) {
        return Ok(());
    }
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let has = |name: &str| arguments.iter().any(|argument| argument == name);
    let seconds = arguments
        .iter()
        .skip_while(|argument| *argument != "--seconds")
        .nth(1)
        .map(|seconds| seconds.parse().map(Duration::from_secs))
        .transpose()?;
    let contrast = if has("--strong") {
        Contrast::Strong
    } else {
        Contrast::Normal
    };
    let is_dark = !has("--light");

    let records = tempfile::tempdir()?;
    let environment: Environment = std::env::vars_os().collect();
    let setup = Setup::new(environment, std::env::current_exe()?, records.path().into());
    let programs = Arc::new(Programs::open(setup)?);
    let home = std::env::home_dir().unwrap_or_else(|| PathBuf::from("/"));
    let start = Start::new(Program::shell_of_the_user(), Folder::elsewhere(&home)?);
    let run = Run::new(Arc::clone(&programs), "Terminal", move || start.clone());

    let application = gpui_kit::application().with_assets(Assets);
    application.run(move |cx| {
        gpui_kit::init(cx);
        wrensmith_terminal::init(cx);
        // NOTE: a system that refuses the fonts draws every text in a font of its own.
        let _added = look::add_fonts(cx);
        look::show(is_dark, contrast, 100, cx);
        gpui_kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            let panel = cx.new(|cx| TerminalPanel::new(run, window, cx));
            window.focus(&panel.focus_handle(cx), cx);
            panel
        })
        .detach();
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        if let Some(seconds) = seconds {
            cx.spawn(async move |cx| {
                cx.background_executor().timer(seconds).await;
                cx.update(|cx| cx.quit());
            })
            .detach();
        }
        cx.activate(true);
    });
    programs.end_all(Duration::from_secs(2))?;
    Ok(())
}
