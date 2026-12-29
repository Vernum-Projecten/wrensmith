// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use proptest::prelude::{ProptestConfig, Strategy, prop, prop_assert, prop_assert_eq, proptest};

use super::{Rect, Screen, WindowLimits, WindowMode, WindowPlace};

const LIMITS: WindowLimits = WindowLimits {
    title_bar_height: 34.0,
    smallest_width: 480.0,
    smallest_height: 320.0,
};

fn rect(x: f32, y: f32, width: f32, height: f32) -> Rect {
    Rect::new(x, y, width, height).expect("usable numbers")
}

fn screen(id: &str, x: f32, y: f32, width: f32, height: f32) -> Screen {
    Screen {
        id: id.to_owned(),
        bounds: rect(x, y, width, height),
        usable: rect(x, y + 25.0, width, height - 100.0),
    }
}

fn place(bounds: Rect, screen: &Screen) -> WindowPlace {
    WindowPlace {
        bounds,
        mode: WindowMode::Normal,
        screen_id: screen.id.clone(),
        screen_bounds: screen.bounds,
    }
}

/// Whether a person can take hold of the title bar with the mouse. Written apart from the code.
fn can_be_dragged(window: &Rect, screens: &[Screen]) -> bool {
    screens.iter().any(|Screen { usable, .. }| {
        let left = window.x().max(usable.x());
        let right = (window.x() + window.width()).min(usable.x() + usable.width());
        let wide_enough = right - left > 100.0;
        let top = window.y() > usable.y() - 1.0;
        let bottom = window.y() + LIMITS.title_bar_height < usable.y() + usable.height() + 1.0;
        wide_enough && top && bottom
    })
}

#[test]
fn a_window_stays_where_it_was() {
    let screens = [
        screen("left", 0.0, 0.0, 1440.0, 900.0),
        screen("right", 1440.0, -200.0, 2560.0, 1440.0),
    ];
    for bounds in [
        rect(100.0, 100.0, 800.0, 600.0),
        // Over both screens, and partly below the first.
        rect(1000.0, 500.0, 1200.0, 900.0),
        // Partly to the left of everything.
        rect(-600.0, 40.0, 800.0, 600.0),
    ] {
        let place = place(bounds, &screens[0]);
        assert_eq!(place.fit(&screens, LIMITS), Some(place));
    }
}

#[test]
fn a_window_of_a_screen_that_is_gone_moves_and_shrinks() {
    let laptop = screen("laptop", 0.0, 0.0, 1440.0, 900.0);
    let gone = screen("office", 1440.0, 0.0, 3840.0, 2160.0);
    let mut old = place(rect(2000.0, 300.0, 2500.0, 1500.0), &gone);
    old.mode = WindowMode::Maximized;
    let new = old.fit(std::slice::from_ref(&laptop), LIMITS).unwrap();
    assert_eq!(new.bounds, laptop.usable);
    assert_eq!(new.mode, WindowMode::Maximized);
    assert_eq!(new.screen_id, "laptop");
    assert_eq!(new.screen_bounds, laptop.bounds);
}

#[test]
fn a_window_moves_along_with_its_screen() {
    let before = screen("office", 1440.0, 0.0, 1920.0, 1080.0);
    let after = [
        screen("laptop", 0.0, 0.0, 1440.0, 900.0),
        screen("office", -1920.0, 0.0, 1920.0, 1080.0),
    ];
    let old = place(rect(1540.0, 200.0, 800.0, 600.0), &before);
    let new = old.fit(&after, LIMITS).unwrap();
    assert_eq!(new.bounds, rect(-1820.0, 200.0, 800.0, 600.0));
    assert_eq!(new.screen_id, "office");
}

#[test]
fn a_screen_with_a_new_id_is_known_by_its_place() {
    let before = screen("3", 0.0, 0.0, 1440.0, 900.0);
    let after = screen("7", 0.0, 0.0, 1440.0, 900.0);
    let old = place(rect(100.0, 100.0, 800.0, 600.0), &before);
    assert_eq!(old.fit(&[after], LIMITS), Some(old));
}

