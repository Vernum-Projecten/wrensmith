// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{after, size};
use crate::screen::{Found, Motion, Place, Unit};

fn place(line: usize, column: usize) -> Place {
    Place { line, column }
}

#[test]
fn the_mouse_selects_signs_words_and_lines() {
    let mut screen = after("one two.three\r\nfour");
    screen.select(Unit::Sign, place(0, 1), false);
    assert_eq!(screen.selected(), None);
    screen.select_to(place(1, 1), true);
    assert_eq!(screen.selected().as_deref(), Some("ne two.three\nfo"));
    assert!(screen.frame().rows[0].cells[1].is_selected);
    assert!(!screen.frame().rows[0].cells[0].is_selected);

    screen.select(Unit::Word, place(0, 5), false);
    assert_eq!(screen.selected().as_deref(), Some("two.three"));
    screen.select(Unit::Line, place(0, 5), false);
    assert_eq!(screen.selected().as_deref(), Some("one two.three\n"));
    screen.select(Unit::Columns, place(0, 0), false);
    screen.select_to(place(1, 1), true);
    assert_eq!(screen.selected().as_deref(), Some("on\nfo"));
    screen.select_all();
    assert_eq!(
        screen.selected().map(|text| text.trim_end().to_owned()),
        Some("one two.three\nfour".into())
    );
    screen.select_nothing();
    assert_eq!(screen.selected(), None);
}

#[test]
fn a_line_that_goes_on_is_copied_as_one() {
    let mut screen = after("01234567890123456789 and on");
    screen.select_all();
    assert_eq!(
        screen.selected().map(|text| text.trim_end().to_owned()),
        Some("01234567890123456789 and on".into())
    );
}

#[test]
fn the_keyboard_selects_too() {
    let mut screen = after("one\r\ntwo");
    screen.mark_to(Motion::Up, true);
    assert_eq!(screen.selected(), None);

    screen.mark(true);
    assert!(screen.frame().is_marking);
    screen.mark_to(Motion::LineStart, false);
    screen.mark_to(Motion::Up, false);
    assert_eq!(
        screen.frame().cursor.map(|cursor| cursor.place),
        Some(place(0, 0))
    );
    screen.mark_to(Motion::Right, true);
    screen.mark_to(Motion::Down, true);
    assert_eq!(screen.selected().as_deref(), Some("one\ntw"));
    screen.mark_to(Motion::Left, false);
    assert_eq!(screen.selected(), None);
    screen.mark_to(Motion::Top, false);
    screen.mark_to(Motion::Bottom, true);
    assert_eq!(
        screen.selected().map(|text| text.trim_end().to_owned()),
        Some("one\ntwo".into())
    );
    screen.mark(false);
    assert!(!screen.frame().is_marking);
}

#[test]
fn a_search_goes_through_all_lines() {
    let mut screen = after("");
    for number in 0..100 {
        screen.feed(format!("line {number}\r\n").as_bytes());
    }
    let found = |count, current| {
        Some(Found {
            count,
            more: false,
            current,
        })
    };
    // The newest one comes first, because it is the nearest.
    screen.search("LINE 1");
    assert_eq!(screen.frame().found, found(0, None));
    screen.search("line 1");
    assert_eq!(screen.frame().found, found(11, Some(11)));
    assert_eq!(screen.selected().as_deref(), Some("line 1"));
    screen.search_further(true);
    assert_eq!(screen.frame().found, found(11, Some(10)));
    screen.search_further(false);
    screen.search_further(false);
    assert_eq!(screen.frame().found, found(11, Some(1)));

    let frame = screen.frame();
    let marked = frame.rows.iter().flat_map(|row| &row.cells);
    assert_eq!(marked.filter(|cell| cell.is_selected).count(), 6);
    screen.search("");
    assert_eq!(screen.frame().found, None);
}

#[test]
fn a_search_takes_every_sign_as_it_is() {
    let mut screen = after("a.b (c) <d> [e]$^\\");
    for text in ["a.b", "(c)", "<d>", "[e]", "$^\\", "b (c) <"] {
        screen.search(text);
        assert_eq!(screen.selected().as_deref(), Some(text));
    }
    screen.search("a_b");
    assert_eq!(screen.selected(), None);
    // Everything that was found on the screen has another ground.
    screen.search(" ");
    let frame = screen.frame();
    assert_eq!(
        frame.rows[0].cells[3].ground,
        Some(crate::look::for_tests().found)
    );
}

#[test]
fn a_selection_survives_a_new_height_and_a_search_a_new_width() {
    let mut screen = after("one\r\ntwo");
    screen.search("two");
    screen.resize(size(20, 3));
    assert_eq!(screen.selected().as_deref(), Some("two"));
    screen.resize(size(10, 3));
    screen.search_further(true);
    assert_eq!(screen.selected().as_deref(), Some("two"));
}

/// Windows clears the screen before the first word of a program.
#[test]
fn all_text_begins_with_the_first_line() {
    let start = "\x1b[?9001h\x1b[?1004h\x1b[?25l\x1b[2J\x1b[m\x1b[H";
    let mut screen = after(format!("{start}one two\r\nthree\r\n\x1b]0;a\x07\x1b[?25h"));
    screen.select_all();
    let text = screen.selected().unwrap_or_default();
    assert_eq!(text.trim_end(), "one two\nthree", "{text:?}");
}
