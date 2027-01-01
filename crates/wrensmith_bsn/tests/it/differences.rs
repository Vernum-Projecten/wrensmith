// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Where our reader and the merged one of Bevy differ.
//!
//! A test here that fails after a new copy of Bevy's reader says that Bevy changed. Then the
//! difference can go.

use wrensmith_bsn::NotYet::{self, *};
use wrensmith_bsn::{Limits, MistakeKind, not_yet, read};

use crate::judge::{bevy_reads, compare};

/// We read these, and Bevy does not yet.
const ONLY_OURS: &[(&str, NotYet)] = &[
    ("A // why", Comment),
    ("/* why */ A", Comment),
    ("\u{feff}A", ByteOrderMark),
    ("@village::House { size: 3 }", Template),
    ("@\"base.bsn\"", Template),
    ("~Image(\"a.png\")", TemplateValue),
    ("A { @size: 3 }", Property),
    ("Mesh<Cube>", Generics),
    ("Mesh::<Cube>", Generics),
    ("Link(#Door)", Reference),
    ("A((1, 2))", Tuple),
    ("A(0..3)", Range),
    ("A(0..=3)", Range),
    ("A('a')", Letter),
    ("A(::b::C)", ValueFromRoot),
    ("A(1_000)", RustNumber),
    ("A(1.0f32)", RustNumber),
    ("#Tür", UnicodeName),
    ("A -- B", SeveralThings),
    // https://github.com/bevyengine/bevy/pull/27278
    ("A(-1.5)", NegativeNumber),
    ("A(1e5)", Exponent),
    ("A { true_north: 1 }", NameLikeBool),
    // https://github.com/bevyengine/bevy/pull/27279
    ("A(\"\\x4é\")", HexEscape),
];

#[test]
fn what_only_we_read_is_named() {
    for (text, what) in ONLY_OURS {
        let found = not_yet(text, Limits::default()).unwrap();
        assert_eq!(found.keys().collect::<Vec<_>>(), [what], "{text}");
        assert_eq!(bevy_reads(text), None, "Bevy reads {text} now");
    }
}

/// The macro takes these out of a text as Rust does, and a file with them says something else.
#[test]
fn an_escape_of_rust_alone_is_named() {
    for text in [
        r#"A("\u{e9}")"#,
        r#"A("\'")"#,
        "A(\"one \\\n     two\")",
        "A(\"one \\\r\n     two\")",
    ] {
        let found = not_yet(text, Limits::default()).unwrap();
        assert_eq!(found.keys().collect::<Vec<_>>(), [&RustEscape], "{text}");
        compare(text).unwrap();
        assert!(bevy_reads(text).is_some(), "Bevy refuses {text} now");
    }
    // Rust and the file reader agree about these, and Rust refuses the last two.
    for text in [r#"A("\n \" \\ \x41 \\u{e9}")"#, r#"A("\u \q")"#] {
        let found = not_yet(text, Limits::default()).unwrap();
        assert_eq!(found.len(), 0, "{text}");
    }
}

/// The merged reader makes this endless. #27278 refuses it, and so do we.
#[test]
fn only_bevy_reads_a_number_that_is_too_large() {
    let text = "A(1.0e999)";
    assert!(bevy_reads(text).is_some());
    assert_eq!(read(text).unwrap_err().kind, MistakeKind::NumberTooLarge);
}

/// The merged reader stops without a word at these. #27280 refuses them, and so do we.
#[test]
fn what_is_left_over_is_a_mistake() {
    for (text, kind) in [
        ("A\n] B", MistakeKind::WrongSign),
        ("A }", MistakeKind::WrongSign),
        ("A\n$ B", MistakeKind::UnknownSign),
    ] {
        assert_eq!(bevy_reads(text), None, "{text}");
        assert_eq!(read(text).unwrap_err().kind, kind, "{text}");
    }
}

/// Jackdaw writes these. Neither the macro nor the merged reader has them.
#[test]
fn forms_that_bevy_does_not_have_are_refused() {
    for (text, kind) in [
        ("#\"Main Camera\"", MistakeKind::QuotedName),
        ("A { all: [1, 2] }", MistakeKind::ListOfValues),
        ("A { all: map[(1, 2)] }", MistakeKind::WrongSign),
        ("A { 0: 1 }", MistakeKind::WrongSign),
        ("A(-inf)", MistakeKind::WrongSign),
    ] {
        assert_eq!(bevy_reads(text), None, "{text}");
        assert_eq!(read(text).unwrap_err().kind, kind, "{text}");
    }
}

#[test]
fn what_bevy_lacks_has_its_line_and_number() {
    let found = not_yet("A\n// one\nB(-1) // two", Limits::default()).unwrap();
    let comments = found.get(&Comment).unwrap();
    assert_eq!((comments.line, comments.times), (2, 2));
    assert_eq!(found.get(&NegativeNumber).unwrap().line, 3);
}
