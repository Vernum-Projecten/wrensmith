// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Writes the list of parts as code for `prove`, with each line that a person gets for `main` of a game.
//!
//! So a line that does not build stops `prove`, and the compiler says which one it is.

use std::fmt::Write as _;
use std::path::Path;
use std::{env, fs};

fn main() {
    let list = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/bevy/parts.toml");
    println!("cargo::rerun-if-changed={}", list.display());
    println!("cargo::rerun-if-changed=build.rs");
    let text = fs::read_to_string(&list).expect("our list");
    let list: toml::Table = toml::from_str(&text).expect("our list");
    let table = |name: &str| list.get(name).and_then(toml::Value::as_table);
    let computers = table("computer").expect("the computers");
    let mut out = String::from("pub static PARTS: &[Tried] = &[\n");
    for (ty, part) in table("part").expect("the parts") {
        let word = |name: &str| part.get(name).and_then(toml::Value::as_str);
        let words = |of: &toml::Value, name: &str| -> Vec<String> {
            let words = of.get(name).and_then(toml::Value::as_array);
            let words = words.into_iter().flatten().filter_map(toml::Value::as_str);
            words.map(str::to_owned).collect()
        };
        let computer = word("runs_on").and_then(|word| computers.get(word));
        let needed = computer.map(|it| {
            let [abilities, ways, makers] =
                ["abilities", "ways", "makers"].map(|it2| words(it, it2));
            format!("Needed {{ abilities: &{abilities:?}, ways: &{ways:?}, makers: &{makers:?} }}")
        });
        let needed = needed.map_or("None".to_owned(), |it| format!("Some({it})"));
        writeln!(
            out,
            "Tried {{ ty: {ty:?}, group: {:?}, place: {:?}, read: {:?}, before: {:?}, alone: {:?}, camera: &{:?}, needed: {needed}, code: |app: &mut App| {{",
            word("group").unwrap_or_default(),
            word("use").unwrap_or_default(),
            word("read").unwrap_or("listed"),
            word("before"),
            word("alone"),
            words(part, "camera"),
        )
        .expect("a text");
        for line in words(part, "code") {
            writeln!(out, "    {line}").expect("a text");
        }
        writeln!(
            out,
            "    let _ = app; }}, has_code: {} }},",
            part.get("code").is_some()
        )
        .expect("a text");
    }
    out.push_str("];\n");
    let folder = env::var_os("OUT_DIR").expect("Cargo says where");
    fs::write(Path::new(&folder).join("parts.rs"), out).expect("a place for the code");
}
