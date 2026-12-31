// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::vte::ansi::{CursorShape, Rgb};
use proptest::collection::vec;
use proptest::prelude::*;

use super::{after, lines, size};
use crate::look::{contrast, for_tests};
use crate::screen::{Place, Screen, is_rest};

#[test]
fn text_stands_where_the_program_put_it() {
    let mut screen = after("one\r\n\x1b[31mtwo\x1b[0m\x1b[4;18Hend\x1b[1;5Hnew");
    let frame = screen.frame();
    assert_eq!(
        lines(&frame),
        ["one new", "two", "", "                 end"]
    );
    let cursor = frame.cursor.unwrap();
    assert_eq!(cursor.place, Place { line: 0, column: 7 });
    assert_eq!(cursor.shape, CursorShape::Block);
    let two = &frame.rows[1].cells[0];
    let red = contrast::readable(for_tests().named[1], for_tests().ground, 4.5);
    assert_eq!((two.ink, two.ground), (red, None));
}

#[test]
fn a_long_line_goes_on_in_the_next_one() {
    let mut screen = after("0123456789012345678901234");
    let frame = screen.frame();
    assert_eq!(lines(&frame)[..2], ["01234567890123456789", "01234"]);
    assert!(frame.rows[0].goes_on && !frame.rows[1].goes_on);

    // With more room it is one line again.
    screen.resize(size(30, 4));
    assert_eq!(lines(&screen.frame())[0], "0123456789012345678901234");
}

#[test]
fn wide_signs_and_marks_keep_their_places() {
    let mut screen = after("日本 e\u{301} 👍🏽 x");
    let frame = screen.frame();
    let cells = &frame.rows[0].cells;
    assert_eq!(cells[0].sign, '日');
    assert!(is_rest(cells[1].flags));
    assert_eq!(cells[2].sign, '本');
    assert_eq!(cells[5].sign, 'e');
    assert_eq!(cells[5].marks.as_deref(), Some("\u{301}"));
    assert_eq!(lines(&frame)[0], "日本 e\u{301} 👍🏽 x");
    // The text of a line knows the column of each of its signs.
    let (text, columns) = frame.rows[0].text();
    assert_eq!(text.chars().count(), columns.len());
    assert_eq!(columns[..5], [0, 2, 4, 5, 5]);
}

#[test]
fn right_to_left_text_stays_in_the_order_of_the_program() {
    let mut screen = after("\u{5d0}\u{5d1}\u{5d2} a");
    let frame = screen.frame();
    let signs: Vec<char> = frame.rows[0].cells[..5]
        .iter()
        .map(|cell| cell.sign)
        .collect();
    assert_eq!(signs, ['\u{5d0}', '\u{5d1}', '\u{5d2}', ' ', 'a']);
}

#[test]
fn every_kind_of_text_can_be_read() {
    let mut screen = after(
        "\x1b[30mblack\x1b[2mdim\x1b[0m\x1b[38;2;30;30;30mrgb\r\n\
         \x1b[0;7mturned\x1b[0m\x1b[43;37mpair\r\n\
         \x1b[0;38;5;16;48;5;17mtable\r\n\x1b[0;8mhidden",
    );
    let frame = screen.frame();
    for cell in frame.rows.iter().flat_map(|row| &row.cells) {
        let ground = cell.ground.unwrap_or(frame.ground);
        assert!(contrast::between(cell.ink, ground) >= 4.5, "{cell:?}");
    }
    assert_eq!(lines(&frame)[3], "");
    assert_eq!(frame.rows[1].cells[0].ground, Some(for_tests().ink));
}

#[test]
fn the_parts_of_a_drawing_keep_their_color() {
    let mut screen = after("\x1b[38;2;30;30;30m█x");
    let frame = screen.frame();
    let dark = Rgb {
        r: 30,
        g: 30,
        b: 30,
    };
    assert_eq!(frame.rows[0].cells[0].ink, dark);
    assert_ne!(frame.rows[0].cells[1].ink, dark);
}

#[test]
fn lines_under_text_have_a_kind_and_a_color() {
    let mut screen = after("\x1b[4mu\x1b[4:3m\x1b[58;2;255;0;0mc\x1b[0m\x1b[9ms\x1b[0mn");
    let frame = screen.frame();
    let [under, curl, strike, none] = &frame.rows[0].cells[..4] else {
        panic!("four signs");
    };
    assert!(under.flags.contains(Flags::UNDERLINE));
    assert_eq!(under.underline, Some(under.ink));
    assert!(curl.flags.contains(Flags::UNDERCURL));
    assert_eq!(curl.underline, Some(Rgb { r: 255, g: 0, b: 0 }));
    assert!(strike.flags.contains(Flags::STRIKEOUT) && strike.underline.is_none());
    assert!(none.flags.is_empty() && none.underline.is_none());
}

