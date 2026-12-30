// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The frame of the main window with panels that only the pictures have.
//!
//! The panels have the names and places of the designs, so the pictures can be held beside
//! them. Their content is only there to give each panel something to show.

use std::error::Error;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use gpui_kit::component::{ActiveTheme, IconName, v_flex};
use gpui_kit::{
    AnyWindowHandle, App, Context, FocusHandle, Focusable, HeadlessAppContext, InteractiveElement,
    IntoElement, ParentElement, Render, StatefulInteractiveElement, Styled, Window, assets::Assets,
    div, platform, px, size,
};
use serde_json::{Value, json};
use wrensmith::bars::{self, Spot, StatusWords};
use wrensmith::panels::{self, PanelKind, Side};
use wrensmith::theme::{Brightness, Contrast, InterfaceSize, Look, TextSizes, set_look};
use wrensmith::{MainWindow, Text};

use super::{LOOKS, newest, picture, resize};

type Made = Result<(), Box<dyn Error>>;

struct Lines {
    lines: &'static [&'static str],
    focus: FocusHandle,
}

impl Focusable for Lines {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Lines {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lines = self.lines.iter().map(|line| {
            div()
                .px_2()
                .py_1()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(*line)
        });
        v_flex()
            .id("lines")
            .size_full()
            .overflow_y_scroll()
            .track_focus(&self.focus)
            .text_normal()
            .children(lines)
    }
}

/// How often the bar at the bottom was drawn, which is once in every frame.
static DRAWN: AtomicUsize = AtomicUsize::new(0);

fn drawn() -> usize {
    DRAWN.load(Ordering::Relaxed)
}

struct Words {
    icon: Option<IconName>,
    words: &'static str,
}

impl Render for Words {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        if self.words == "main" {
            DRAWN.fetch_add(1, Ordering::Relaxed);
        }
        let text = StatusWords::new(self.words, self.words);
        match self.icon.clone() {
            Some(icon) => text.icon(icon),
            None => text,
        }
    }
}

fn kind(
    name: &'static str,
    title: Text,
    side: Side,
    order: u16,
    lines: &'static [&'static str],
) -> PanelKind {
    PanelKind::new(name, title, side, order, move |_, cx| Lines {
        lines,
        focus: cx.focus_handle(),
    })
}

/// Fills the frame as the later features will.
fn fill(cx: &mut App) {
    let scene = &[
        "Island",
        "Sun",
        "Game camera",
        "Terrain",
        "Ocean",
        "Kestrel 41",
    ];
    let assets = &["creatures", "materials", "plants", "scenes"];
    let inspector = &["Transform", "Mesh and material", "Creature", "Genes"];
    for kind in [
        kind("scene", Text::new("Scene"), Side::Left, 10, scene),
        kind(
            "view",
            Text::new("island.bsn"),
            Side::Middle,
            10,
            &["The 3D view"],
        ),
        kind("assets", Text::new("Assets"), Side::Bottom, 10, assets),
        kind(
            "console",
            Text::new("Console"),
            Side::Bottom,
            20,
            &["No lines"],
        ),
        kind(
            "problems",
            Text::new("Problems"),
            Side::Bottom,
            30,
            &["None"],
        ),
        kind(
            "inspector",
            Text::new("Inspector"),
            Side::Right,
            10,
            inspector,
        ),
        kind(
            "agent",
            Text::new("Agent"),
            Side::Right,
            20,
            &["A terminal"],
        ),
    ] {
        panels::add(kind, cx);
    }
    let words = |spot, icon: Option<IconName>, words, cx: &mut App| {
        bars::add(
            spot,
            move |_, _| Words {
                icon: icon.clone(),
                words,
            },
            cx,
        );
    };
    words(Spot::Saving, None, "Saved 2 min ago", cx);
    words(Spot::Errors, Some(IconName::CircleX), "0 errors", cx);
    words(
        Spot::Warnings,
        Some(IconName::TriangleAlert),
        "1 warning",
        cx,
    );
    words(Spot::Branch, None, "main", cx);
    words(Spot::Connections, Some(IconName::Network), "1", cx);
}

