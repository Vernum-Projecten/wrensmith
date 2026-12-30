// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Random texts that look like scenes, and texts that nearly do.

use proptest::prelude::*;

/// Signs and words in any order. Most of these texts are broken.
pub(crate) fn any_signs() -> impl Strategy<Value = String> {
    let piece = prop::sample::select(vec![
        "#",
        "#Door",
        ":",
        "::",
        "@",
        "~",
        "--",
        "-",
        "[",
        "]",
        "{",
        "}",
        "(",
        ")",
        "<",
        ">",
        ",",
        ";",
        ".",
        "..",
        "..=",
        "|",
        "!",
        "=",
        "$",
        "A",
        "b::C",
        "Children",
        "x:",
        "x",
        "true",
        "false",
        "truest",
        "1",
        "-1",
        "+1",
        "0x1F",
        "0x",
        "1.5",
        "-.5",
        "1.",
        "1.0e999",
        "1e5",
        "1.5E-3",
        "1_0",
        "2u8",
        "'a'",
        "'",
        "\"a\"",
        "\"",
        "\"\\\"\"",
        "\"\\x41\"",
        "\"\\x4é\"",
        "\"a.bsn\"",
        "// c\n",
        "/* c */",
        "/*",
        "é",
        "\u{feff}",
        " ",
        "\n",
        "\t",
        "\r\n",
        "",
    ]);
    prop::collection::vec(piece, 0..40).prop_map(|pieces| pieces.concat())
}

/// Scenes that Bevy reads, and now and then something that it does not.
pub(crate) fn scene() -> impl Strategy<Value = String> {
    thing(3)
}

fn word() -> impl Strategy<Value = String> {
    prop_oneof![
        8 => "[A-Z][a-z]{0,4}",
        2 => "[a-z_]{1,3}::[A-Z][a-z]{0,3}",
        1 => Just("::a::B".to_owned()),
        1 => Just("Handle<Image>".to_owned()),
        1 => Just("Falsework".to_owned()),
    ]
}

fn space() -> impl Strategy<Value = &'static str> {
    prop_oneof![
        8 => Just(" "),
        4 => Just("\n  "),
        1 => Just("\r\n\t"),
        1 => Just(" // why\n"),
        1 => Just("/* a /* b */ */"),
    ]
}

fn value(depth: u32) -> BoxedStrategy<String> {
    let simple = prop_oneof![
        any::<i64>().prop_map(|number| number.to_string()),
        (0_u32..99).prop_map(|number| number.to_string()),
        (0.0_f64..99.0).prop_map(|number| format!("{number:?}")),
        Just("true".to_owned()),
        "\"[a-z \n]{0,3}\"",
        Just(r#""a \" // \\""#.to_owned()),
        Just("#Door".to_owned()),
        Just("0..3".to_owned()),
        word(),
    ];
    if depth == 0 {
        return simple.boxed();
    }
    let tuple = prop::collection::vec(value(depth - 1), 0..3);
    let tuple = tuple.prop_map(|values| format!("({})", values.join(", ")));
    prop_oneof![6 => simple, 4 => kind(depth - 1), 1 => tuple].boxed()
}

fn fields(depth: u32) -> BoxedStrategy<String> {
    let end = prop_oneof![Just(""), Just(",")];
    let name = prop_oneof![9 => "[a-z]{1,2}", 1 => "@[a-z]{1,2}"];
    let named = prop::collection::vec((name, space(), value(depth)), 0..3);
    let named = (named, end.clone()).prop_map(|(values, end)| {
        let values: Vec<String> = values
            .iter()
            .map(|(name, space, value)| format!("{space}{name}:{space}{value}"))
            .collect();
        let end = if values.is_empty() { "" } else { end };
        format!("{{{}{end}\n}}", values.join(","))
    });
    let listed = prop::collection::vec(value(depth), 0..3);
    let listed = (listed, end).prop_map(|(values, end)| {
        let end = if values.is_empty() { "" } else { end };
        format!("({}{end})", values.join(", "))
    });
    prop_oneof![named, listed, Just(String::new())].boxed()
}

fn kind(depth: u32) -> impl Strategy<Value = String> {
    (word(), fields(depth)).prop_map(|(word, fields)| format!("{word}{fields}"))
}

fn thing(depth: u32) -> BoxedStrategy<String> {
    let part = prop_oneof![
        3 => kind(2),
        1 => "#[A-Z][a-z]{0,3}",
        1 => "#Door[2-3]?",
        1 => Just(":\"base.bsn\"".to_owned()),
        1 => kind(1).prop_map(|kind| format!("@{kind}")),
    ];
    let part = if depth == 0 {
        part.boxed()
    } else {
        let list = (
            word(),
            prop::collection::vec(thing(depth - 1), 0..3),
            space(),
        );
        let list = list.prop_map(|(word, things, space)| {
            format!(
                "{word}{space}[{}]",
                things.join(&format!("{space}--{space}"))
            )
        });
        prop_oneof![3 => part, 1 => list].boxed()
    };
    prop::collection::vec((space(), part), 0..5)
        .prop_map(|parts| {
            // Behind a type without values, `::b` would belong to that type.
            let name = |part: &str| if part.starts_with("::") { "#R " } else { "" };
            let parts: Vec<String> = parts
                .iter()
                .map(|(space, part)| format!("{space}{}{part} ", name(part)))
                .collect();
            parts.concat()
        })
        .boxed()
}
