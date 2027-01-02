// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::super::sample::{self, HOUSE, PLACE, SHOWN};
use super::*;

fn all() -> Content {
    let (thing, values) = sample::thing(1);
    content(&thing, Some(&values), &sample::types())
}

fn row<'c>(content: &'c Content, kind: &str, way: &str) -> &'c Row {
    let part = content.parts.iter().find(|part| part.kind == kind);
    let part = part.unwrap_or_else(|| panic!("{kind}"));
    let mut rows = part.rows.iter().chain(&part.more);
    rows.find(|row| row.way == way)
        .unwrap_or_else(|| panic!("{way}"))
}

#[test]
fn the_place_is_first_and_what_others_show_is_left_out() {
    let content = all();
    assert_eq!(content.name, "Inn");
    let titles: Vec<_> = content
        .parts
        .iter()
        .map(|part| part.title.as_str())
        .collect();
    assert_eq!(
        titles,
        ["Transform", "House", "Mesh and material", "Shown", "Gone"]
    );
    let place = &content.parts[0];
    let labels: Vec<_> = place.rows.iter().map(|row| row.label.as_str()).collect();
    assert_eq!(labels, ["Position", "Rotation", "Scale"]);
    assert_eq!(content.parts[4].note, Some(Note::UnknownType));
}

#[test]
fn each_kind_of_value_has_its_field() {
    let content = all();
    let field = |way| &row(&content, HOUSE, way).field;
    let Field::Number(rooms) = field("rooms") else {
        panic!("no number");
    };
    assert_eq!(rooms.number, Number::Whole);
    let limits = [&rooms.limits.least, &rooms.limits.most];
    let limits = limits.map(|limit| limit.as_ref().unwrap().as_str());
    assert_eq!(limits, ["1", "255"], "of the game, and of the type");
    assert!(matches!(field("height"), Field::Number(one) if one.text == "2.5"));
    assert_eq!(field("is_open"), &Field::Switch(false));
    assert_eq!(field("sign"), &Field::Text("Inn".to_owned()));
    assert!(matches!(field("paint"), Field::Colour(_)));
    assert!(matches!(field("roof"), Field::Choice { now, .. } if now == "Flat"));
    let list = Field::Locked {
        shown: Shown::Many(3),
        why: Why::List,
    };
    assert_eq!(field("floors"), &list);
    let Field::Numbers(moved) = &row(&content, PLACE, "translation").field else {
        panic!("no numbers");
    };
    let moved: Vec<_> = moved.iter().map(|(_, one)| one.text.as_str()).collect();
    assert_eq!(moved, ["2.0", "-4.371139e-8", "0.0"]);
    let turned = &row(&content, PLACE, "rotation");
    assert!(matches!(turned.field, Field::Turn(_)));
    assert_eq!(turned.unit.as_deref(), Some("deg"));
    // A part that is a choice has no way inside it.
    assert!(matches!(
        row(&content, SHOWN, "").field,
        Field::Choice { .. }
    ));
}

#[test]
fn only_what_the_file_changes_goes_back() {
    let content = all();
    assert!(row(&content, HOUSE, "rooms").is_changed);
    assert!(row(&content, PLACE, "translation").is_changed);
    // The file says it, and it is what the type starts with.
    assert!(!row(&content, HOUSE, "height").is_changed);
    assert!(!row(&content, PLACE, "scale").is_changed);
}

#[test]
fn without_an_engine_the_file_speaks() {
    let (thing, _) = sample::thing(1);
    let content = content(&thing, None, &Types::new());
    let titles: Vec<_> = content
        .parts
        .iter()
        .map(|part| part.title.as_str())
        .collect();
    assert_eq!(titles, ["House", "Transform", "Mesh", "Material", "Gone"]);
    for part in &content.parts {
        let [row] = &part.rows[..] else {
            panic!("{part:?}");
        };
        assert!(matches!(
            row.field,
            Field::Locked {
                why: Why::NoEngine,
                ..
            }
        ));
    }
}

