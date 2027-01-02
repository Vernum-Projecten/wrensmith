// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Choices with values of their own, and values that can be missing.

use std::fs;

use gpui_kit::TestAppContext;

use super::{click_field, holds_one_step, open_with, type_in};

const GARDEN: &str = "#Inn
village::Garden { pond: Some(village::Pond { fish: 3, is_deep: false }), gate: village::Gate::Wooden { width: 1.5 } }
village::Weather::Rain(0.5)
";
use crate::person::press;

/// The values of a choice stand below it, and a switch is beside a value that can be missing.
#[gpui_kit::test]
fn a_choice_and_a_missing_value_bring_their_own_values(cx: &mut TestAppContext) {
    let (_desk, file, window) = open_with("garden.bsn", GARDEN, cx);
    let before = fs::read_to_string(&file).unwrap();
    for (field, typed, part) in [
        ("Width", "2", "gate: village::Gate::Wooden { width: 2.0 }"),
        (
            "Opens",
            "0.25",
            "opens: core::time::Duration { secs: 0, nanos: 250000000 }",
        ),
        ("Seen To", "9", "seen: 2.0..9.0"),
        ("Fish", "4", "fish: 4"),
    ] {
        type_in(field, typed, window, cx);
        press(window, "enter", cx);
        holds_one_step(&file, &before, part, window, cx);
    }
    for (field, part) in [
        ("Fence has a value", "fence: Some(0.0)"),
        ("Pond has a value", "pond: None"),
    ] {
        click_field(field, window, cx);
        holds_one_step(&file, &before, part, window, cx);
    }
    for (field, part) in [
        ("Gate", "gate: village::Gate::Open"),
        ("Kind", "village::Weather::Dry"),
    ] {
        click_field(field, window, cx);
        press(window, "up", cx);
        press(window, "enter", cx);
        holds_one_step(&file, &before, part, window, cx);
    }
}
