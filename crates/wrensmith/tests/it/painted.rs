// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The colours that a window asks for. It works without a graphics card, on every system.

use std::sync::{Arc, Mutex};

use gpui_kit::component::ActiveTheme;
use gpui_kit::component::label::Label;
use gpui_kit::test::{TestQueryExt, TestWindowExt};
use gpui_kit::{
    AnyWindowHandle, App, AppContext, Bounds, Context, DevicePixels, FocusHandle, Focusable,
    HeadlessAppContext, HeadlessAtlas, Hsla, InteractiveElement, IntoElement, Pixels,
    PlatformAtlas, PlatformHeadlessRenderer, Render, Result, Role, ScaledPixels, Scene, Size,
    Styled, Window, div, size,
};
use image::RgbaImage;
use wrensmith::bars::{self, Spot, StatusWords};
use wrensmith::panels::{self, PanelKind, Side};
use wrensmith::{MainWindow, Text};
use wrensmith_project::ProjectRoot;
use wrensmith_project::layout::LayoutOwner;

use crate::drawn::Drawn;

/// Each letter with its place and its colour.
type Letters = Arc<Mutex<Vec<(Bounds<ScaledPixels>, Hsla)>>>;

struct Painter {
    letters: Letters,
    atlas: Arc<HeadlessAtlas>,
}

impl PlatformHeadlessRenderer for Painter {
    fn render_scene_to_image(&mut self, scene: &Scene, _: Size<DevicePixels>) -> Result<RgbaImage> {
        let grey = scene.monochrome_sprites.iter();
        let grey = grey.map(|letter| (letter.bounds, letter.color));
        let sharp = scene.subpixel_sprites.iter();
        let sharp = sharp.map(|letter| (letter.bounds, letter.color));
        *self.letters.lock().unwrap() = grey.chain(sharp).collect();
        Ok(RgbaImage::new(1, 1))
    }

    fn render_scene(&mut self, _: &Scene, _: Size<DevicePixels>) -> Result<()> {
        Ok(())
    }

    fn sprite_atlas(&self) -> Arc<dyn PlatformAtlas> {
        self.atlas.clone()
    }
}

struct Lines(FocusHandle);

impl Focusable for Lines {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.0.clone()
    }
}

impl Render for Lines {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().track_focus(&self.0)
    }
}

const WORDS: &str = "Saved to a folder with a very long name on another disk";

struct Long;

impl Render for Long {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        StatusWords::new("long", WORDS)
    }
}

struct Errors;

impl Render for Errors {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Label::new("0 errors")
    }
}

/// Opens the main window with one panel and two parts in the bar at the bottom.
fn prepare(cx: &mut App) {
    wrensmith::start(cx);
    cx.set_reduce_motion(true);
    let build = |_: &mut Window, cx: &mut Context<Lines>| Lines(cx.focus_handle());
    let title = Text::new("Scene");
    panels::add(PanelKind::new("scene", title, Side::Left, 10, build), cx);
    bars::add(Spot::Saving, |_, _| Long, cx);
    bars::add(Spot::Errors, |_, _| Errors, cx);
    let folder = ProjectRoot::open(env!("CARGO_MANIFEST_DIR"));
    let owner = folder.map_or(LayoutOwner::App, LayoutOwner::Project);
    MainWindow::open_for(owner, cx).detach();
}

/// Opens it in an app that remembers the letters it paints.
fn open() -> (HeadlessAppContext, AnyWindowHandle, Letters) {
    let letters = Letters::default();
    let kept = letters.clone();
    let mut cx =
        HeadlessAppContext::with_platform(Arc::new(Drawn::new(true)), Arc::new(()), move || {
            Ok(Some(Box::new(Painter {
                letters: kept.clone(),
                atlas: Arc::new(HeadlessAtlas::default()),
            })))
        });
    cx.update(prepare);
    cx.run_until_parked();
    let window = cx.update(|cx| cx.windows().pop()).unwrap();
    (cx, window, letters)
}

#[test]
fn a_command_that_cannot_run_is_grey() {
    let (mut cx, window, letters) = open();
    let keys = if cfg!(target_os = "macos") {
        "cmd-shift-p"
    } else {
        "ctrl-shift-p"
    };
    for key in [keys, "p", "a", "n", "e", "l"] {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.press(key, cx);
        })
        .unwrap();
        cx.run_until_parked();
    }
    let (rows, scale, normal, grey) = cx
        .update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.render_to_image().unwrap();
            let rows = window.find_all_by_role(Role::ListBoxOption);
            let rows = rows.iter().map(|row| {
                let name = row.label().unwrap_or_default().to_owned();
                (name, row.bounds())
            });
            let theme = cx.theme();
            let colours = (theme.foreground, theme.muted_foreground);
            (
                rows.collect::<Vec<_>>(),
                window.scale_factor(),
                colours.0,
                colours.1,
            )
        })
        .unwrap();
    let letters = letters.lock().unwrap();
    let mut seen = [0, 0];
    for (name, row) in rows {
        let row: Bounds<ScaledPixels> = row.scale(scale);
        let inside = letters
            .iter()
            .filter(|(letter, _)| row.contains(&letter.origin));
        // The name comes first in the row, and the name of its menu after it is always grey.
        let first = inside.min_by(|one, other| {
            let (one, other) = (one.0.left(), other.0.left());
            one.partial_cmp(&other).unwrap()
        });
        let Some((_, colour)) = first else {
            continue;
        };
        let is_grey = name.ends_with("not possible now");
        assert_eq!(*colour, if is_grey { grey } else { normal }, "{name}");
        *seen.get_mut(usize::from(is_grey)).unwrap() += 1;
    }
    assert!(seen.iter().all(|count| *count > 0), "{seen:?}");
}

#[test]
fn a_status_without_room_ends_with_dots() {
    let (mut cx, drawn) = Drawn::context();
    cx.update(prepare);
    cx.run_until_parked();
    let window = cx.windows().pop().unwrap();
    let mut texts = |width: u32| {
        let size = size(Pixels::from(width), Pixels::from(500_u32));
        cx.simulate_window_resize(window, size);
        cx.run_until_parked();
        cx.update_window(window, |_, window, cx| window.render_frame(cx))
            .unwrap();
        let texts = drawn.take().into_iter();
        texts
            .filter(|text| text.starts_with("Saved"))
            .collect::<Vec<_>>()
    };
    assert_eq!(texts(1200), [WORDS]);
    let cut = texts(400);
    let is_cut = |text: &String| text.ends_with('…') && text.len() < WORDS.len();
    assert!(!cut.is_empty() && cut.iter().all(is_cut), "{cut:?}");
}