/// What the program gave a thing is not in the file, and an edit would put it there.
#[test]
fn what_the_game_made_is_only_read() {
    let (thing, mut values) = sample::thing(1);
    values.parts[0].from = PartFrom::Program;
    let content = content(&thing, Some(&values), &sample::types());
    let part = content.parts.iter().find(|part| part.kind == HOUSE);
    for row in &part.unwrap().rows {
        assert!(matches!(row.field, Field::Locked { .. }), "{row:?}");
    }
}

#[test]
fn types_are_asked_for_once() {
    let (_, values) = sample::thing(1);
    let names = |types: &Types| wanted(&values, types).len();
    assert_eq!(names(&Types::new()), 5, "the name has its own field");
    assert_eq!(names(&sample::types()), 0);
}

#[test]
fn only_a_simple_shape_has_a_colour_below_its_mesh() {
    let (thing, mut values) = sample::thing(1);
    let colour_row = |values: &ThingValues| {
        let content = content(&thing, Some(values), &sample::types());
        let mut parts = content.parts.into_iter();
        let mut part = parts
            .find(|part| part.title == "Mesh and material")
            .unwrap();
        assert_eq!(
            [&*part.rows[0].label, &part.rows[1].part],
            ["Mesh", sample::MATERIAL]
        );
        part.rows.remove(1)
    };
    let row = colour_row(&values);
    assert_eq!(row.label, "Colour");
    assert!(matches!(row.field, Field::Colour(_)), "{row:?}");
    let at = values
        .parts
        .iter()
        .position(|part| part.name.as_str() == sample::MATERIAL);
    values.parts[at.unwrap()].value = sample::file("models/fox.glb#Material0/std");
    let row = colour_row(&values);
    assert_eq!(row.label, "Material");
    let why = match row.field {
        Field::Locked { why, .. } => Some(why),
        _ => None,
    };
    assert_eq!(why, Some(Why::Material));
}

/// The file has metres, and Bevy keeps the colour of the ground as three numbers.
#[test]
fn a_sky_has_words_and_units_for_people() {
    const SKY: &str = "bevy_light::atmosphere::Atmosphere";
    let field = |name: &str, of: &str| FieldInfo {
        name: Some(name.into()),
        of: of.into(),
        limits: ValueLimits::default(),
        help: None,
    };
    let fields = vec![
        field("medium", AIR),
        field("inner_radius", "f32"),
        field("ground_albedo", "glam::Vec3"),
    ];
    let mut types = sample::types();
    for (name, kind) in [
        (SKY, ValueKind::Fields { fields }),
        (AIR, ValueKind::File { of: None }),
    ] {
        let info = TypeInfo {
            name: name.into(),
            kind,
            start: None,
            help: None,
        };
        types.insert(name.to_owned(), info);
    }
    let number = |text: &str| ValueNow::One(text.into());
    let sky = ValueNow::Fields(vec![
        number("\"\""),
        number("6360000.0"),
        ValueNow::Fields(["0.3"; 3].map(number).to_vec()),
    ]);
    let (thing, mut values) = sample::thing(1);
    values.parts = vec![PartNow {
        name: SKY.into(),
        from: PartFrom::File,
        value: sky,
    }];
    let content = content(&thing, Some(&values), &types);
    let air = row(&content, SKY, "medium");
    let of_earth = Field::Locked {
        shown: Shown::Words("Of the earth".to_owned()),
        why: Why::Air,
    };
    assert_eq!((air.label.as_str(), &air.field), ("Air", &of_earth));
    let planet = row(&content, SKY, "inner_radius");
    assert_eq!(
        (planet.label.as_str(), planet.unit.as_deref()),
        ("Planet", Some("km"))
    );
    let Field::Numbers(ground) = &row(&content, SKY, "ground_albedo").field else {
        panic!("no numbers");
    };
    let letters: Vec<_> = ground.iter().map(|(letter, _)| letter.as_str()).collect();
    assert_eq!(letters, ["r", "g", "b"]);
}
