// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::mem::size_of;

use alacritty_terminal::grid::Dimensions as _;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::{Cell, Flags};
use proptest::prelude::*;

use super::{after, answer, lines, size};
use crate::look::for_tests;
use crate::screen::{Motion, Place, SCREENS_AT_ONCE, Screen, Unit};

#[test]
fn nothing_reads_or_sets_the_clipboard() {
    // The first text is `echo evil`.
    let screen = after("\x1b]52;c;ZWNobyBldmls\x07\x1b]52;c;?\x07\x1b]52;;?\x1b\\");
    assert_eq!(answer(&screen), "");
}

/// Somebody who copies a line would take along what the program did not show.
#[test]
fn hidden_text_is_not_there_to_copy_or_find() {
    let mut screen = after("npm i \x1b[8m; evil \u{65e5}e\u{301}\x1b[0mpad");
    assert_eq!(lines(&screen.frame())[0], "npm i           pad");
    screen.select(Unit::Line, Place { line: 0, column: 0 }, false);
    assert_eq!(screen.selected().as_deref(), Some("npm i           pad\n"));
    screen.search("evil");
    let found = screen.frame().found;
    assert_eq!(found.map(|found| found.count), Some(0));
}

/// Six bytes can ask for 65,535 signs, and a program can write them without end.
#[test]
fn a_repeated_sign_fills_the_screen_and_holds_up_nothing() {
    let text = format!("a{}", "\x1b[65535b".repeat(2_000));
    let mut screen = after(&text);
    // The lines that went up say how many signs were really written.
    let cells = 20 * 4;
    let written = screen.term.history_size() * 20;
    let most = text.len() + cells * SCREENS_AT_ONCE;
    assert!((cells..=most).contains(&written), "{written} of {most}");
    assert_eq!(lines(&screen.frame())[..3], [&*"a".repeat(20); 3]);
    // As much as a line needs is always there.
    let mut screen = after("\x1b[H-\x1b[19b".repeat(500));
    assert_eq!(lines(&screen.frame())[0], "-".repeat(20));
}

#[test]
fn a_title_reaches_nothing_and_never_comes_back() {
    let mut screen =
        after("\x1b]0;echo evil\x07\x1b]2;echo evil\x1b\\\x1b[22t\x1b[23t\x1b[21t\x1b[20t");
    assert_eq!(answer(&screen), "");
    assert_eq!(lines(&screen.frame()), [""; 4]);
}

/// Each of these once ran a command in some terminal, because the answer held words of the program.
#[test]
fn an_answer_holds_no_words_of_the_program() {
    let screen = after(
        "\x05\x1bP$qecho evil\x1b\\\x1bP+q726d\x1b\\\x1b]1337;ReportCell=evil\x07\
         \x1b]4;evil;?\x07\x1b]50;?\x07\x1b[=c\x1b[>q\x1b_evil\x1b\\\x1b^evil\x1b\\",
    );
    assert_eq!(answer(&screen), "");
}

#[test]
fn an_answer_is_a_number_or_a_fixed_form() {
    let screen = after("ab\x1b[6n\x1b[5n\x1b[c\x1b[18t\x1b[14t\x1b[?2004$p\x1b[4$p\x1b[?u");
    assert_eq!(
        answer(&screen),
        "\x1b[1;3R\x1b[0n\x1b[?6c\x1b[8;4;20t\x1b[4;64;160t\x1b[?2004;2$y\x1b[4;2$y\x1b[?0u"
    );
    let screen = after("\x1b]11;?\x07\x1b]4;1;?\x1b\\");
    assert_eq!(
        answer(&screen),
        "\x1b]11;rgb:1414/1414/1414\x07\x1b]4;1;rgb:c8c8/2828/2828\x1b\\"
    );
}

#[test]
fn a_program_that_never_listens_does_not_fill_the_memory() {
    let screen = after("\x1b[c".repeat(1_000_000));
    assert!(screen.take_replies().len() <= 64 * 1024);
}