fn open(prepare: fn(&mut App)) -> Result<(HeadlessAppContext, AnyWindowHandle), Box<dyn Error>> {
    let text = platform::current_platform(true).text_system();
    let mut cx = HeadlessAppContext::with_platform(
        text,
        Arc::new(Assets),
        platform::current_headless_renderer,
    );
    cx.update(wrensmith::start);
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        prepare(cx);
        MainWindow::open(cx).detach();
    });
    let window = newest(&mut cx, 1)?;
    Ok((cx, window))
}

/// Runs a command by its permanent name, as a file with shortcuts would.
fn run(
    cx: &mut HeadlessAppContext,
    window: AnyWindowHandle,
    name: &str,
    data: Option<Value>,
) -> Made {
    cx.update_window(window, |_, window, cx| {
        window.draw(cx).clear(cx);
        let action = cx.build_action(name, data)?;
        window.dispatch_action(action, cx);
        Ok::<_, Box<dyn Error>>(())
    })??;
    cx.run_until_parked();
    cx.advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    Ok(())
}

fn show(brightness: Brightness, percent: u16, cx: &mut HeadlessAppContext) {
    let look = Look {
        brightness,
        contrast: Contrast::Normal,
        size: InterfaceSize::new(percent),
    };
    cx.update(|cx| set_look(look, cx));
    cx.run_until_parked();
}

#[expect(clippy::disallowed_methods, reason = "the sizes of windows are pixels")]
pub(crate) fn draw_all(to: &Path) -> Made {
    let large = size(px(1440.), px(900.));
    let small = size(px(800.), px(500.));
    let panel = |name: &str| Some(json!({ "panel": name }));

    let (mut cx, window) = open(fill)?;
    resize(&mut cx, window, large)?;
    for (brightness, contrast, percent, look) in LOOKS {
        let size = InterfaceSize::new(percent);
        let looks = Look {
            brightness,
            contrast,
            size,
        };
        cx.update(|cx| set_look(looks, cx));
        cx.run_until_parked();
        picture(&mut cx, window, &to.join(format!("frame-{look}.png")))?;
        run(&mut cx, window, "palette::OpenPalette", None)?;
        picture(&mut cx, window, &to.join(format!("palette-{look}.png")))?;
        type_keys(&mut cx, window, "escape");
    }
    for (percent, name) in [(100, "smallest"), (200, "smallest-200")] {
        show(Brightness::Dark, percent, &mut cx);
        resize(&mut cx, window, small)?;
        picture(&mut cx, window, &to.join(format!("frame-{name}.png")))?;
        run(&mut cx, window, "palette::OpenPalette", None)?;
        picture(&mut cx, window, &to.join(format!("palette-{name}.png")))?;
        type_keys(&mut cx, window, "escape");
        run(&mut cx, window, "layout::Save", None)?;
        picture(&mut cx, window, &to.join(format!("save-layout-{name}.png")))?;
        type_keys(&mut cx, window, "escape");
    }
    show(Brightness::Dark, 100, &mut cx);
    resize(&mut cx, window, large)?;

    run(&mut cx, window, "palette::OpenPalette", None)?;
    type_keys(&mut cx, window, "p a n e l");
    picture(&mut cx, window, &to.join("palette-typed.png"))?;
    type_keys(&mut cx, window, "escape");
    type_keys(&mut cx, window, "x x x");
    picture(&mut cx, window, &to.join("palette-nothing.png"))?;
    type_keys(&mut cx, window, "escape");
    type_keys(&mut cx, window, "s t r o n g enter");
    run(&mut cx, window, "palette::OpenPalette", None)?;
    type_keys(&mut cx, window, "t r");
    picture(&mut cx, window, &to.join("palette-on.png"))?;
    type_keys(&mut cx, window, "escape");
    type_keys(&mut cx, window, "s t r o n g enter");

    run(&mut cx, window, "panel::Toggle", panel("agent"))?;
    type_keys(&mut cx, window, "shift-f6");
    picture(&mut cx, window, &to.join("frame-focus.png"))?;
    run(&mut cx, window, "layout::Save", None)?;
    type_keys(&mut cx, window, "M i n e");
    picture(&mut cx, window, &to.join("save-layout.png"))?;
    type_keys(&mut cx, window, "enter");
    cx.update_window(window, |_, window, cx| {
        use gpui_kit::test::TestWindowExt;
        window.render_frame(cx);
        window.click("layout", cx);
    })?;
    picture(&mut cx, window, &to.join("layout-menu.png"))?;
    type_keys(&mut cx, window, "escape");
    run(&mut cx, window, "layout::Delete", None)?;
    picture(&mut cx, window, &to.join("delete-layout.png"))?;
    type_keys(&mut cx, window, "escape");
    run(&mut cx, window, "panel::Toggle", panel("view"))?;
    picture(&mut cx, window, &to.join("frame-no-middle.png"))?;
    run(&mut cx, window, "layout::Reset", None)?;
    run(&mut cx, window, "panel::Toggle", panel("agent"))?;
    run(&mut cx, window, "panel::FillWindow", None)?;
    picture(&mut cx, window, &to.join("frame-filled.png"))?;
    run(&mut cx, window, "panel::FillWindow", None)?;
    run(&mut cx, window, "panel::Toggle", panel("scene"))?;
    cx.update_window(window, |_, window, cx| {
        use gpui_kit::test::{TestEventExt, TestQueryExt, TestWindowExt};
        use gpui_kit::{MouseButton, point};
        window.render_frame(cx);
        let tab = window.find_by_label("Console").bounds().center();
        window.pointer_down(tab, MouseButton::Left, cx);
        for at in [
            tab + point(px(9.), px(-9.)),
            point(px(300.), px(400.)),
            point(px(20.), px(400.)),
        ] {
            window.pointer_move(at, Some(MouseButton::Left), cx);
        }
    })?;
    picture(&mut cx, window, &to.join("frame-carry.png"))?;
    Ok(())
}

