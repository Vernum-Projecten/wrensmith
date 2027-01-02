// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use wrensmith_link::message::{ChoiceInfo, LeftOutPart, PartInfo};

use super::super::sample::{self, GARDEN, HOUSE, PLACE, SHOWN, SIGN, SKY, SOIL, WEATHER};
use super::*;

fn all() -> Content {
    let (thing, values) = sample::thing(1);
    content(&thing, Some(&values), &sample::types())
}

fn garden() -> Content {
    let (thing, values) = sample::garden(1);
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

/// Nobody sees in the picture that a part does nothing. A wrong word about one that works is worse.
#[test]
fn a_part_without_what_it_needs_is_marked() {
    const LINES: &str = "bevy_pbr::wireframe::Wireframe";
    let (mut thing, mut values) = sample::thing(1);
    values.parts.retain(|part| part.name.as_str() == PLACE);
    values.left_out.clear();
    thing.parts.clear();
    let mut lines = values.parts[0].clone();
    lines.name = LINES.into();
    values.parts.push(lines);
    let marked = |thing: &ThingContent, values: &ThingValues| {
        let content = content(thing, Some(values), &sample::types());
        let mut parts = content.parts.into_iter();
        parts.find_map(|part| Some((part.kind, part.belongs_on?)))
    };
    let wrong = Some((LINES.to_owned(), "a shape"));
    assert_eq!(marked(&thing, &values), wrong);
    for known in [MESH, HOUSE] {
        let mut more = values.clone();
        more.parts[0].name = known.into();
        assert_eq!(marked(&thing, &more), None, "{known} is there");
        let mut more = values.clone();
        more.left_out = vec![LeftOutPart {
            name: known.into(),
            why: WhyLeftOut::UnknownType,
        }];
        assert_eq!(marked(&thing, &more), None, "{known} is left out");
    }
    // A scene that did not load is in the file alone.
    let key = ":\"house.bsn\"";
    let mut inside = thing.clone();
    inside.parts = vec![PartInfo {
        key: key.into(),
        text: key.into(),
    }];
    assert_eq!(marked(&inside, &values), None);
}

/// The file has metres, and Bevy keeps the colour of the ground as three numbers.
#[test]
fn a_sky_has_words_and_units_for_people() {
    let (thing, mut values) = sample::thing(1);
    values.parts = sample::sky();
    let content = content(&thing, Some(&values), &sample::types());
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
    let ground = row(&content, SKY, "ground_albedo");
    let Field::Numbers(numbers) = &ground.field else {
        panic!("no numbers");
    };
    let unit = ground.unit.as_deref();
    let names = numbers
        .iter()
        .map(|(name, _)| (name.as_str(), texts::letter_of(name, unit)));
    let names: Vec<_> = names.collect();
    // The name is the way to the number in the file.
    let wanted = [("x", "R"), ("y", "G"), ("z", "B")];
    assert_eq!(
        names,
        wanted.map(|(name, letter)| (name, letter.to_owned()))
    );
}

#[test]
fn a_busy_view_leaves_what_the_file_says() {
    let (mut thing, _) = sample::thing(1);
    let before = all();
    assert_eq!(
        coming(&thing, Some(&before)),
        Content {
            misfits: Vec::new(),
            ..before.clone()
        }
    );
    let new = |text: &str, kind: &str| PartInfo {
        key: kind.into(),
        text: text.into(),
    };
    let fog = "bevy_light::volumetric::FogVolume";
    thing.parts.push(new(fog, fog));
    let titles = |content: &Content| -> Vec<String> {
        content
            .parts
            .iter()
            .map(|part| part.title.clone())
            .collect()
    };
    let now = coming(&thing, Some(&before));
    let added: Vec<_> = now
        .parts
        .iter()
        .filter(|it| it.note == Some(Note::Coming))
        .collect();
    assert_eq!(added.len(), 1);
    assert_eq!(added[0].kind, fog);
    // What only the view knows still stands behind it.
    assert_eq!(now.parts.last().unwrap().title, "Gone");
    // A step back takes it away again, and nothing else.
    thing.parts.pop();
    assert_eq!(titles(&coming(&thing, Some(&now))), titles(&before));
    let fresh = coming(&thing, None);
    assert_eq!(titles(&fresh)[0], "Transform");
    assert!(fresh.parts.iter().all(|it| it.rows.is_empty()));
}

/// A lamp gets a written place when it is moved. After a step back it still has one, and a field of it can hold text.
#[test]
fn what_leaves_the_file_waits_for_the_view() {
    let (mut thing, _) = sample::thing(1);
    let before = all();
    let place = |content: &Content| content.parts.iter().find(|it| it.kind == PLACE).cloned();
    assert!(place(&before).is_some_and(|it| it.is_in_file));
    thing.parts.retain(|it| it.key.as_str() != PLACE);
    assert_eq!(place(&coming(&thing, Some(&before))), place(&before));
}

/// What a choice brings stands below it, and a value that is missing says what it begins with.
#[test]
fn a_choice_has_its_values_below_it() {
    let content = garden();
    let garden = |way| row(&content, GARDEN, way);
    let Field::Choice { choices, now, .. } = &garden("gate").field else {
        panic!("no choice");
    };
    assert_eq!(now, "Wooden");
    let own = |name: &str, text: &str| (name.to_owned(), text.to_owned());
    let open = own("Open", "village::Gate::Open");
    let wooden = own("Wooden", "village::Gate::Wooden { width: 0.0 }");
    assert_eq!(
        choices[..],
        [open, wooden],
        "nobody can write the third one"
    );
    assert!(matches!(&garden("gate.width").field, Field::Number(one) if one.text == "1.5"));
    assert_eq!(garden("gate.width").depth, 1);

    let fence = garden("fence");
    assert_eq!(fence.field, Field::NotSet);
    let begins = fence.optional.as_ref().unwrap().begins.as_deref();
    assert_eq!(begins, Some("Some(0.0)"));
    let pond = garden("pond.0");
    assert_eq!((&pond.field, pond.whole_way()), (&Field::Heading, "pond"));
    assert_eq!(pond.optional.as_ref().unwrap().begins, None);
    assert!(matches!(garden("pond.0.fish").field, Field::Number(_)));

    assert!(matches!(&garden("opens").field, Field::Number(one) if one.number == Number::Time));
    let Field::Range(ends) = &garden("seen").field else {
        panic!("no range");
    };
    let [from, to] = &ends.numbers;
    assert!(!ends.with_end && !ends.is_share);
    assert_eq!((from.text.as_str(), to.text.as_str()), ("2.0", "8.0"));
}

/// A file cannot leave out a value without a name, so its button writes what it starts with.
#[test]
fn a_value_without_a_name_knows_what_it_starts_with() {
    let content = garden();
    let first = row(&content, SOIL, "0");
    assert_eq!(
        (first.is_changed, first.start.as_deref()),
        (true, Some("0.5"))
    );
    assert!(!row(&content, SOIL, "1").is_changed);
    assert_eq!(
        row(&content, GARDEN, "gate.width").start,
        None,
        "it has a name"
    );
}

/// A file can have such a value without `Some` around it.
#[test]
fn a_value_that_can_be_missing_is_found_as_the_file_writes_it() {
    for (written, way) in [("2.0", "fence"), ("Some(2.0)", "fence.0")] {
        let (mut thing, mut values) = sample::garden(1);
        thing.parts[1].text = format!("{GARDEN} {{ fence: {written} }}").into();
        let ValueNow::Fields(all) = &mut values.parts[0].value else {
            panic!("no values");
        };
        all[0] = ValueNow::Choice {
            name: "Some".into(),
            values: vec![ValueNow::One("2.0".into())],
        };
        let content = content(&thing, Some(&values), &sample::types());
        let fence = row(&content, GARDEN, way);
        assert!(matches!(&fence.field, Field::Number(one) if one.text == "2.0"));
        assert_eq!(fence.whole_way(), "fence");
    }
}

/// Bevy draws nothing between 0.9 and 0.1, and a graphics driver can end the game for it.
#[test]
fn only_our_list_says_which_range_has_to_go_up() {
    let name = names::part("bevy_camera::camera::Camera").unwrap();
    assert!(name.is_share("viewport.depth") && !name.is_share("viewport"));
    let ends = |from: &str, to: &str| [from.to_owned(), to.to_owned()];
    assert!(texts::is_share(&ends("0.0", "1.0")) && texts::is_share(&ends("0.5", "0.5")));
    assert!(!texts::is_share(&ends("0.9", "0.1")));
    assert!(!texts::is_share(&ends("0.0", "1.5")) && !texts::is_share(&ends("-0.1", "1.0")));
}

/// Nothing below it has room, so the choice alone would say too little.
#[test]
fn a_choice_that_stands_too_deep_is_locked() {
    let types = sample::types();
    let mut rows = Rows {
        part: GARDEN,
        types: &types,
        written: None,
        is_by_game: false,
        all: Vec::new(),
    };
    let place = Place {
        way: "soil".to_owned(),
        known: "soil".to_owned(),
        label: "Soil".to_owned(),
        depth: DEEPEST,
    };
    let limits = ValueLimits::default();
    let what = What {
        kind: SOIL,
        limits: &limits,
        help: None,
    };
    let now = ValueNow::Choice {
        name: "Deep".into(),
        values: vec![ValueNow::One("2.0".into()), ValueNow::One("1.0".into())],
    };
    rows.add(&place, &what, &now, None);
    let shown = Shown::Words("Deep".to_owned());
    let why = Why::NoField;
    assert_eq!(rows.all.len(), 1);
    assert_eq!(rows.all[0].field, Field::Locked { shown, why });
}

/// A person sees such a value only after "more", also when the part has no other one.
#[test]
fn a_value_that_hardly_anybody_needs_stands_last() {
    let name = names::part("bevy_camera::components::Camera3d");
    let mut depth = row(&garden(), GARDEN, "gate").clone();
    depth.known = "depth_load_op".to_owned();
    let (first, more) = in_order(vec![depth], name);
    assert_eq!(first, []);
    let [depth] = &more[..] else {
        panic!("{more:?}");
    };
    assert_eq!(depth.label, "Distances at the start");
    assert!(
        depth
            .help
            .as_ref()
            .is_some_and(|help| help.words().contains("camera"))
    );
}

/// The name of the choice says what its one value is.
#[test]
fn a_part_that_is_a_choice_has_its_kind_first() {
    let content = garden();
    let kind = row(&content, WEATHER, "");
    assert_eq!((kind.label.as_str(), kind.is_changed), ("Kind", true));
    let rain = row(&content, WEATHER, "0");
    assert_eq!((rain.label.as_str(), rain.depth), ("Rain", 1));
}

/// Only a file of a kind that Bevy makes one thing of has a list, and every named file can be missing.
#[test]
fn a_value_that_names_a_file_has_its_kind() {
    let (thing, values) = sample::sign(1, "gone.png", "step.ogg");
    let sign = content(&thing, Some(&values), &sample::types());
    for (way, kind, now, is_optional) in [
        ("picture", FileKind::Picture, "gone.png", true),
        ("sound", FileKind::Sound, "step.ogg", false),
    ] {
        let row = row(&sign, SIGN, way);
        let field = Field::File {
            kind,
            inside: "",
            now: now.to_owned(),
            is_optional,
        };
        assert_eq!(row.field, field);
        assert_eq!(row.asset.as_deref(), Some(now));
        assert!(row.optional.is_none(), "the list has a line for none");
    }
    let content = all();
    let mesh = content.parts.iter().find(|part| part.kind == MESH).unwrap();
    assert!(matches!(mesh.rows[0].field, Field::Locked { .. }));
    let named = mesh.rows[0].asset.as_deref();
    assert_eq!(named, Some("models/shapes.gltf#Mesh0/Primitive0"));
}

/// Bevy tells no limits for its own numbers. A light of less than nothing would take light away.
#[test]
fn a_number_of_bevy_stays_in_its_limits() {
    const SPOT: &str = "bevy_light::spot_light::SpotLight";
    let (thing, mut values) = sample::thing(1);
    values.parts = vec![wrensmith_link::message::PartNow {
        name: SPOT.into(),
        from: PartFrom::File,
        without_file: None,
        value: ValueNow::Fields(vec![
            ValueNow::One("0.7".into()),
            // It stays until somebody changes it.
            ValueNow::One("-5.0".into()),
        ]),
    }];
    let mut types = sample::types();
    let fields = ["outer_angle", "intensity"].map(|name| sample::field(name, "f32"));
    types.extend([sample::kind(
        SPOT,
        ValueKind::Fields {
            fields: fields.to_vec(),
        },
        None,
    )]);
    let content = content(&thing, Some(&values), &types);
    let limits = |way| {
        let Field::Number(one) = &row(&content, SPOT, way).field else {
            panic!("no number");
        };
        let limits = [&one.limits.least, &one.limits.most];
        limits.map(|limit| limit.as_ref().map(|limit| limit.as_str().to_owned()))
    };
    let some = |limit: &str| Some(limit.to_owned());
    assert_eq!(limits("outer_angle"), [some("0.0"), some("1.5707")]);
    assert_eq!(limits("intensity"), [some("0.0"), None]);
    let strength = &row(&content, SPOT, "intensity").field;
    assert!(matches!(strength, Field::Number(one) if one.text == "-5.0"));
}

/// The values of a camera stand inside a choice.
#[test]
fn the_angle_of_a_camera_has_its_limits() {
    const PROJECTION: &str = "bevy_camera::projection::Projection";
    const INSIDE: &str = "bevy_camera::projection::PerspectiveProjection";
    let (thing, mut values) = sample::thing(1);
    let angle = ValueNow::Fields(vec![ValueNow::One("0.7".into())]);
    values.parts = vec![wrensmith_link::message::PartNow {
        name: PROJECTION.into(),
        from: PartFrom::File,
        without_file: None,
        value: ValueNow::Choice {
            name: "Perspective".into(),
            values: vec![angle],
        },
    }];
    let mut types = sample::types();
    let fields = vec![sample::field("fov", "f32")];
    types.extend([
        sample::kind(INSIDE, ValueKind::Fields { fields }, None),
        sample::kind(
            PROJECTION,
            ValueKind::Choices {
                choices: vec![ChoiceInfo {
                    name: "Perspective".into(),
                    fields: vec![FieldInfo {
                        name: None,
                        of: INSIDE.into(),
                        limits: ValueLimits::default(),
                        help: None,
                    }],
                    help: None,
                }],
            },
            None,
        ),
    ]);
    let content = content(&thing, Some(&values), &types);
    let part = content.parts.iter().find(|part| part.kind == PROJECTION);
    let mut rows = part.unwrap().rows.iter().chain(&part.unwrap().more);
    let angle = rows.find(|row| row.known == "Perspective.0.fov").unwrap();
    let Field::Number(angle) = &angle.field else {
        panic!("no number");
    };
    let limits = [&angle.limits.least, &angle.limits.most];
    assert_eq!(
        limits.map(|it| it.as_ref().unwrap().as_str()),
        ["0.01", "3.13"]
    );
}

/// The list has a line for nothing only where the value can be missing.
#[test]
fn a_value_that_is_another_thing_has_a_list() {
    let (thing, values) = sample::follower(1);
    let content = content(&thing, Some(&values), &sample::types());
    for (way, now, is_optional) in [
        ("leader", Some(ThingNumber(2)), false),
        ("rival", None, true),
    ] {
        let row = row(&content, sample::FOLLOWS, way);
        assert_eq!(row.field, Field::Thing { now, is_optional });
        assert!(row.optional.is_none(), "{way}");
    }
}

/// The engine has no words for it, as for the brightness of a camera.
#[test]
fn a_value_that_bevy_does_not_tell_says_so() {
    let now = ValueNow::Locked {
        why: WhyLocked::NoText,
        text: "".into(),
    };
    let wanted = Field::Locked {
        shown: Shown::OnlyInCode,
        why: Why::NoText,
    };
    assert_eq!(locked(&now, "", Why::NoField), wanted);
}

/// The menu and the lock say the same word.
#[test]
fn a_locked_choice_has_our_word() {
    let now = ValueNow::Choice {
        name: "Perspective".into(),
        values: Vec::new(),
    };
    let of = "bevy_camera::projection::Projection";
    let Field::Locked { shown, .. } = locked(&now, of, Why::ByGame) else {
        panic!("it is locked");
    };
    assert_eq!(shown, Shown::Words("With depth".to_owned()));
}
