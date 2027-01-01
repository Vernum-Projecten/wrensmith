// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A window opens where it was.

#![expect(
    clippy::disallowed_methods,
    reason = "windows have their size in pixels"
)]

use std::fs;
use std::path::Path;

use gpui_kit::{
    AnyWindowHandle, AppContext, Context, Decorations, Entity, IntoElement, Pixels, Render, Size,
    TestAppContext, Tiling, Window, WindowBounds, WindowOptions, div, point, px, size,
};
use wrensmith_project::window_place::{
    Rect, WindowFile, WindowMode, WindowOwner, WindowPlace, WindowPlaces,
};

use super::remembered::QUIET;
use super::{Before, Remembered, Which, connect, grew, restore, screens};
use crate::menus::SYSTEM;
use crate::process::tests::{folders, start_app};
use crate::theme::{InterfaceSize, Look, set_look, title_bar_height};
use crate::window::single::{Single, needs};
use crate::window::{largest_frame, make_room, smallest};
use crate::{About, CloseWindow, EditorSettings, MainWindow};

fn saved(around: &Path) -> WindowPlaces {
    WindowFile::new(&folders(around)).read().unwrap()
}

fn rect(x: f32, y: f32, width: f32, height: f32) -> Rect {
    Rect::new(x, y, width, height).unwrap()
}

/// Saves a place on the screen that the tests have, or on one that is gone.
fn save(around: &Path, which: &Which, bounds: Rect, mode: WindowMode, cx: &mut TestAppContext) {
    let screen = cx.update(|cx| screens::all(cx).remove(0));
    let place = WindowPlace {
        bounds,
        mode,
        screen_id: screen.id,
        screen_bounds: screen.bounds,
    };
    let file = WindowFile::new(&folders(around));
    file.save(which.owner(), &place).unwrap();
}

fn bounds(window: AnyWindowHandle, cx: &mut TestAppContext) -> gpui_kit::Bounds<gpui_kit::Pixels> {
    cx.update_window(window, |_, window, _| window.bounds())
        .unwrap()
}

#[gpui_kit::test]
fn a_move_is_saved_when_the_window_stands_still(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start_app(around.path(), cx);
    let file = around.path().join("data/windows.toml");
    // Nobody moved anything yet, or the first place settled.
    cx.executor().advance_clock(QUIET * 2);
    cx.run_until_parked();
    let before = fs::read_to_string(&file).unwrap_or_default();
    for step in 0..50_u16 {
        let width = px(900. + f32::from(step));
        cx.simulate_window_resize(window, size(width, px(600.)));
        cx.executor().advance_clock(QUIET / 10);
        cx.run_until_parked();
        assert_eq!(fs::read_to_string(&file).unwrap_or_default(), before);
    }
    cx.executor().advance_clock(QUIET);
    cx.run_until_parked();
    let places = saved(around.path());
    let place = places.get(WindowOwner::App).unwrap();
    assert!((place.bounds.width() - 949.).abs() < 0.01, "{place:?}");
    assert_eq!(places.get(WindowOwner::About), None);
}

#[gpui_kit::test]
fn every_window_opens_where_it_was(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let main = rect(100., 120., 1000., 700.);
    let about = rect(300., 320., 560., 480.);
    save(around.path(), &Which::Main, main, WindowMode::Normal, cx);
    save(around.path(), &Which::About, about, WindowMode::Normal, cx);
    let settings = rect(200., 220., 800., 600.);
    let which = Which::Settings;
    save(around.path(), &which, settings, WindowMode::Normal, cx);
    let before = fs::read(around.path().join("data/windows.toml")).unwrap();
    let window = start_app(around.path(), cx);
    assert_eq!(bounds(window, cx), screens::bounds(&main));
    cx.update(|cx| cx.dispatch_action(&EditorSettings));
    cx.run_until_parked();
    assert_eq!(bounds(cx.windows()[1], cx), screens::bounds(&settings));
    cx.dispatch_action(cx.windows()[1], CloseWindow);
    cx.run_until_parked();
    cx.update(|cx| cx.dispatch_action(&About));
    cx.run_until_parked();
    let other = cx.windows().into_iter().find(|one| *one != window).unwrap();
    assert_eq!(bounds(other, cx), screens::bounds(&about));
    // Opening alone is no move.
    cx.executor().advance_clock(QUIET * 2);
    cx.run_until_parked();
    cx.quit();
    assert_eq!(
        fs::read(around.path().join("data/windows.toml")).unwrap(),
        before
    );
}