#[test]
fn a_program_that_fills_the_screen_gives_it_back() {
    let mut screen = after("before\x1b[?1049h\x1b[2J\x1b[Hfull");
    assert_eq!(lines(&screen.frame())[0], "full");
    assert!(screen.modes().fills_the_screen());
    screen.feed(b"\x1b[?1049l");
    assert_eq!(lines(&screen.frame())[0], "before");
    assert!(!screen.modes().fills_the_screen());
}

#[test]
fn a_change_that_is_not_done_is_not_shown() {
    let mut screen = after("old\x1b[?2026h\x1b[Hnew");
    assert_eq!(lines(&screen.frame())[0], "old");
    assert!(screen.waits_until().is_some());
    screen.feed(b"\x1b[?2026l");
    assert_eq!(lines(&screen.frame())[0], "new");
    assert_eq!(screen.waits_until(), None);

    // A program that never says it is done has no power over the screen.
    screen.feed(b"\x1b[?2026h\x1b[Hend");
    screen.wait_no_longer();
    assert_eq!(lines(&screen.frame())[0], "end");
}

#[test]
fn the_lines_above_have_a_limit_and_can_be_seen() {
    let mut screen = after("");
    for number in 0..20_000 {
        screen.feed(format!("{number}\r\n").as_bytes());
    }
    let frame = screen.frame();
    assert_eq!((frame.above, frame.below), (10_000, 0));
    screen.scroll(5);
    let frame = screen.frame();
    assert_eq!((frame.above, frame.below), (9_995, 5));
    assert_eq!(lines(&frame)[0], "19992");
    assert_eq!(frame.cursor, None);

    // New lines do not move what the person reads.
    screen.feed(b"a\r\nb\r\n");
    assert_eq!(lines(&screen.frame())[0], "19992");

    screen.scroll_to_the_top();
    assert_eq!(screen.frame().above, 0);
    screen.scroll_to(3);
    assert_eq!(screen.frame().below, 3);
    screen.forget_the_lines_above();
    assert_eq!(screen.frame().above, 0);
}

#[test]
fn a_wide_window_keeps_fewer_lines() {
    let mut screen = Screen::new(size(1_000, 2), for_tests());
    screen.feed("\n".repeat(20_000).as_bytes());
    assert_eq!(screen.frame().above, 2_500);
}

#[test]
fn lines_are_counted_that_are_not_kept() {
    let mut screen = after("");
    screen.feed("a\r\n".repeat(20_000).as_bytes());
    assert_eq!(screen.frame().passed, 19_997);
    // The other screen keeps none, and has a count of its own.
    screen.feed(b"\x1b[?1049h\x1b[H1\r\n2\r\n3\r\n4\r\n5");
    assert_eq!(screen.frame().passed, 1);
    // Here only the lines from the second one on scroll.
    screen.feed(b"\x1b[2;4r\x1b[4;1H\n\n");
    assert_eq!(screen.frame().passed, 1);
    screen.feed(b"\x1b[?1049l");
    assert_eq!(screen.frame().passed, 19_997);
}

proptest! {
    /// While there is room above the screen, the lines there are the ones that left it.
    #[test]
    fn the_count_is_that_of_the_lines_above(parts in vec(part(), 0..60)) {
        let mut screen = after("");
        for part in &parts {
            screen.feed(part.as_bytes());
        }
        let frame = screen.frame();
        prop_assert_eq!(frame.passed, frame.above);
    }
}

fn part() -> impl Strategy<Value = String> {
    prop_oneof![
        "[a-z ]{0,50}",
        "[\u{65e5}\u{672c}a]{0,30}",
        "[\r\n\t]{1,4}",
        Just("\x1bD".to_owned()),
        Just("\x1bE".to_owned()),
        (0..6_u8).prop_map(|lines| format!("\x1b[{lines}S")),
        (0..6_u8).prop_map(|lines| format!("\x1b[{lines}M")),
        (0..6_u8).prop_map(|lines| format!("\x1b[{lines}T")),
        (1..5_u8, 1..5_u8).prop_map(|(top, end)| format!("\x1b[{top};{end}r")),
        (1..5_u8, 1..21_u8).prop_map(|(line, column)| format!("\x1b[{line};{column}H")),
        prop_oneof![
            Just("\x1b[?7l"),
            Just("\x1b[?7h"),
            Just("\x1b[4h"),
            Just("\x1b[4l")
        ]
        .prop_map(str::to_owned),
    ]
}