#[test]
fn a_window_with_its_title_bar_above_the_screen_comes_down() {
    let only = screen("only", 0.0, 0.0, 1440.0, 900.0);
    let old = place(rect(100.0, -300.0, 800.0, 700.0), &only);
    let new = old.fit(&[only], LIMITS).unwrap();
    assert_eq!(new.bounds, rect(100.0, 25.0, 800.0, 700.0));
}

#[test]
fn without_a_screen_there_is_no_place() {
    let gone = screen("gone", 0.0, 0.0, 1440.0, 900.0);
    let old = place(rect(0.0, 0.0, 800.0, 600.0), &gone);
    assert_eq!(old.fit(&[], LIMITS), None);
}

#[test]
fn a_window_of_no_size_grows() {
    let only = screen("only", 0.0, 0.0, 1440.0, 900.0);
    let old = place(rect(1400.0, 100.0, 0.0, 0.0), &only);
    let new = old.fit(&[only], LIMITS).unwrap();
    assert_eq!(new.bounds, rect(960.0, 100.0, 480.0, 320.0));
}

#[test]
fn numbers_that_make_no_sense_are_no_rectangle() {
    for (x, width) in [
        (f32::NAN, 1.0),
        (f32::INFINITY, 1.0),
        (0.0, -1.0),
        (0.0, f32::NAN),
        (1e30, 1.0),
    ] {
        assert_eq!(Rect::new(x, 0.0, width, 1.0), None);
        assert_eq!(Rect::new(0.0, x, 1.0, width), None);
    }
}

fn any_window() -> impl Strategy<Value = Rect> {
    let far = -1_000_000.0..1_000_000.0_f32;
    let near = -5000.0..5000.0_f32;
    let position = prop::strategy::Union::new([far.boxed(), near.boxed()]);
    let size =
        prop::strategy::Union::new([(0.0..1_000_000.0_f32).boxed(), (0.0..4000.0_f32).boxed()]);
    (position.clone(), position, size.clone(), size)
        .prop_map(|(x, y, width, height)| rect(x, y, width, height))
}

fn any_screen() -> impl Strategy<Value = Screen> {
    (
        "[a-c]",
        -4000.0..4000.0_f32,
        -4000.0..4000.0_f32,
        640.0..8000.0_f32,
        480.0..5000.0_f32,
    )
        .prop_map(|(id, x, y, width, height)| screen(&id, x, y, width, height))
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, cases: 2000, ..ProptestConfig::default() })]

    /// Whatever the file says and whichever screens are there, the window can be moved.
    #[test]
    fn the_title_bar_can_always_be_reached(
        window in any_window(),
        old in any_screen(),
        screens in prop::collection::vec(any_screen(), 1..4),
        keep in prop::bool::ANY,
    ) {
        let mut screens = screens;
        if keep {
            screens.push(old.clone());
        }
        let new = place(window, &old).fit(&screens, LIMITS).expect("there is a screen");
        prop_assert!(can_be_dragged(&new.bounds, &screens), "{:?}", new.bounds);
        prop_assert!(screens.iter().any(|screen| screen.bounds == new.screen_bounds && screen.id == new.screen_id)
            || new.screen_bounds == old.bounds);
        prop_assert!(new.bounds.width() >= LIMITS.smallest_width && new.bounds.height() >= LIMITS.smallest_height);
    }

    /// Fitting a second time changes nothing, so a window does not wander.
    #[test]
    fn a_place_that_fits_stays(
        window in any_window(),
        old in any_screen(),
        only in any_screen(),
    ) {
        let screens = [only];
        let once = place(window, &old).fit(&screens, LIMITS).expect("there is a screen");
        let twice = once.fit(&screens, LIMITS).expect("there is a screen");
        prop_assert_eq!(once, twice);
    }
}
