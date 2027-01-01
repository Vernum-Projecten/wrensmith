// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

#![expect(
    clippy::disallowed_methods,
    reason = "windows have their size in pixels"
)]

use gpui_kit::component::label::Label;
use gpui_kit::test::{TestQueryExt, TestWindowExt};
use gpui_kit::{
    App, AppContext, Context, IntoElement, Pixels, Render, Role, TestAppContext, Window, px, size,
};

use super::{Spot, StatusWords, add, height};
use crate::language::Text;
use crate::layouts;
use crate::panels::tests::add_all;
use crate::process::tests::start_app_with;
use crate::theme::{
    InterfaceSize, Look, bottom_bar_height, set_look, title_bar_height, top_bar_height,
};

struct Words(&'static str);

impl Render for Words {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Label::new(self.0).id(self.0)
    }
}

const SPOTS: [(Spot, &str); 11] = [
    (Spot::Edit, "edit"),
    (Spot::Places, "places"),
    (Spot::Game, "game"),
    (Spot::Project, "project"),
    (Spot::Work, "work"),
    (Spot::State, "state"),
    (Spot::Saving, "saving"),
    (Spot::Errors, "errors"),
    (Spot::Warnings, "warnings"),
    (Spot::Branch, "branch"),
    (Spot::Connections, "connections"),
];

/// Later features fill the spots in any order, and each one has its own place.
#[gpui_kit::test]
fn every_spot_has_its_own_place(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let fill = |cx: &mut App| {
        add_all(cx);
        for (spot, words) in SPOTS.into_iter().rev() {
            add(spot, move |_, _| Words(words), cx);
        }
    };
    let window = start_app_with(around.path(), fill, cx);
    let places = cx
        .update_window(window, |_, window, cx| {
            window.render_frame(cx);
            SPOTS.map(|(_, words)| {
                let bounds = window.find(words).bounds();
                (
                    bounds.top() > window.viewport_size().height / 2.,
                    bounds.left(),
                )
            })
        })
        .unwrap();
    let is_below = places.map(|(is_below, _)| is_below);
    assert_eq!(is_below, [vec![false; 4], vec![true; 7]].concat()[..]);
    assert!(places[..4].is_sorted_by(|a, b| a.1 < b.1), "{places:?}");
    assert!(places[4..].is_sorted_by(|a, b| a.1 < b.1), "{places:?}");
}

#[gpui_kit::test]
fn the_bar_at_the_bottom_waits_until_it_has_something_to_say(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start_app_with(around.path(), add_all, cx);
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        let workspace = layouts::open_windows(cx).pop().unwrap();
        let end = workspace.read(cx).bounds(cx).bottom();
        assert_eq!(end, window.viewport_size().height);
    })
    .unwrap();
    let menus = |cx: &App| {
        if cfg!(target_os = "macos") {
            Pixels::ZERO
        } else {
            title_bar_height(cx)
        }
    };
    cx.update(|cx| {
        assert_eq!(height(cx), menus(cx) + top_bar_height(cx));
        add(Spot::Branch, |_, _| Words("branch"), cx);
        let bars = menus(cx) + top_bar_height(cx) + bottom_bar_height(cx);
        assert_eq!(height(cx), bars);
    });
}

#[gpui_kit::test]
fn the_buttons_say_their_names(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start_app_with(around.path(), add_all, cx);
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("find-command").label(), Some("Find a command"));
        let layout = Text::new("bar.layout").with(&[("name", "Default")]);
        assert_eq!(window.find("layout").label(), Some(layout.as_ref()));
        window.click("layout", cx);
        window.render_frame(cx);
        assert!(!window.find_all_by_role(Role::MenuItem).is_empty());
    })
    .unwrap();
}

/// Two hundred percent in the smallest window has no room for a sentence.
#[gpui_kit::test]
fn a_long_status_is_cut_and_keeps_its_name(cx: &mut TestAppContext) {
    const WORDS: &str = "Saved to a folder with a very long name on another disk";
    struct Long;
    impl Render for Long {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            StatusWords::new("long", WORDS)
        }
    }
    let around = tempfile::tempdir().unwrap();
    let fill = |cx: &mut App| {
        add(Spot::Saving, |_, _| Long, cx);
        add(Spot::Errors, |_, _| Words("errors"), cx);
    };
    let window = start_app_with(around.path(), fill, cx);
    let look = Look {
        size: InterfaceSize::new(200),
        ..Look::default()
    };
    cx.update(|cx| set_look(look, cx));
    cx.simulate_window_resize(window, size(px(400.), px(500.)));
    cx.run_until_parked();
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        let long = window.find("long");
        assert_eq!(long.label(), Some(WORDS));
        let errors = window.find("errors").bounds();
        assert!(long.bounds().right() <= errors.left());
        assert!(errors.right() <= window.viewport_size().width);
    })
    .unwrap();
}