/// The shadow and the title bar took their room from About, so its last lines were out of sight.
#[gpui_kit::test]
fn a_new_window_has_room_beside_the_frame_that_we_draw(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start_app(around.path(), cx);
    let grows_by = |decorations, cx: &mut TestAppContext| {
        cx.simulate_window_decorations_change(window, decorations);
        let size = |cx: &mut TestAppContext| {
            let bounds = cx.update_window(window, |_, window, _| window.window_bounds());
            bounds.unwrap().get_bounds().size
        };
        cx.simulate_window_resize(window, gpui_kit::size(px(520.), px(395.)));
        let before = size(cx);
        cx.update_window(window, |_, window, cx| {
            // GPUI Kit does this by itself on Linux only.
            window.set_client_inset(px(20.));
            make_room(before, window, cx);
        })
        .unwrap();
        cx.run_until_parked();
        size(cx) - before
    };
    let bar = cx.update(|cx| title_bar_height(cx));
    let tiling = Tiling::default();
    assert_eq!(
        grows_by(Decorations::Client { tiling }, cx),
        size(px(40.), px(40.) + bar)
    );
    // The system chose the size of a window against an edge.
    let tiling = Tiling {
        left: true,
        ..Tiling::default()
    };
    let none = size(px(0.), px(0.));
    assert_eq!(grows_by(Decorations::Client { tiling }, cx), none);
    // The system draws the frame around the window.
    assert_eq!(grows_by(Decorations::Server, cx), size(px(0.), px(0.)));
}

/// Opens About, lets it grow by its frame, and says what is saved after `report` and after a person made it
/// larger.
fn saved_after_growing(
    report: impl FnOnce(AnyWindowHandle, Size<Pixels>, &mut TestAppContext),
    cx: &mut TestAppContext,
) -> [Option<WindowPlace>; 2] {
    let around = tempfile::tempdir().unwrap();
    let window = start_app(around.path(), cx);
    cx.update(|cx| cx.dispatch_action(&About));
    cx.run_until_parked();
    let about = cx.windows().into_iter().find(|one| *one != window).unwrap();
    let before = bounds(about, cx).size;
    let tiling = Tiling::default();
    cx.simulate_window_decorations_change(about, Decorations::Client { tiling });
    let grown = cx.update_window(about, |_, window, cx| {
        window.set_client_inset(px(20.));
        let size = make_room(before, window, cx).unwrap();
        grew(&Which::About, size, cx);
        size
    });
    let grown = grown.unwrap();
    assert!(grown.height > before.height);
    // A real system reports the new size, and the window of the test does not.
    report(about, grown, cx);
    let wait = |cx: &mut TestAppContext| {
        cx.run_until_parked();
        cx.executor().advance_clock(QUIET * 2);
        cx.run_until_parked();
        saved(around.path()).get(WindowOwner::About).cloned()
    };
    let first = wait(cx);
    cx.simulate_window_resize(about, size(px(700.), px(600.)));
    [first, wait(cx)]
}

/// Its pages scroll, so the frame on Linux takes its room from a size that a person chose.
#[gpui_kit::test]
fn settings_keeps_a_small_size_inside_our_frame(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let small = rect(200., 220., 700., 500.);
    save(
        around.path(),
        &Which::Settings,
        small,
        WindowMode::Normal,
        cx,
    );
    let window = start_app(around.path(), cx);
    cx.update(|cx| cx.dispatch_action(&EditorSettings));
    cx.run_until_parked();
    let settings = cx.windows().into_iter().find(|one| *one != window).unwrap();
    let tiling = Tiling::default();
    cx.simulate_window_decorations_change(settings, Decorations::Client { tiling });
    let grown = cx.update_window(settings, |_, window, cx| {
        window.set_client_inset(px(20.));
        let room = needs(Single::Settings, &WindowOptions::default());
        make_room(room, window, cx)
    });
    assert_eq!(grown.unwrap(), None);
    assert_eq!(bounds(settings, cx), screens::bounds(&small));
}

