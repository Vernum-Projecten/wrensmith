// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The windows read in the direction of the texts of the app.

use gpui_kit::TestAppContext;
use gpui_kit::base::LayoutDirection;

#[gpui_kit::test]
fn the_language_of_the_app_decides_and_not_that_of_the_system(cx: &mut TestAppContext) {
    // GPUI Kit does this by itself on a computer in Arabic or Hebrew.
    cx.update(|cx| LayoutDirection::Rtl.set_global(cx));
    cx.update(wrensmith::start);
    assert_eq!(
        cx.update(|cx| LayoutDirection::global(cx)),
        LayoutDirection::Ltr
    );
}
