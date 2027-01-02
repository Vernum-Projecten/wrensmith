// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use gpui_kit::component::dock::{DockAreaState, PanelInfo, PanelState};
use gpui_kit::{Pixels, SharedString, Size};
use proptest::prelude::*;
use serde_json::json;

use super::fit::{Fitted, Room, Sides, Wanted, fit};
use super::shape::{self, complete, pixels, to_keep, usual_size};
use crate::panels::tests::kinds;
use crate::panels::{PanelKind, Side};

/// Returns the names of the panels in the order of the tree.
fn names(state: &PanelState) -> Vec<&str> {
    match state.info {
        PanelInfo::Panel(_) => vec![&state.panel_name],
        _ => state.children.iter().flat_map(names).collect(),
    }
}

fn sides(state: &DockAreaState) -> [Vec<&str>; 4] {
    let dock = |dock: &'_ Option<gpui_kit::component::dock::DockState>| match dock {
        Some(dock) => names(dock.panel())
            .into_iter()
            .map(|name| kinds().iter().map(PanelKind::name).find(|it| *it == name))
            .map(|name| name.unwrap_or("unknown"))
            .collect(),
        None => Vec::new(),
    };
    [
        dock(&state.left_dock),
        names(&state.center),
        dock(&state.bottom_dock),
        dock(&state.right_dock),
    ]
}

fn read(state: serde_json::Value) -> DockAreaState {
    complete(serde_json::from_value(state).unwrap(), &kinds(), &[])
}

fn tabs(names: &[&str], active: usize) -> serde_json::Value {
    let children: Vec<_> = names
        .iter()
        .map(|name| json!({"panel_name": name, "children": [], "info": {"panel": null}}))
        .collect();
    json!({
        "panel_name": "TabPanel",
        "children": children,
        "info": {"tabs": {"active_index": active}},
    })
}

fn split(children: &[serde_json::Value], sizes: &[f32]) -> serde_json::Value {
    json!({
        "panel_name": "StackPanel",
        "children": children,
        "info": {"stack": {"sizes": sizes, "axis": 0}},
    })
}

#[test]
fn the_layout_of_the_app_has_every_panel_at_its_side() {
    let state = complete(DockAreaState::default(), &kinds(), &[]);
    assert_eq!(
        sides(&state),
        [
            vec!["scene"],
            vec!["view"],
            vec!["assets", "console"],
            vec!["inspector", "agent"],
        ]
    );
    assert_eq!(state.left_dock.unwrap().size(), usual_size(Side::Left));
}

#[test]
fn a_panel_of_another_version_keeps_its_place_and_a_new_one_gets_one() {
    // `scene` and `agent` are new for this file, and `old` is gone from the app.
    let state = read(json!({
        "center": split(&[tabs(&["view", "old", "inspector"], 2), tabs(&["console"], 0)], &[300., 200.]),
        "bottom_dock": {
            "panel": tabs(&["assets"], 0),
            "placement": "bottom", "size": 240.0, "open": false,
        },
    }));
    assert_eq!(
        names(&state.center),
        ["view", "old", "inspector", "console"]
    );
    assert_eq!(sides(&state)[0], ["scene"]);
    assert_eq!(sides(&state)[3], ["agent"]);
    let bottom = state.bottom_dock.unwrap();
    assert_eq!((bottom.size(), bottom.open()), (pixels(240.), false));
    let first = &state.center.children[0];
    assert_eq!(first.info.active_index(), Some(2));
}

#[test]
fn what_makes_no_sense_is_left_out() {
    let state = read(json!({
        "center": split(
            &[
                tabs(&["view", "", "view", "assets"], 3),
                split(&[tabs(&[], 7), tabs(&["console"], 9)], &[]),
                json!({"panel_name": "loose", "children": [], "info": {"panel": null}}),
            ],
            &[-5., 1e30],
        ),
        "left_dock": {
            "panel": tabs(&["view", "scene"], 1),
            "placement": "right", "size": -3.0, "open": true,
        },
        "right_dock": {
            "panel": tabs(&["assets"], 0),
            "placement": "right", "size": 200.0, "open": true,
        },
    }));
    assert_eq!(names(&state.center), ["view", "assets", "console"]);
    let first = &state.center.children[0];
    assert_eq!(first.info.active_index(), Some(1), "assets was in front");
    let left = state.left_dock.as_ref().unwrap();
    assert_eq!(left.placement(), Side::Left.placement());
    assert_eq!(left.size(), usual_size(Side::Left));
    // Its only panel is elsewhere, so it gets the panels that belong there.
    assert_eq!(sides(&state)[3], ["inspector", "agent"]);
}

