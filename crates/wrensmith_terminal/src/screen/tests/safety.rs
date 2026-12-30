// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::mem::size_of;

use alacritty_terminal::term::cell::Cell;
use proptest::prelude::*;

use super::{after, answer, lines, size};
use crate::look::for_tests;
use crate::screen::{Motion, Place, Screen, Unit};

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
    let begun = std::time::Instant::now();
    let mut screen = after(format!("a{}", "\x1b[65535b".repeat(2_000)));
    assert!(begun.elapsed() < std::time::Duration::from_secs(1));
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
fn stream() -> impl Strategy<Value = Vec<u8>> {
    let part = prop_oneof![
        any::<Vec<u8>>(),
        "\\PC{0,8}".prop_map(String::into_bytes),
        "\x1b\\[[?<>=]?[0-9;:]{0,12}[ $]?[@-~]".prop_map(String::into_bytes),
        "\x1b\\][0-9]{1,3};[ -~]{0,20}(\x07|\x1b\\\\)".prop_map(String::into_bytes),
        "\x1b[ -~]".prop_map(String::into_bytes),
        "[\r\n\t\x08]{1,3}".prop_map(String::into_bytes),
        "(日|👍|\u{301}|\u{200d}|█){1,5}".prop_map(String::into_bytes),
    ];
    prop::collection::vec(part, 0..60).prop_map(|parts| parts.concat())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    /// Whatever a program writes, and whatever size the window has, the app goes on.
    #[test]
    fn no_bytes_end_the_app(
        first in stream(),
        second in stream(),
        columns in 0_u16..60,
        height in 0_u16..20,
        scroll in -30..30,
        text in "\\PC{0,4}",
    ) {
        let mut screen = Screen::new(size(columns, height), for_tests());
        screen.feed(&first);
        screen.scroll(scroll);
        screen.select(Unit::Word, Place { line: 3, column: 9 }, true);
        screen.select_to(Place { line: 300, column: 900 }, false);
        let _seen = screen.frame();
        screen.resize(size(height, columns));
        screen.search(&text);
        screen.feed(&second);
        screen.search_further(true);
        screen.mark(true);
        screen.mark_to(Motion::PageUp, true);
        screen.mark_to(Motion::Down, true);
        let _text = screen.selected();
        screen.wait_no_longer();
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