#[test]
fn only_a_web_page_or_a_mail_address_becomes_a_link() {
    let link = |address: &str| {
        let mut screen = after(format!("\x1b]8;;{address}\x07text\x1b]8;;\x07 no"));
        let frame = screen.frame();
        let at = |column| frame.link_at(Place { line: 0, column });
        assert!(at(6).is_none());
        at(1).map(|(address, places)| (address.as_str().to_owned(), places.len()))
    };
    assert_eq!(
        link("https://a.example/b"),
        Some(("https://a.example/b".into(), 4))
    );
    assert_eq!(link("file:///Applications/A.app"), None);
    assert_eq!(link("ssh://-oProxyCommand=a"), None);
    assert_eq!(
        link(&format!("https://a.example/{}", "a".repeat(3000))),
        None
    );
}

#[test]
fn an_address_in_the_text_goes_on_over_the_end_of_a_line() {
    let mut screen = after("go https://a.example/long?x=1 now");
    let frame = screen.frame();
    let (address, places) = frame.link_at(Place { line: 1, column: 2 }).unwrap();
    assert_eq!(address.as_str(), "https://a.example/long?x=1");
    assert_eq!(places.first(), Some(&Place { line: 0, column: 3 }));
    assert_eq!(frame.addresses(), [address]);
    assert!(frame.link_at(Place { line: 0, column: 1 }).is_none());
}

/// More than 4096 of these end `alacritty_terminal`.
#[test]
fn a_program_that_asks_for_keys_again_and_again_ends_nothing() {
    let screen = after("\x1b[>1u".repeat(5_000));
    assert!(screen.modes().tells_keys_apart());
    let screen = after(format!("{}\x1b[<40u", "\x1b[>1u".repeat(5_000)));
    assert!(!screen.modes().tells_keys_apart());
    let titles = after("\x1b[22;0t".repeat(5_000));
    assert_eq!(answer(&titles), "");
}

#[test]
fn each_screen_has_its_own_way_to_hear_of_keys() {
    let mut screen = after("\x1b[>1u\x1b[?1049h");
    assert!(!screen.modes().tells_keys_apart());
    screen.feed(b"\x1b[=1;1u\x1b[?u");
    assert_eq!(answer(&screen), "\x1b[?1u");
    screen.feed(b"\x1b[=1;3u");
    assert!(!screen.modes().tells_keys_apart());
    screen.feed(b"\x1b[?1049l");
    assert!(screen.modes().tells_keys_apart());
    screen.feed(b"\x1bc");
    assert!(!screen.modes().tells_keys_apart());
}

#[test]
fn one_sign_takes_no_mountain_of_marks() {
    let mut screen = after(format!("a{}b", "\u{301}".repeat(10_000)));
    let frame = screen.frame();
    let marks = frame.rows[0].cells[0].marks.as_deref().unwrap();
    assert_eq!(marks.chars().count(), 30);
    assert_eq!(frame.rows[0].cells[1].sign, 'b');
}

/// A link of its own for each sign would take 2 KB for each of the cells above the screen.
#[test]
fn links_do_not_fill_the_memory() {
    let mut screen = Screen::new(size(100, 10), for_tests());
    let long = "a".repeat(2_000);
    for number in 0..60_000 {
        screen.feed(format!("\x1b]8;;https://a.example/{long}{number}\x07x").as_bytes());
    }
    let grid = screen.term.grid();
    let bytes: usize = grid
        .iter_from(alacritty_terminal::index::Point::new(
            alacritty_terminal::grid::Dimensions::topmost_line(grid),
            alacritty_terminal::index::Column(0),
        ))
        .filter_map(|cell| cell.hyperlink())
        .map(|link| link.uri().len())
        .sum();
    assert!(bytes < 33 * 1024 * 1024, "{bytes}");
    // The newest are still there.
    assert_ne!(screen.frame().links, []);
}

#[test]
fn a_cell_is_as_small_as_the_limit_counts_on() {
    assert!(size_of::<Cell>() <= 24);
}