fn type_keys(cx: &mut HeadlessAppContext, window: AnyWindowHandle, keys: &str) {
    use gpui_kit::test::TestWindowExt;
    for key in keys.split(' ') {
        // Fails when the window is gone, and then the next picture says so.
        drop(cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.press(key, cx);
        }));
        cx.run_until_parked();
    }
    cx.advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
}

/// Times the work of the app for one frame, without the graphics card.
///
/// Run it with `--release`, because nobody uses a debug build.
#[expect(clippy::disallowed_methods, reason = "the sizes of windows are pixels")]
#[expect(clippy::print_stdout, reason = "the numbers are the result")]
pub(crate) fn measure() -> Made {
    use gpui_kit::test::{TestEventExt, TestWindowExt};
    use gpui_kit::{MouseButton, point};
    let (mut cx, window) = open(fill)?;
    resize(&mut cx, window, size(px(1440.), px(900.)))?;
    let report = |name: &str, mut times: Vec<Duration>| {
        times.sort_unstable();
        let at = |part: usize| times.iter().rev().nth(times.len().div_ceil(part)).copied();
        let (half, most, last) = (at(2), at(100), times.last());
        println!(
            "{name}: half {half:?}, 99% {most:?}, slowest {last:?}, {} frames",
            times.len()
        );
    };

    let frames = drawn();
    let mut times = Vec::new();
    run(&mut cx, window, "palette::OpenPalette", None)?;
    for _ in 0..40 {
        for key in [
            "p",
            "a",
            "n",
            "e",
            "l",
            "backspace",
            "backspace",
            "backspace",
            "backspace",
        ] {
            let started = Instant::now();
            cx.update_window(window, |_, window, cx| {
                window.press(key, cx);
            })?;
            // It draws the window when something in it changed.
            cx.run_until_parked();
            times.push(started.elapsed());
        }
        type_keys(&mut cx, window, "backspace");
    }
    report("a key in the palette", times);
    println!("{} frames were drawn", drawn() - frames);
    type_keys(&mut cx, window, "escape");
    type_keys(&mut cx, window, "escape");

    let mut times = Vec::new();
    let at = |step: u16| point(px(259.5 + f32::from(step % 120)), px(300.));
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.pointer_down(at(0), MouseButton::Left, cx);
    })?;
    for step in 1..360 {
        let started = Instant::now();
        cx.update_window(window, |_, window, cx| {
            window.pointer_move(at(step), Some(MouseButton::Left), cx);
        })?;
        cx.run_until_parked();
        times.push(started.elapsed());
    }
    cx.update_window(window, |_, window, cx| {
        window.pointer_up(at(119), MouseButton::Left, cx);
    })?;
    cx.run_until_parked();
    report("a step of an edge", times);
    Ok(())
}