#[test]
fn a_whole_layout_does_not_change() {
    let once = complete(DockAreaState::default(), &kinds(), &[]);
    assert_eq!(complete(once.clone(), &kinds(), &[]), once);
}

/// Only the shares of a split are kept, so another window size is no change of the layout.
#[test]
fn a_larger_window_does_not_make_another_layout() {
    let kept = |sizes| {
        let parts = [tabs(&["view"], 0), tabs(&["console"], 0)];
        to_keep(read(json!({"center": split(&parts, sizes)})))
    };
    assert_eq!(kept(&[300., 200.]), kept(&[900., 600.]));
    assert_ne!(kept(&[300., 200.]), kept(&[200., 300.]));
}

fn wanted(size: f32) -> Wanted {
    Wanted {
        size: pixels(size),
        is_open: true,
    }
}

fn all(first: Side) -> Sides {
    Sides {
        left: wanted(280.),
        right: wanted(320.),
        bottom: wanted(220.),
        first,
        bottom_first: false,
    }
}

fn room(width: f32, height: f32, scale: f32) -> Room {
    Room {
        size: Size {
            width: pixels(width),
            height: pixels(height),
        },
        scale,
    }
}

fn fitted(sizes: [Option<f32>; 3]) -> Fitted {
    let [left, right, bottom] = sizes.map(|size| size.map(pixels));
    Fitted {
        left,
        right,
        bottom,
    }
}

#[test]
fn a_large_window_gives_every_side_what_the_person_wants() {
    let sides = all(Side::Right);
    let usual = fitted([Some(280.), Some(320.), Some(220.)]);
    assert_eq!(fit(&sides, room(1440., 850., 1.)), usual);
    let large = fitted([Some(560.), Some(640.), Some(440.)]);
    assert_eq!(fit(&sides, room(2400., 1300., 2.)), large);
}

#[test]
fn the_smallest_window_keeps_one_side_beside_the_middle() {
    let small = room(800., 454., 1.);
    let right = fit(&all(Side::Right), small);
    assert_eq!((right.left, right.right), (None, Some(pixels(320.))));
    let left = fit(&all(Side::Left), small);
    assert_eq!((left.left, left.right), (Some(pixels(280.)), None));
    assert!(left.bottom.unwrap() >= pixels(180.));
}

#[test]
fn the_bottom_opens_in_a_small_window_only_when_a_person_asks() {
    let small = room(800., 430., 2.);
    let mut sides = all(Side::Right);
    assert_eq!(fit(&sides, small).bottom, None);
    sides.prefer(Side::Bottom);
    assert!(fit(&sides, small).bottom.is_some());
    // Here it gets half, and it stays away by itself although that half is large enough.
    let low = room(1440., 400., 1.);
    assert_eq!(fit(&all(Side::Right), low).bottom, None);
    assert_eq!(fit(&sides, low).bottom, Some(pixels(200.)));
}

proptest! {
    #[test]
    fn the_middle_always_has_room(
        (left, right, bottom) in (0f32..4000., 0f32..4000., 0f32..4000.),
        open: [bool; 4],
        (width, height, scale) in (800f32..5000., 380f32..3000., 0.75f32..2.),
    ) {
        let is_open = |size, is_open| Wanted { size: pixels(size), is_open };
        let sides = Sides {
            left: is_open(left, open[0]),
            right: is_open(right, open[1]),
            bottom: is_open(bottom, open[2]),
            first: Side::Left,
            bottom_first: open[3],
        };
        let room = room(width, height, scale);
        let fitted = fit(&sides, room);
        let taken = fitted.left.unwrap_or_default() + fitted.right.unwrap_or_default();
        prop_assert!(room.size.width - taken + pixels(0.1) >= room.middle().width);
        for size in [fitted.left, fitted.right, fitted.bottom].into_iter().flatten() {
            prop_assert!(size >= pixels(100.) - pixels(0.1), "{size:?}");
        }
        prop_assert_eq!(fitted.left.is_some() || fitted.right.is_some(), open[0] || open[1]);
        let left = room.size.height - fitted.bottom.unwrap_or(Pixels::ZERO);
        prop_assert!(left + pixels(0.1) >= room.middle().height);
    }
}

/// A layout with a name serves every project, and the files belong to one.
#[test]
fn an_open_file_stays_in_the_window_and_not_in_a_layout_with_a_name() {
    let plain = complete(DockAreaState::default(), &kinds(), &[]);
    let file = SharedString::from("scene:assets/island.bsn");
    let with = complete(plain.clone(), &kinds(), &[file]);
    assert!(serde_json::to_string(&with).unwrap().contains("island.bsn"));
    assert_eq!(shape::without_documents(with), plain);
}