/// About opens as large as its text needs, until a person gives it another size.
#[gpui_kit::test]
fn a_size_that_the_app_chose_is_not_saved(cx: &mut TestAppContext) {
    let report = |about, size, cx: &mut TestAppContext| cx.simulate_window_resize(about, size);
    let [grown, by_hand] = saved_after_growing(report, cx);
    assert_eq!(grown, None);
    assert!(by_hand.is_some(), "a person made it larger");
}

#[gpui_kit::test]
fn a_window_that_the_system_moves_while_it_grows_is_not_saved(cx: &mut TestAppContext) {
    let report = |_, size: Size<Pixels>, cx: &mut TestAppContext| {
        cx.update(|cx| {
            let screen = screens::all(cx).remove(0);
            let open = cx.global::<super::Places>().open.clone();
            let about = open.last().unwrap().upgrade().unwrap();
            about.update(cx, |about, cx| {
                about.latest = Some(WindowPlace {
                    bounds: rect(10., 20., size.width.into(), size.height.into()),
                    mode: WindowMode::Normal,
                    screen_id: screen.id,
                    screen_bounds: screen.bounds,
                });
                about.save_now(cx);
            });
        });
    };
    let [grown, by_hand] = saved_after_growing(report, cx);
    assert_eq!(grown, None);
    assert!(by_hand.is_some(), "a person made it larger");
}

/// The last lines were out of sight when the text became larger after the window got its size.
#[gpui_kit::test]
fn about_opens_as_large_as_its_text_needs_now(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let corner = rect(1300., 600., 530., 440.);
    save(around.path(), &Which::About, corner, WindowMode::Normal, cx);
    let settings = rect(200., 220., 700., 500.);
    let which = Which::Settings;
    save(around.path(), &which, settings, WindowMode::Normal, cx);
    let window = start_app(around.path(), cx);
    let open = |action: &dyn gpui_kit::Action, percent, cx: &mut TestAppContext| {
        let size = InterfaceSize::new(percent);
        cx.update(|cx| {
            set_look(
                Look {
                    size,
                    ..Look::default()
                },
                cx,
            );
            cx.dispatch_action(action);
        });
        cx.run_until_parked();
        let other = cx.windows().into_iter().find(|one| *one != window);
        let other = other.unwrap();
        let place = bounds(other, cx);
        cx.dispatch_action(other, CloseWindow);
        cx.run_until_parked();
        place
    };
    assert_eq!(open(&About, 100, cx), screens::bounds(&corner));
    let large = open(&About, 200, cx);
    assert!(large.size.width >= px(1040.), "{large:?}");
    assert!(large.size.height >= px(790.), "{large:?}");
    let screen = cx.update(|cx| cx.primary_display().unwrap().visible_bounds());
    let frame = cx.update(|cx| largest_frame(SYSTEM, cx));
    // The frame that it can get on Linux has its room too.
    let end = large.bottom_right() + point(frame.width, frame.height);
    assert!(
        screen.contains(&large.origin) && end.x <= screen.right() && end.y <= screen.bottom(),
        "{large:?}"
    );
    // Its pages scroll, so this is the choice of the person.
    assert_eq!(open(&EditorSettings, 200, cx), screens::bounds(&settings));
}

