// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Files that are broken, or that ask for too much.

use proptest::prelude::*;
use wrensmith_bsn::{Limits, MistakeKind, read, read_into, read_part, read_value};

use crate::soup;

fn refused(text: &str) -> (MistakeKind, usize) {
    let mistake = read(text).unwrap_err();
    (mistake.kind, mistake.line)
}

#[test]
fn a_mistake_has_its_line() {
    assert_eq!(
        refused("#A\nB {\n  x: 1 y: 2\n}"),
        (MistakeKind::WrongSign, 3)
    );
    assert_eq!(refused("A [\n B\n"), (MistakeKind::EndsTooEarly, 2));
    assert_eq!(refused("A\n\"b"), (MistakeKind::OpenQuote, 2));
    let mistake = read("A {\n  x: 1,\n  y: $\n}").unwrap_err();
    assert_eq!(
        mistake.to_string(),
        "line 3, column 6: this letter does not belong in a scene (`$`)"
    );
}

#[test]
fn a_sign_in_a_message_cannot_mislead() {
    let text = "A(\u{202e})";
    assert!(read(text).unwrap_err().to_string().contains(r"\u{202e}"));
}

/// Each bracket takes a part of the stack, so this also shows that the limit is low enough.
#[test]
fn brackets_have_a_limit() {
    for (open, close) in [("A(", ")"), ("A{x:", "}"), ("A[B ", "]"), ("A<", ">")] {
        let nested = |depth: usize| format!("\n{}B{}", open.repeat(depth), close.repeat(depth));
        assert!(read(&nested(256)).is_ok(), "{open}");
        assert_eq!(refused(&nested(257)), (MistakeKind::TooDeep, 2), "{open}");
        assert_eq!(
            refused(&nested(100_000)),
            (MistakeKind::TooDeep, 2),
            "{open}"
        );
    }
}

#[test]
fn things_and_bytes_have_a_limit() {
    let limits = Limits {
        parts: 4,
        ..Limits::default()
    };
    let read = |text| read_into(text, limits, &mut Nothing).map_err(|mistake| mistake.kind);
    assert_eq!(read("A B C"), Ok(()));
    assert_eq!(read("A B C D"), Err(MistakeKind::TooMany));
    assert_eq!(read("-- -- -- --"), Ok(()));
    assert_eq!(read("-- -- -- -- --"), Err(MistakeKind::TooMany));
    let limits = Limits {
        bytes: 3,
        ..Limits::default()
    };
    let mistake = read_into("A\nBC", limits, &mut Nothing).unwrap_err();
    assert_eq!(mistake.kind, MistakeKind::TooLarge);
}

/// A value takes more memory than its text, so one long list would ask for a lot.
#[test]
fn the_values_of_a_part_have_a_limit() {
    let limits = Limits {
        values: 4,
        ..Limits::default()
    };
    let read = |text| read_into(text, limits, &mut Nothing).map_err(|mistake| mistake.kind);
    for text in [
        "A(1, 2, 3, 4)",
        "A { b: B(1), c: (2) }",
        "A(1..2, 3..4)",
        "A(1, 2, 3) B(1, 2, 3)",
    ] {
        assert_eq!(read(text), Ok(()), "{text}");
    }
    for text in [
        "A(1, 2, 3, 4, 5)",
        "A { b: B(1), c: (2), d: 1 }",
        "A(1..2, 3..4, 5)",
    ] {
        assert_eq!(read(text), Err(MistakeKind::TooManyValues), "{text}");
        let part = read_part(text, limits).map(drop);
        assert_eq!(part.unwrap_err().kind, MistakeKind::TooManyValues, "{text}");
    }
}

struct Nothing;

impl wrensmith_bsn::Sink<'_> for Nothing {}

#[test]
fn one_part_and_one_value_are_one() {
    let limits = Limits::default();
    assert_eq!(
        read_part(" A { x: 1 } ", limits).unwrap().text,
        "A { x: 1 }"
    );
    assert_eq!(read_value("Vec3(1)", limits).unwrap().text, "Vec3(1)");
    let kind = |text| read_part(text, limits).unwrap_err().kind;
    assert_eq!(kind("A B"), MistakeKind::MoreThanOne);
    assert_eq!(kind("Children [ A ]"), MistakeKind::WrongSign);
    assert_eq!(kind(""), MistakeKind::EndsTooEarly);
    let kind = |text| read_value(text, limits).unwrap_err().kind;
    assert_eq!(kind("1, y: 2"), MistakeKind::MoreThanOne);
    assert_eq!(kind("1 }"), MistakeKind::MoreThanOne);
}

proptest! {
    #[test]
    fn any_text_gets_an_answer(text: String) {
        drop(read(&text));
    }

    /// A scene with a piece cut out, doubled or moved.
    #[test]
    fn a_damaged_scene_gets_an_answer(
        text in soup::scene(),
        from: prop::sample::Index,
        to: prop::sample::Index,
        at: prop::sample::Index,
    ) {
        let mut letters: Vec<char> = text.chars().collect();
        if !letters.is_empty() {
            let (from, to) = (from.index(letters.len()), to.index(letters.len()));
            let cut: Vec<char> = letters.drain(from.min(to)..from.max(to)).collect();
            let at = at.index(letters.len() + 1);
            letters.splice(at..at, cut);
        }
        let text: String = letters.into_iter().collect();
        if let Err(mistake) = read(&text) {
            prop_assert!(mistake.line <= text.matches('\n').count() + 1);
        }
    }
}