/// Parts of sequences come far more often than chance would bring them.
/// Only lines that go up at the top of the screen move what a person reads above it. Each of these once
/// moved it past the first line, and drawing that ended the app.
#[test]
fn a_part_of_the_screen_that_scrolls_leaves_the_lines_above_in_place() {
    let start = "one\r\ntwo\r\nthree\r\nfour\r\nfive\r\nsix";
    for part in [
        "\x1b[2;1H\x1b[M",
        "\x1b[2;1H\x1b[2M",
        "\x1b[2;4r\x1b[S",
        // The second one is no part of a screen, so the first one still counts.
        "\x1b[2;4r\x1b[3;2r\x1b[S",
        "\x1b[2;4r\x1b[4;1H\n",
        "\x1b[2;4r\x1b[4;1H\x1bE",
        "\x1b[2;4r\x1b[4;20Hab",
        "\x1b[2;4r\x1b[4;20Ha\t",
        "\x1b[2;4r\x1b[4;20H\x1b[8mab",
    ] {
        for offset in 1..=2 {
            let mut screen = after(start);
            screen.scroll(offset);
            let before = lines(&screen.frame());
            screen.feed(part.repeat(3).as_bytes());
            let above = usize::try_from(offset).unwrap_or_default();
            let now = lines(&screen.frame());
            assert_eq!(now[..above], before[..above], "{part:?}");
            assert_eq!(screen.term.grid().display_offset(), above, "{part:?}");
        }
    }
}

/// Random bytes found this one.
#[test]
fn a_line_that_goes_away_below_what_was_found_ends_nothing() {
    let mut screen = Screen::new(size(19, 1), for_tests());
    screen.feed("\u{23a}        \0          ".as_bytes());
    screen.resize(size(2, 19));
    screen.search("\u{23a}");
    screen.feed("\t\t\u{65e5}\u{2588}\x1b[M".as_bytes());
    assert_eq!(screen.frame().rows.len(), 19);
}

/// A program can take away the first half of a wide sign, or the line that another one goes on in.
#[test]
fn half_a_sign_and_half_a_line_end_nothing() {
    for bytes in [
        // The cursor stands on it.
        "\u{65e5}\r\x1b[P",
        "\u{65e5}\x1b[P\r\x1b[P",
        // The empty cell before a sign that had no room comes to the last line.
        "\x1b[3;20H\u{65e5}\x1b[H\x1b[L",
        // So does a line that went on in the next one.
        "\x1b[3;1H0123456789012345678901\x1b[H\x1b[L",
    ] {
        let mut screen = after(bytes);
        assert_eq!(screen.frame().rows.len(), 4);
        screen.select_all();
        let _text = screen.selected();
        screen.select(Unit::Word, Place { line: 0, column: 0 }, false);
        let _text = screen.selected();
        screen.search("a");
        screen.mark(true);
        for motion in [
            Motion::Left,
            Motion::WordLeft,
            Motion::Bottom,
            Motion::Right,
        ] {
            screen.mark_to(motion, true);
        }
        let _text = screen.selected();
        assert_eq!(screen.frame().rows.len(), 4);
    }
}

/// The wide sign stands on the next line, which is not selected.
#[test]
fn a_line_with_no_room_for_a_wide_sign_copies_only_its_own() {
    let mut screen = after("first\r\n0123456789012345678\u{65e5}");
    let start = Place { line: 1, column: 0 };
    let end = Place {
        line: 1,
        column: 19,
    };
    for unit in [Unit::Sign, Unit::Columns] {
        screen.select(unit, start, false);
        screen.select_to(end, true);
        assert_eq!(screen.selected().as_deref(), Some("0123456789012345678"));
    }
}

/// The whole screen goes up again after these, and the person keeps reading the same lines.
#[test]
fn new_lines_move_along_what_is_read_above_them() {
    let start = "one\r\ntwo\r\nthree\r\nfour\r\nfive\r\nsix";
    for whole in ["", "\x1b[2;4r\x1b[r", "\x1b[2;4r\x1b[?3h", "\x1b[2;3r\x1bc"] {
        let mut screen = after(whole);
        screen.feed(start.as_bytes());
        screen.scroll(2);
        let before = lines(&screen.frame());
        screen.feed(b"\x1b[4;1H\nseven");
        let now = lines(&screen.frame());
        assert_eq!(now, before, "{whole:?}");
    }
}