#[gpui_kit::test]
fn the_last_move_is_saved_when_the_window_or_the_app_ends(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start_app(around.path(), cx);
    cx.update(|cx| cx.dispatch_action(&About));
    cx.run_until_parked();
    let about = cx.windows().into_iter().find(|one| *one != window).unwrap();
    cx.simulate_window_resize(about, size(px(555.), px(444.)));
    cx.dispatch_action(about, CloseWindow);
    cx.run_until_parked();
    let places = saved(around.path());
    let place = places.get(WindowOwner::About).unwrap();
    assert!((place.bounds.width() - 555.).abs() < 0.01, "{place:?}");
    // The same run opens it there again.
    cx.update(|cx| cx.dispatch_action(&About));
    cx.run_until_parked();
    let about = cx.windows().into_iter().find(|one| *one != window).unwrap();
    assert_eq!(bounds(about, cx).size, size(px(555.), px(444.)));

    cx.simulate_window_resize(window, size(px(1111.), px(777.)));
    cx.quit();
    let places = saved(around.path());
    let place = places.get(WindowOwner::App).unwrap();
    assert!((place.bounds.width() - 1111.).abs() < 0.01, "{place:?}");
}

#[gpui_kit::test]
fn a_full_screen_window_keeps_the_size_that_it_returns_to(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let normal = rect(100., 120., 1000., 700.);
    save(around.path(), &Which::Main, normal, WindowMode::Normal, cx);
    let window = start_app(around.path(), cx);
    cx.update_window(window, |_, window, _| window.toggle_fullscreen())
        .unwrap();
    cx.run_until_parked();
    // The system gives it the size of the screen.
    cx.simulate_window_resize(window, size(px(1920.), px(1080.)));
    cx.executor().advance_clock(QUIET * 2);
    cx.run_until_parked();
    let places = saved(around.path());
    let place = places.get(WindowOwner::App).unwrap();
    assert_eq!(place.mode, WindowMode::FullScreen);
    assert_eq!(place.bounds, normal);
    cx.quit();
    let mut next = cx.new_app();
    let window = start_app(around.path(), &mut next);
    let full = next.update_window(window, |_, window, _| window.is_fullscreen());
    assert!(full.unwrap());
}

/// The screens of the test have one size, so the files hold the others.
#[gpui_kit::test]
fn a_window_fits_on_the_screen_that_is_there(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let gone = |bounds, screen_bounds, mode| WindowPlace {
        bounds,
        mode,
        screen_id: "gone".to_owned(),
        screen_bounds,
    };
    let office = rect(1920., -200., 3840., 2160.);
    let file = WindowFile::new(&folders(around.path()));
    file.save(
        WindowOwner::App,
        &gone(
            rect(2500., 300., 3000., 1900.),
            office,
            WindowMode::Maximized,
        ),
    )
    .unwrap();
    // The same place on a screen with another scale, which so has another size.
    file.save(
        WindowOwner::About,
        &gone(rect(2300., 1300., 480., 440.), office, WindowMode::Normal),
    )
    .unwrap();
    cx.update(|cx| {
        crate::start(cx);
        super::connect(super::Before::read(&folders(around.path())), cx);
        let smallest = Some(size(px(800.), px(500.)));
        let options = || WindowOptions {
            window_min_size: smallest,
            ..WindowOptions::default()
        };
        let main = restore(&Which::Main, options(), cx);
        let Some(WindowBounds::Maximized(bounds)) = main.window_bounds else {
            panic!("{:?}", main.window_bounds);
        };
        assert_eq!(bounds.origin, point(px(0.), px(0.)));
        assert_eq!(bounds.size, size(px(1920.), px(1080.)));
        assert_eq!(main.display_id, cx.primary_display().map(|main| main.id()));
        let about = restore(&Which::About, options(), cx);
        let bounds = about.window_bounds.unwrap().get_bounds();
        assert!(bounds.right() <= px(1920.) && bounds.bottom() <= px(1080.));
        assert_eq!(
            bounds.size,
            size(px(800.), px(500.)),
            "never below the smallest"
        );
    });
}

/// The app raises a size that is too small, so it has to leave the smallest one as it is.
#[gpui_kit::test]
fn the_smallest_window_opens_again_with_the_same_size(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let wanted = MainWindow::smallest_size();
    let bounds_then = rect(200., 220., wanted.width.into(), wanted.height.into());
    save(
        around.path(),
        &Which::Main,
        bounds_then,
        WindowMode::Normal,
        cx,
    );
    let before = saved(around.path());
    let window = start_app(around.path(), cx);
    assert_eq!(bounds(window, cx).size, wanted);
    cx.simulate_window_resize(window, wanted);
    cx.executor().advance_clock(QUIET * 2);
    cx.run_until_parked();
    assert_eq!(saved(around.path()), before);
}

