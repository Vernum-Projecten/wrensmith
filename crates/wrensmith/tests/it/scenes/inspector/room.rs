// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What has room in an inspector of the usual width.

use gpui_kit::test::TestQueryExt;
use gpui_kit::{Role, TestAppContext, px, size};

use super::open;
use crate::person::*;

/// How wide "Thickness" and "-156.01" are in our fonts at 13 pixels. The letters of a test are wider than those of a name.
const NAME: f32 = 62.8;
const NUMBER: f32 = 54.6;

#[gpui_kit::test]
fn three_long_numbers_and_a_long_name_have_room(cx: &mut TestAppContext) {
    let (_desk, _, window) = open("valued.bsn", cx);
    cx.simulate_window_resize(window, size(px(1280.), px(800.)));
    for _ in 0..3 {
        step(cx);
    }
    let rooms = look(window, cx, |window| {
        let all = window.elements();
        let fields = ["Rotation X", "Rotation Y", "Rotation Z"].map(|name| {
            let field = all.iter().rfind(|it| it.label() == Some(name));
            field.unwrap().bounds()
        });
        assert!(fields.iter().all(|field| field.top() == fields[0].top()));
        // The place of the text itself, which has no name of its own.
        let texts = fields.map(|field| {
            let text = all.iter().find(|it| {
                it.role() == Some(Role::TextInput) && field.contains(&it.bounds().center())
            });
            text.unwrap().bounds().size.width
        });
        let name = all.iter().find(|it| {
            let middle = it.bounds().center();
            it.role() == Some(Role::Label)
                && (fields[0].top()..fields[0].bottom()).contains(&middle.y)
                && middle.x < fields[0].left()
        });
        (name.unwrap().bounds().size.width, texts)
    });
    let (name, texts) = rooms.unwrap();
    assert!(name >= px(NAME), "{name:?}");
    assert!(texts.iter().all(|text| *text >= px(NUMBER)), "{texts:?}");
}
