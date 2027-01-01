// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Writes the list of parts as code for `prove`, with each line that a person gets for `main` of a game, and with
//! what `prove.toml` says about it.
//!
//! So a line that does not build stops `prove`, and the compiler says which one it is.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::{env, fs};

use toml::{Table, Value};

/// What our list calls each thing that a camera can have.
const CAMERA: [(&str, &str); 2] = [
    ("no-smooth-edges", "Smooth edges"),
    ("depth", "Depth for effects"),
];

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let list = read(here.join("../../data/bevy/parts.toml"));
    let ours = read(here.join("prove.toml"));
    let (parts, computers) = (table(&list, "part"), table(&list, "computer"));
    let ours = table(&ours, "part");
    for ty in ours.keys() {
        assert!(
            parts.contains_key(ty),
            "prove.toml has a part that is not in our list: {ty}"
        );
    }
    let nothing = Table::new();
    let mut out = String::from("pub static PARTS: &[Tried] = &[\n");
    for (ty, part) in parts {
        let part = part.as_table().expect("a part");
        let known = ours
            .get(ty)
            .map_or(&nothing, |it| it.as_table().expect("a part"));
        hold_together(ty, part, known);
        let computer = word(part, "runs_on").and_then(|word| computers.get(word));
        let needed = computer.and_then(Value::as_table).map(|it| {
            let [abilities, ways, makers] =
                ["abilities", "ways", "makers"].map(|name| words(it, name));
            format!("Needed {{ abilities: &{abilities:?}, ways: &{ways:?}, makers: &{makers:?} }}")
        });
        let place = word(part, "use").expect("where a person meets it");
        let kind = if place == "scene" {
            "resource"
        } else {
            "component"
        };
        let value = word(known, "value")
            .map(|code| format!("|world: &mut World| {{ let _ = &world; {kind}({code}) }}"));
        writeln!(
            out,
            "Tried {{ ty: {ty:?}, group: {:?}, place: {place:?}, untried: {:?}, camera: &{:?}, \
             on: {:?}, without: {:?}, expected: Expected {{ alone: {:?}, says: {:?} }}, needed: {}, value: {}, has_code: {}, \
             code: |app: &mut App| {{",
            word(part, "group").expect("a group"),
            word(known, "untried"),
            words(known, "camera"),
            word(known, "place"),
            word(known, "without"),
            word(known, "alone"),
            word(known, "says"),
            option(needed),
            option(value),
            part.contains_key("code"),
        )
        .expect("a text");
        for line in words(part, "code") {
            writeln!(out, "    {line}").expect("a text");
        }
        out.push_str("    let _ = app; } },\n");
    }
    out.push_str("];\n");
    let folder = env::var_os("OUT_DIR").expect("Cargo says where");
    fs::write(Path::new(&folder).join("parts.rs"), out).expect("a place for the code");
}

/// Stops when `prove` could not know whether `before` is true.
fn hold_together(ty: &str, part: &Table, known: &Table) {
    const WORDS: [&str; 8] = [
        "value", "place", "camera", "without", "silent", "says", "alone", "untried",
    ];
    let odd = known.keys().find(|word| !WORDS.contains(&word.as_str()));
    assert!(odd.is_none(), "prove.toml has {odd:?}: {ty}");
    let has = |word: &str| known.contains_key(word);
    let before = word(part, "before");
    let tells = has("without") || has("silent");
    match before {
        None => assert!(
            !tells && !has("camera") && !has("place"),
            "it has no `before`: {ty}"
        ),
        Some(_) => assert!(
            tells || has("untried"),
            "say in prove.toml with `without` what goes wrong without `before`, or with `silent` why nobody sees it: {ty}"
        ),
    }
    assert!(
        !(has("without") && has("silent")),
        "`without` and `silent` do not go together: {ty}"
    );
    let is_shown = has("camera") || has("place") || has("untried");
    assert!(
        !has("without") || is_shown,
        "say with `camera`, `place` or `untried` how it works with `before`: {ty}"
    );
    for need in words(known, "camera") {
        let (_, name) = CAMERA
            .iter()
            .find(|(word, _)| *word == need)
            .expect("a word for the camera");
        assert!(
            before.is_some_and(|it| it.contains(name)),
            "`before` does not name {name:?}: {ty}"
        );
    }
}

fn read(file: PathBuf) -> Table {
    println!("cargo::rerun-if-changed={}", file.display());
    let text = fs::read_to_string(&file).expect("a file of ours");
    toml::from_str(&text).expect("a file of ours")
}

fn table<'a>(of: &'a Table, name: &str) -> &'a Table {
    of.get(name).and_then(Value::as_table).expect("a table")
}

fn word<'a>(of: &'a Table, name: &str) -> Option<&'a str> {
    of.get(name).and_then(Value::as_str)
}

fn words(of: &Table, name: &str) -> Vec<String> {
    let words = of.get(name).and_then(Value::as_array);
    let words = words.into_iter().flatten().filter_map(Value::as_str);
    words.map(str::to_owned).collect()
}

fn option(code: Option<String>) -> String {
    code.map_or("None".to_owned(), |code| format!("Some({code})"))
}