#[gpui_kit::test]
fn a_file_that_cannot_be_read_opens_the_window_in_the_middle(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    fs::create_dir_all(around.path().join("data")).unwrap();
    fs::write(around.path().join("data/windows.toml"), "[[window").unwrap();
    let window = start_app(around.path(), cx);
    assert_eq!(bounds(window, cx).size, size(px(1440.), px(900.)));
    assert_eq!(crate::messages::tests::open_topics(cx), []);
}

/// The screen of the office is gone at home, and is there again tomorrow.
#[gpui_kit::test]
fn a_place_on_a_screen_that_is_gone_stays_until_the_window_moves(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let place = WindowPlace {
        // Smaller than the window may be now, so it opens with another size.
        bounds: rect(2500., 300., 700., 400.),
        mode: WindowMode::Normal,
        screen_id: "gone".to_owned(),
        screen_bounds: rect(1920., -200., 3840., 2160.),
    };
    let file = WindowFile::new(&folders(around.path()));
    file.save(WindowOwner::App, &place).unwrap();
    let window = start_app(around.path(), cx);
    let size_now = bounds(window, cx).size;
    let [width, height] = [px(800.), px(500.)];
    assert_eq!(size_now, smallest(SYSTEM, size(width, height)));
    // Coming to the front reports the same place again.
    cx.simulate_window_resize(window, size_now);
    cx.executor().advance_clock(QUIET * 2);
    cx.run_until_parked();
    assert_eq!(saved(around.path()).get(WindowOwner::App), Some(&place));
    // A person moves it, and back again.
    for width in [900., 800.] {
        cx.simulate_window_resize(window, size(px(width), px(500.)));
        cx.executor().advance_clock(QUIET * 2);
        cx.run_until_parked();
        let places = saved(around.path());
        let saved = places.get(WindowOwner::App).unwrap();
        assert!((saved.bounds.width() - width).abs() < 0.01, "{saved:?}");
    }
}

/// A window that is followed like the main one.
struct Followed {
    _place: Option<Entity<Remembered>>,
}

impl Render for Followed {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// The real systems first make an ordinary window, and enlarge it a moment later.
#[gpui_kit::test]
fn a_window_that_was_enlarged_later_can_become_normal_again(cx: &mut TestAppContext) {
    // A person can leave full screen at once, or after the place was saved.
    for wait in [true, false] {
        let mut cx = cx.new_app();
        let cx = &mut cx;
        cx.executor().allow_parking();
        let around = tempfile::tempdir().unwrap();
        let normal = rect(100., 120., 1000., 700.);
        save(
            around.path(),
            &Which::Main,
            normal,
            WindowMode::FullScreen,
            cx,
        );
        let before = Before::read(&folders(around.path()));
        let normally = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(screens::bounds(&normal))),
            ..WindowOptions::default()
        };
        cx.update(|cx| {
            crate::start(cx);
            connect(before, cx);
            gpui_kit::open_window(normally, cx, |window, cx| {
                cx.new(|cx| Followed {
                    _place: Remembered::new(Which::Main, window, cx),
                })
            })
            .detach();
        });
        cx.run_until_parked();
        let window = cx.windows()[0];
        let mode = |around: &Path| saved(around).get(WindowOwner::App).unwrap().mode;
        for (expected, size) in [
            (WindowMode::FullScreen, size(px(1920.), px(1080.))),
            (WindowMode::Normal, size(px(1000.), px(700.))),
        ] {
            cx.update_window(window, |_, window, _| window.toggle_fullscreen())
                .unwrap();
            cx.simulate_window_resize(window, size);
            cx.run_until_parked();
            if wait || expected == WindowMode::Normal {
                cx.executor().advance_clock(QUIET * 2);
                cx.run_until_parked();
                assert_eq!(mode(around.path()), expected, "{wait}");
            }
        }
        cx.quit();
    }
}
