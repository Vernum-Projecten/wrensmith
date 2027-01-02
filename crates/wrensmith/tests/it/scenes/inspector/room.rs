// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What has room in an inspector of the usual width.

use gpui_kit::test::{ElementSnapshot, TestQueryExt};
use gpui_kit::{AnyWindowHandle, Pixels, Role, TestAppContext, px, size};

use super::{click_field, open};
use crate::person::*;

/// How wide "Thickness" and "-156.01" are in our fonts at 13 pixels. The letters of a test are wider than those of a name.
const NAME: f32 = 62.8;
const NUMBER: f32 = 54.6;
/// The same for "-12.5", with the cursor behind it.
const SHORT_NUMBER: f32 = 40.;
/// The least width of one of three numbers in a line, in root sizes.
const LEAST: f32 = 4.;
/// The room between two of them.
const BETWEEN: f32 = 0.25;
/// The text moves when the cursor comes that near to its end, so this lies behind the edge of the field.
const BEHIND: f32 = 10.;

#[gpui_kit::test]
fn three_long_numbers_and_a_long_name_have_room(cx: &mut TestAppContext) {
    let (_desk, _, window) = open("valued.bsn", cx);
    cx.simulate_window_resize(window, size(px(1280.), px(800.)));
    for _ in 0..3 {
        step(cx);
    }
    for row in ["Position", "Rotation"] {
        let (name, texts) = widths(row, window, cx);
        assert!(name >= px(NAME), "{row}: {name:?}");
        assert!(texts.iter().all(|text| *text >= px(NUMBER)), "{texts:?}");
    }
}

/// A narrower inspector puts a number below the others before it cuts five signs.
#[gpui_kit::test]
fn three_short_numbers_have_room_wherever_they_share_a_line(cx: &mut TestAppContext) {
    let (_desk, _, window) = open("valued.bsn", cx);
    click_field("Position X", window, cx);
    let mut is_narrower = false;
    for _ in 0..6 {
        act(window, "panel::Narrower", cx);
        step(cx);
        let Some((_, texts)) = widths_in_a_line("Position", window, cx) else {
            continue;
        };
        let beyond_the_least = look(window, cx, |window| {
            let [x, y] = ["Position X", "Position Y"].map(|name| window.find_by_label(name));
            let field = y.bounds().left() - x.bounds().left() - window.rem_size() * BETWEEN;
            field - window.rem_size() * LEAST
        });
        let least = texts[0] - beyond_the_least.unwrap();
        assert!(least >= px(SHORT_NUMBER), "{texts:?}, and {least:?}");
        is_narrower |= texts[0] < px(NUMBER);
    }
    assert!(is_narrower);
}

/// Returns how much room the name of a row and its three numbers have.
fn widths(row: &str, window: AnyWindowHandle, cx: &mut TestAppContext) -> (Pixels, [Pixels; 3]) {
    widths_in_a_line(row, window, cx).unwrap()
}

/// The same, or nothing when the numbers do not share a line.
fn widths_in_a_line(
    row: &str,
    window: AnyWindowHandle,
    cx: &mut TestAppContext,
) -> Option<(Pixels, [Pixels; 3])> {
    look(window, cx, |window| {
        let all = window.elements();
        let fields = ["X", "Y", "Z"].map(|letter| {
            let name = format!("{row} {letter}");
            let field = all.iter().rfind(|it| it.label() == Some(name.as_str()));
            field.map(ElementSnapshot::bounds)
        });
        let [Some(x), Some(y), Some(z)] = fields else {
            return None;
        };
        let fields = [x, y, z];
        if fields.iter().any(|field| field.top() != x.top()) {
            return None;
        }
        // The place of the text itself, which has no name of its own.
        let texts = fields.map(|field| {
            let text = all.iter().find(|it| {
                it.role() == Some(Role::TextInput) && field.contains(&it.bounds().center())
            });
            text.unwrap().bounds().size.width - px(BEHIND)
        });
        let name = all.iter().find(|it| {
            let middle = it.bounds().center();
            it.role() == Some(Role::Label)
                && (fields[0].top()..fields[0].bottom()).contains(&middle.y)
                && middle.x < fields[0].left()
        });
        // In a narrow inspector it stands above them.
        let name = name.map_or(px(0.), |name| name.bounds().size.width);
        Some((name, texts))
    })
    .unwrap()
}