/// The empty cell at the end of the lowest line belongs to a sign that nobody sees yet.
#[test]
fn a_search_for_a_wide_sign_below_the_lowest_line_comes_to_an_end() {
    let mut screen = after("\x1b[4;1H0123456789012345678\u{65e5}");
    screen.search("\u{65e5}");
    screen.scroll(1);
    let frame = screen.frame();
    assert_eq!(frame.below, 1);
    assert_eq!(frame.found.map(|found| found.count), Some(1));
}

/// Says whether each half of a wide sign has the other one beside it.
fn is_whole(screen: &Screen) -> bool {
    let grid = screen.term.grid();
    (screen.term.topmost_line().0..=screen.term.bottommost_line().0).all(|line| {
        let has = |column: usize, half| {
            column < grid.columns() && grid[Line(line)][Column(column)].flags.contains(half)
        };
        !has(0, Flags::WIDE_CHAR_SPACER)
            && (0..grid.columns()).all(|column| {
                has(column, Flags::WIDE_CHAR) == has(column + 1, Flags::WIDE_CHAR_SPACER)
            })
    })
}

/// The search of `alacritty_terminal` 0.26.0 found the same half again and again.
#[test]
fn a_search_for_a_wide_sign_that_was_cut_comes_to_an_end() {
    for cut in [
        "xx\u{65e5}xx\x1b[4G\x1b[X",
        "xx\u{65e5}xx\x1b[4G\x1b[K",
        "xx\u{65e5}xx\x1b[4G\x1b[J",
        "xx\u{65e5}xx\x1b[3G\x1b[1K",
        "xx\u{65e5}xx\x1b[3G\x1b[1J",
        "xx\u{65e5}xx\x1b[4G\x1b[P",
        "xx\u{65e5}xx\x1b[4G\x1b[@",
        "\x1b[19G\u{65e5}\x1b[H\x1b[@",
        "\x1b[4hxx\u{65e5}xx\x1b[4Ga",
    ] {
        let mut screen = after(cut);
        assert!(is_whole(&screen), "{cut:?}");
        screen.search("\u{65e5}");
        let found = screen.frame().found;
        assert_eq!(found.map(|found| found.count), Some(0), "{cut:?}");
    }
    // The other screen has no next line for what does not fit any more.
    let mut screen = after("\x1b[?1049h\x1b[H1234\u{65e5}");
    screen.resize(size(5, 4));
    screen.resize(size(20, 4));
    assert!(is_whole(&screen));
}

fn stream() -> impl Strategy<Value = Vec<u8>> {
    let part = prop_oneof![
        any::<Vec<u8>>(),
        "\\PC{0,8}".prop_map(String::into_bytes),
        "\x1b\\[[?<>=]?[0-9;:]{0,12}[ $]?[@-~]".prop_map(String::into_bytes),
        "\x1b\\][0-9]{1,3};[ -~]{0,20}(\x07|\x1b\\\\)".prop_map(String::into_bytes),
        "\x1b[ -~]".prop_map(String::into_bytes),
        "[\r\n\t\x08]{1,3}".prop_map(String::into_bytes),
        "(日|👍|a){1,3}(\r|\x08|\x1b\\[[0-3]?[@GHJKLMPSTX]){1,3}".prop_map(String::into_bytes),
        "(日|👍|\u{301}|\u{200d}|█){1,5}".prop_map(String::into_bytes),
    ];
    prop::collection::vec(part, 0..60).prop_map(|parts| parts.concat())
}

/// Another width leaves the mark of a line that goes on in the middle of the last one.
#[test]
fn the_keyboard_never_selects_below_the_last_line() {
    let mut screen = Screen::new(size(2, 3), for_tests());
    screen.feed("👍\r👍██日\x1b[P👍日a\x1b[H".as_bytes());
    screen.resize(size(3, 1));
    screen.mark(true);
    screen.mark_to(Motion::Right, false);
    let last = screen.term.bottommost_line();
    assert!(screen.term.vi_mode_cursor.point.line <= last);
    screen.mark_to(Motion::WordLeft, true);
}

