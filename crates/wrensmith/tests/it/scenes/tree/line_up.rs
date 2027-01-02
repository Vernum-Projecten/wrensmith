// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Lining up what is chosen in the tree.

use super::super::kept::wait_without;
use super::*;

/// The stand-in puts everything that it lines up at 7.
#[gpui_kit::test]
fn two_things_are_lined_up_as_one_step_and_one_thing_is_not(cx: &mut TestAppContext) {
    let (desk, window) = open(TEXT, cx);
    let file = desk.games().join("herd/assets/island.bsn");
    let save_and_read = |cx: &mut TestAppContext| {
        press(window, keys("cmd-s", "ctrl-s"), cx);
        wait_without("Scene, not saved yet", cx);
        fs::read_to_string(&file).unwrap()
    };
    click_row("House", Modifiers::default(), window, cx);
    wait_rows("island.bsn *House Sun PointLight", cx);
    let before = save_and_read(cx);
    act(window, "scene::LineUpLeft", cx);
    click_row("Sun", more(), window, cx);
    wait_rows("island.bsn *House *Sun PointLight", cx);
    // Two things have only one gap.
    act(window, "scene::EvenGaps", cx);
    assert_eq!(save_and_read(cx), before);
    for from_the_menu in [false, true] {
        if from_the_menu {
            press(window, "shift-f10", cx);
            for _ in 0..8 {
                press(window, "down", cx);
            }
            press(window, "right", cx);
            press(window, "enter", cx);
        } else {
            act(window, "scene::LineUpLeft", cx);
        }
        wait_words("Scene, not saved yet", cx);
        let after = save_and_read(cx);
        assert_eq!(after.matches("x: 7.0").count(), 2, "{after}");
        undo(window, cx);
        wait_words("Scene, not saved yet", cx);
        assert_eq!(save_and_read(cx), before);
    }
}
