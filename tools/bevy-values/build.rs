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
    let places = table(&ours, "places");
    let things = table(&list, "thing");
    let all = places.values().filter_map(Value::as_array).flatten();
    let untried = ["not_tried", "only_with_rays"]
        .iter()
        .filter_map(|name| ours.get(*name)?.as_array());
    let all = all.chain(untried.flatten());
    for ty in all.filter_map(Value::as_str) {
        assert!(
            parts.contains_key(ty),
            "prove.toml names a part that is not in our list: {ty}"
        );
    }
    let known_parts = table(&ours, "part");
    for ty in known_parts.keys() {
        assert!(
            parts.contains_key(ty),
            "prove.toml has a part that is not in our list: {ty}"
        );
    }
    let nothing = Table::new();
    let mut out = String::from("pub static PARTS: &[Tried] = &[\n");
    for (ty, part) in parts {
        let part = part.as_table().expect("a part");
        let known = known_parts
            .get(ty)
            .map_or(&nothing, |it| it.as_table().expect("a part"));
        hold_together(ty, part, known);
        let computer = word(part, "runs_on").and_then(|word| computers.get(word));
        let needed = computer.and_then(Value::as_table).map(what_it_needs);
        let used = word(part, "use").expect("where a person meets it");
        let kind = if used == "scene" {
            "resource"
        } else {
            "component"
        };
        let value = word(known, "value").map(str::to_owned);
        let value = value.or_else(|| value_of_the_list(ty, part, known));
        let made = |code: String| {
            // Such a line says itself what it makes.
            let code = if code.starts_with("changed") {
                code
            } else {
                format!("{kind}({code})")
            };
            format!("|world: &mut World| {{ let _ = &world; {code} }}")
        };
        let on = places.iter().filter(|(_, them)| {
            let them = them.as_array().expect("a list of parts");
            them.iter().any(|it| it.as_str() == Some(ty))
        });
        let on: Vec<&String> = on.map(|(place, _)| place).collect();
        let needs_a_place = used != "scene" && (used == "add" || part.contains_key("code"));
        assert!(
            on.len() == usize::from(needs_a_place),
            "`places` in prove.toml names {} places for {ty}",
            on.len()
        );
        writeln!(
            out,
            "Tried {{ ty: {ty:?}, used: {used:?}, on: {:?}, ready_on: {:?}, untried: {:?}, camera: &{:?}, \
             without: {:?}, beside: &[{}], read_by: {:?}, without_code: {:?}, expected: Expected {{ alone: {:?}, says: {:?} }}, \
             needed: {}, value: {}, ready_value: {}, has_code: {}, code: |app: &mut App| {{",
            on.first(),
            word(known, "ready_place"),
            word(known, "untried"),
            words(known, "camera"),
            word(known, "without"),
            beside(part, things, known),
            word(known, "read_by"),
            word(known, "without_code"),
            word(known, "alone"),
            word(known, "says"),
            option(needed),
            option(value.map(made)),
            option(word(known, "ready_value").map(|code| made(code.to_owned()))),
            part.contains_key("code"),
        )
        .expect("a text");
        for line in words(part, "code") {
            writeln!(out, "    {line}").expect("a text");
        }
        out.push_str("    let _ = app; } },\n");
    }
    out.push_str("];\n");
    let rays = computers.get("rays").and_then(Value::as_table);
    let rays = what_it_needs(rays.expect("the computers for rays"));
    writeln!(out, "const FOR_RAYS: Needed = {rays};").expect("a text");
    let not_tried = words(&ours, "not_tried");
    writeln!(out, "pub static NOT_TRIED: &[&str] = &{not_tried:?};").expect("a text");
    let with_rays = words(&ours, "only_with_rays");
    writeln!(out, "pub static ONLY_WITH_RAYS: &[&str] = &{with_rays:?};").expect("a text");
    let folder = env::var_os("OUT_DIR").expect("Cargo says where");
    fs::write(Path::new(&folder).join("parts.rs"), out).expect("a place for the code");
}

/// Writes what the thing has to have as well: a part of each list. Our list says it, and `beside` has what only the
/// system that reads the part wants.
fn beside(part: &Table, things: &Table, known: &Table) -> String {
    let thing = word(part, "on").map(|name| table(things, name));
    let lists = thing.and_then(|it| it.get("has")?.as_array());
    let lists = lists.into_iter().flatten().filter_map(Value::as_array);
    let lists = lists.map(|them| them.iter().filter_map(Value::as_str).map(short).collect());
    let own = words(known, "beside").into_iter().map(|it| vec![it]);
    let all = lists.chain(own).map(|it: Vec<String>| format!("&{it:?}"));
    all.collect::<Vec<_>>().join(", ")
}

/// Returns the last name of a part, and of each one between `<` and `>`.
fn short(ty: &str) -> String {
    let pieces = ty.split_inclusive('<');
    pieces
        .map(|it| it.rsplit("::").next().unwrap_or(it))
        .collect()
}

/// Writes what the graphics card has to have.
fn what_it_needs(computer: &Table) -> String {
    let [abilities, ways, makers] =
        ["abilities", "ways", "makers"].map(|name| words(computer, name));
    format!("Needed {{ abilities: &{abilities:?}, ways: &{ways:?}, makers: &{makers:?} }}")
}

/// Writes the part with the values that our list gives it, so that a wrong one does not build.
///
/// `path` is its name in the code, `chosen` has the values that a person gives, and `assets` names those that the
/// game keeps elsewhere.
fn value_of_the_list(ty: &str, part: &Table, known: &Table) -> Option<String> {
    let start = part.get("start")?.as_array().expect("a list of values");
    let path = word(known, "path");
    let path =
        path.unwrap_or_else(|| panic!("say in prove.toml with `path` how the code names it: {ty}"));
    let assets = words(known, "assets");
    let mut fields = Vec::new();
    for pair in start {
        let pair = pair.as_array().expect("a name and a value");
        let [name, value] = [0, 1].map(|at| pair.get(at).and_then(Value::as_str).expect("a text"));
        if assets.iter().any(|it| it == name) {
            fields.push(format!("{name}: asset(world, {value})"));
        } else {
            fields.push(format!("{name}: {value}"));
        }
    }
    let chosen = known.get("chosen").and_then(Value::as_table);
    for (name, value) in chosen.into_iter().flatten() {
        fields.push(format!("{name}: {}", value.as_str().expect("a text")));
    }
    Some(format!("{path} {{ {} }}", fields.join(", ")))
}

/// Stops when `prove` could not know whether `before` is true.
fn hold_together(ty: &str, part: &Table, known: &Table) {
    const WORDS: [&str; 15] = [
        "value",
        "ready_value",
        "path",
        "chosen",
        "assets",
        "ready_place",
        "camera",
        "without",
        "silent",
        "says",
        "alone",
        "untried",
        "read_by",
        "beside",
        "without_code",
    ];
    let odd = known.keys().find(|word| !WORDS.contains(&word.as_str()));
    assert!(odd.is_none(), "prove.toml has {odd:?}: {ty}");
    let has = |word: &str| known.contains_key(word);
    let before = word(part, "before");
    let tells = has("without") || has("silent");
    match before {
        None => assert!(
            !tells && !has("camera") && !has("ready_place"),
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
    let is_shown = has("camera") || has("ready_value") || has("ready_place") || has("untried");
    assert!(
        !has("without") || is_shown,
        "say with `camera`, `ready_place` or `untried` how it works with `before`: {ty}"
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