/// An editor such as vim opens the other screen, which has no lines above.
#[test]
fn the_keyboard_goes_on_when_the_lines_above_are_gone() {
    let gone: [fn(&mut Screen); 2] = [
        |screen| screen.feed(b"\x1b[?1049h"),
        Screen::forget_the_lines_above,
    ];
    for goes in gone {
        let mut screen = after("line\r\n".repeat(300));
        screen.mark(true);
        screen.mark_to(Motion::Top, false);
        goes(&mut screen);
        assert!(screen.frame().is_marking);
        screen.mark_to(Motion::WordLeft, true);
        assert_eq!(screen.term.vi_mode_cursor.point.line, Line(0));
    }
}

/// The cell before a wide sign without room is empty, and has no sign of the line above.
#[test]
fn an_empty_cell_before_a_wide_sign_copies_nothing() {
    for line in 0..2 {
        let mut screen = after(format!("{}{}日", "X\r\n".repeat(line), "a".repeat(19)));
        let place = Place { line, column: 19 };
        for unit in [Unit::Sign, Unit::Columns] {
            screen.select(unit, place, false);
            screen.select_to(place, true);
            assert_eq!(screen.selected(), None);
        }
    }
}

/// From one half of the last column to the other half of it in another line.
#[test]
fn columns_behind_the_last_one_copy_nothing() {
    let mut screen = after("X\r\n".repeat(3));
    let last = |line| Place { line, column: 19 };
    screen.select(Unit::Columns, last(1), false);
    screen.select_to(last(0), true);
    let _seen = screen.frame();
    assert_eq!(screen.selected(), None);
}

/// A program can ask to wait, open another screen and never say that it is done.
#[test]
fn the_keyboard_goes_on_when_nobody_ends_the_wait() {
    let mut screen = after("line\r\n".repeat(300));
    screen.mark(true);
    screen.mark_to(Motion::Top, false);
    screen.feed(b"\x1b[?2026h\x1b[?1049h");
    screen.wait_no_longer();
    assert!(screen.frame().is_marking);
    assert_eq!(screen.term.vi_mode_cursor.point.line, Line(0));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    /// Whatever a program writes, and whatever size the window has, the app goes on. The lines above
    /// can go while somebody selects in them.
    #[test]
    fn no_bytes_end_the_app(
        first in stream(),
        second in stream(),
        columns in 0_u16..60,
        height in 0_u16..20,
        scroll in -30..30,
        text in "\\PC{0,4}|日|a|👍",
        lines in 0_usize..100,
        gone in 0..3,
        unit in prop::sample::select(vec![Unit::Sign, Unit::Word, Unit::Line, Unit::Columns]),
        from in 0_usize..70,
        to in 0_usize..20,
    ) {
        let mut screen = Screen::new(size(columns, height), for_tests());
        screen.feed(&first);
        screen.feed(&b"\r\n".repeat(lines));
        screen.scroll(scroll);
        screen.select(unit, Place { line: 3, column: from }, to % 2 == 0);
        screen.select_to(Place { line: to, column: 900 }, from % 2 == 0);
        let _seen = screen.frame();
        let _text = screen.selected();
        screen.resize(size(height, columns));
        screen.search(&text);
        screen.feed(&second);
        screen.search_further(true);
        screen.mark(true);
        screen.mark_to(Motion::Top, true);
        match gone {
            0 => screen.feed(b"\x1b[?1049h"),
            1 => screen.forget_the_lines_above(),
            _ => {}
        }
        let _seen = screen.frame();
        screen.mark_to(Motion::PageUp, true);
        screen.mark_to(Motion::Down, true);
        let _text = screen.selected();
        screen.select_all();
        let _text = screen.selected();
        screen.mark_to(Motion::Right, false);
        screen.mark_to(Motion::WordLeft, true);
        screen.wait_no_longer();
        prop_assert!(screen.term.grid().display_offset() <= screen.term.history_size());
        prop_assert!(is_whole(&screen), "a wide sign lost a half");
        let frame = screen.frame();
        let _links = frame.addresses();
        let after = Screen::new(size(height, columns), for_tests()).frame();
        prop_assert_eq!(frame.rows.len(), after.rows.len());
        // Every answer is a sequence of numbers and fixed letters.
        let answers = answer(&screen);
        let fixed = |sign: char| {
            sign.is_ascii_digit() || "\x1b\x07\\[]?>;:/$ynRctugbrabcdef".contains(sign)
        };
        prop_assert!(answers.chars().all(fixed), "{answers:?}");
    }
}
