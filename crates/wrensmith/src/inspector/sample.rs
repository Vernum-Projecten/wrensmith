// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A made-up thing with one of each kind of value, as an engine describes it. The engine that stands in has it too.

use std::collections::BTreeMap;

use wrensmith_link::message::{
    ChoiceInfo, FieldInfo, LeftOutPart, PartFrom, PartInfo, PartNow, ThingContent, ThingHolder,
    ThingInfo, ThingNumber, ThingValues, TypeInfo, ValueKind, ValueLimits, ValueNow, WhyLeftOut,
};

pub(super) const PLACE: &str = "bevy_transform::components::transform::Transform";
pub(super) const HOUSE: &str = "village::House";
const MESH: &str = "bevy_mesh::components::Mesh3d";
pub(super) const MATERIAL: &str =
    "bevy_pbr::mesh_material::MeshMaterial3d<bevy_pbr::pbr_material::StandardMaterial>";
pub(super) const SKY: &str = "bevy_light::atmosphere::Atmosphere";
pub(super) const AIR: &str = "bevy_asset::handle::Handle<bevy_light::atmosphere::ScatteringMedium>";
/// A part with values that can be missing or stand below a choice.
pub(super) const GARDEN: &str = "village::Garden";
/// A part that is a choice itself.
pub(super) const WEATHER: &str = "village::Weather";
/// The same, and its two values have no names.
pub(super) const SOIL: &str = "village::Soil";
/// A part with values that name a file.
pub(super) const SIGN: &str = "village::Sign";
/// A part of a game whose values are other things.
pub(super) const FOLLOWS: &str = "village::Follows";
/// A part of a game with a ready curve of Bevy.
pub(super) const DOOR: &str = "village::Door";
const CURVE: &str = "bevy_curve::easing::EaseFunction";
pub(super) const SHOWN: &str = "bevy_camera::visibility::Visibility";

/// What stands above the place in the code of Bevy, which goes on for long.
const OF_PLACE: &str =
    "Describe the position of an entity. If the entity has a parent, the position is relative
to its parent position.

* To place or move an entity, you should set its [`Transform`].
* To get the global transform of an entity, you should get its [`GlobalTransform`].

## [`Transform`] and [`GlobalTransform`]

[`Transform`] is the position of an entity relative to its parent position, or the reference
frame if it doesn't have a [`ChildOf`](bevy_ecs::hierarchy::ChildOf) component.
";

/// The same for a component of a game, with everything that can stand in one paragraph.
const OF_HOUSE: &str = "A house of [`Village`](crate::Village), with a [`Roof`] and its <b>own</b>
![sign](https://a.example/sign.png) for the [people][crate::People] in it. They come when `is_open` is on,
sit at a [table, and go home when the sun goes down behind the hills in the west of the village. Each of them has
a bed in one of the rooms, a chair at the long table and a hook for the coat. In the winter they stay for weeks.";

const OF_ROOMS: &str = "How many [`Room`]s it has.\n\n# Panics\n\nWith `0` of them.";

fn one(text: &str) -> ValueNow {
    ValueNow::One(text.into())
}

pub(super) fn field(name: &str, of: &str) -> FieldInfo {
    FieldInfo {
        name: Some(name.into()),
        of: of.into(),
        limits: ValueLimits::default(),
        help: None,
    }
}

fn only_file() -> FieldInfo {
    FieldInfo {
        name: None,
        ..field("", "bevy_asset::Handle")
    }
}

pub(super) fn kind(name: &str, kind: ValueKind, start: Option<ValueNow>) -> (String, TypeInfo) {
    let info = TypeInfo {
        name: name.into(),
        kind,
        start,
        help: None,
    };
    (name.to_owned(), info)
}

fn choices(names: &[&str]) -> ValueKind {
    let choices = names.iter().map(|name| ChoiceInfo {
        name: (*name).into(),
        fields: Vec::new(),
        help: None,
    });
    ValueKind::Choices {
        choices: choices.collect(),
    }
}

/// Some of the ready curves, in the order of Bevy. One has values of its own.
fn curves() -> ValueKind {
    let names = [
        "Linear",
        "QuadraticIn",
        "CubicIn",
        "CubicOut",
        "CubicInOut",
        "SineIn",
        "ElasticOut",
        "BackOut",
        "BounceOut",
    ];
    let mut kind = choices(&names);
    if let ValueKind::Choices { choices } = &mut kind {
        let value = |of| FieldInfo {
            name: None,
            ..field("", of)
        };
        choices.push(ChoiceInfo {
            name: "Steps".into(),
            fields: vec![value("usize"), value("bevy_curve::easing::JumpAt")],
            help: None,
        });
    }
    kind
}

fn three(all: [&str; 3]) -> ValueNow {
    ValueNow::Fields(all.map(one).to_vec())
}

fn place(x: &str) -> ValueNow {
    let turn = ["0.0", "0.0", "0.0", "1.0"].map(one).to_vec();
    ValueNow::Fields(vec![
        three([x, "-4.371139e-8", "0.0"]),
        ValueNow::Fields(turn),
        three(["1.0"; 3]),
    ])
}

pub(super) fn file(path: &str) -> ValueNow {
    ValueNow::Fields(vec![one(&format!("\"{path}\""))])
}

fn paint(red: &str) -> ValueNow {
    let numbers = [red, "0.0", "0.0", "1.0"].map(one).to_vec();
    ValueNow::Choice {
        name: "Srgba".into(),
        values: vec![ValueNow::Fields(numbers)],
    }
}

fn house(rooms: &str) -> ValueNow {
    ValueNow::Fields(vec![
        one("2.5"),
        one(rooms),
        one("false"),
        one("\"Inn\""),
        paint("1.0"),
        ValueNow::Choice {
            name: "Flat".into(),
            values: Vec::new(),
        },
        ValueNow::Many(3),
    ])
}

fn values_of_garden() -> ValueNow {
    let choice = |name: &str, values| ValueNow::Choice {
        name: name.into(),
        values,
    };
    ValueNow::Fields(vec![
        choice("None", Vec::new()),
        choice("Some", vec![ValueNow::Fields(vec![one("3"), one("false")])]),
        choice("Wooden", vec![one("1.5")]),
        one("core::time::Duration { secs: 1, nanos: 500000000 }"),
        one("2.0..8.0"),
    ])
}

fn rain() -> ValueNow {
    ValueNow::Choice {
        name: "Rain".into(),
        values: vec![one("0.5")],
    }
}

fn deep(first: &str) -> ValueNow {
    ValueNow::Choice {
        name: "Deep".into(),
        values: vec![one(first), one("1.0")],
    }
}

fn types_of_choices() -> [(String, TypeInfo); 9] {
    let fields = |fields| ValueKind::Fields { fields };
    let optional = |of: &str| ValueKind::Optional { of: of.into() };
    let choice = |name: &str, fields| ChoiceInfo {
        name: name.into(),
        fields,
        help: None,
    };
    let of_garden = vec![
        field("fence", "core::option::Option<f32>"),
        field("pond", "core::option::Option<village::Pond>"),
        field("gate", "village::Gate"),
        field("opens", "core::time::Duration"),
        field("seen", "core::ops::range::Range<f32>"),
    ];
    let of_pond = vec![field("fish", "u8"), field("is_deep", "bool")];
    let gates = vec![
        choice("Open", Vec::new()),
        choice("Wooden", vec![field("width", "f32")]),
        // Nobody can write a function in a file.
        choice("Own", vec![field("code", "village::Code")]),
    ];
    let alone = FieldInfo {
        name: None,
        ..field("", "f32")
    };
    let soil = vec![
        choice("Bare", Vec::new()),
        choice("Deep", vec![alone.clone(), alone.clone()]),
    ];
    let weather = vec![choice("Dry", Vec::new()), choice("Rain", vec![alone])];
    let range = ValueKind::Range {
        of: "f32".into(),
        with_end: false,
    };
    [
        kind("core::option::Option<f32>", optional("f32"), None),
        kind(
            "core::option::Option<village::Pond>",
            optional("village::Pond"),
            None,
        ),
        kind("village::Pond", fields(of_pond), None),
        kind("village::Gate", ValueKind::Choices { choices: gates }, None),
        kind("core::time::Duration", ValueKind::Time, None),
        kind("core::ops::range::Range<f32>", range, None),
        kind(GARDEN, fields(of_garden), None),
        kind(
            SOIL,
            ValueKind::Choices { choices: soil },
            Some(deep("0.5")),
        ),
        kind(
            WEATHER,
            ValueKind::Choices { choices: weather },
            Some(ValueNow::Choice {
                name: "Dry".into(),
                values: Vec::new(),
            }),
        ),
    ]
}

fn types_of_files() -> [(String, TypeInfo); 4] {
    const PICTURE: &str = "bevy_asset::handle::Handle<bevy_image::image::Image>";
    const SOUND: &str = "bevy_asset::handle::Handle<bevy_audio::audio_source::AudioSource>";
    const MAYBE: &str =
        "core::option::Option<bevy_asset::handle::Handle<bevy_image::image::Image>>";
    let file = |of: &str| ValueKind::File {
        of: Some(of.into()),
    };
    let of_sign = vec![field("picture", MAYBE), field("sound", SOUND)];
    [
        kind(PICTURE, file("bevy_image::image::Image"), None),
        kind(SOUND, file("bevy_audio::audio_source::AudioSource"), None),
        kind(MAYBE, ValueKind::Optional { of: PICTURE.into() }, None),
        kind(SIGN, ValueKind::Fields { fields: of_sign }, None),
    ]
}

fn types_of_things() -> [(String, TypeInfo); 3] {
    const THING: &str = "bevy_ecs::entity::Entity";
    const MAYBE: &str = "core::option::Option<bevy_ecs::entity::Entity>";
    let fields = vec![field("leader", THING), field("rival", MAYBE)];
    [
        kind(THING, ValueKind::Thing, None),
        kind(MAYBE, ValueKind::Optional { of: THING.into() }, None),
        kind(FOLLOWS, ValueKind::Fields { fields }, None),
    ]
}

/// Returns what the types are.
pub(super) fn types() -> BTreeMap<String, TypeInfo> {
    let fields = |fields| ValueKind::Fields { fields };
    let xyz = ["x", "y", "z"].map(|name| field(name, "f32")).to_vec();
    let xyzw = ["x", "y", "z", "w"].map(|name| field(name, "f32")).to_vec();
    let mut rooms = field("rooms", "u8");
    rooms.limits.least = Some("1".into());
    rooms.help = Some(OF_ROOMS.into());
    let of_house = vec![
        field("height", "f32"),
        rooms,
        field("is_open", "bool"),
        field("sign", "alloc::string::String"),
        field("paint", "bevy_color::color::Color"),
        field("roof", "village::Roof"),
        field("floors", "alloc::vec::Vec<u8>"),
    ];
    let of_u8 = ValueLimits {
        least: Some("0".into()),
        most: Some("255".into()),
        below: None,
    };
    let of_sky = vec![
        field("medium", AIR),
        field("inner_radius", "f32"),
        field("ground_albedo", "glam::Vec3"),
    ];
    let of_place = vec![
        field("translation", "glam::Vec3"),
        field("rotation", "glam::Quat"),
        field("scale", "glam::Vec3"),
    ];
    let with_help = |(name, mut info): (String, TypeInfo), help: &str| {
        info.help = Some(help.into());
        (name, info)
    };
    [
        kind("f32", ValueKind::Fraction, Some(one("0.0"))),
        kind("u8", ValueKind::Whole(of_u8), Some(one("0"))),
        kind("bool", ValueKind::YesNo, Some(one("false"))),
        kind("alloc::string::String", ValueKind::Text, Some(one("\"\""))),
        kind(
            "alloc::vec::Vec<u8>",
            ValueKind::List { of: "u8".into() },
            None,
        ),
        kind("glam::Vec3", fields(xyz), Some(three(["0.0"; 3]))),
        kind("glam::Quat", fields(xyzw), None),
        kind("bevy_color::color::Color", choices(&["Srgba"]), None),
        kind("village::Roof", choices(&["Flat", "Steep"]), None),
        kind("bevy_asset::Handle", ValueKind::File { of: None }, None),
        kind(MESH, fields(vec![only_file()]), None),
        kind(MATERIAL, fields(vec![only_file()]), None),
        kind(SHOWN, choices(&["Inherited", "Hidden", "Visible"]), None),
        with_help(kind(HOUSE, fields(of_house), Some(house("1"))), OF_HOUSE),
        kind(AIR, ValueKind::File { of: None }, None),
        kind(SKY, fields(of_sky), None),
        with_help(kind(PLACE, fields(of_place), Some(place("0.0"))), OF_PLACE),
        kind(DOOR, fields(vec![field("opens", CURVE)]), None),
        kind(CURVE, curves(), None),
    ]
    .into_iter()
    .chain(types_of_choices())
    .chain(types_of_files())
    .chain(types_of_things())
    .collect()
}

/// Returns what the engine says about a sky as it comes.
pub(super) fn sky() -> Vec<PartNow> {
    let values = vec![one("\"\""), one("6360000.0"), three(["0.3"; 3])];
    vec![PartNow {
        name: SKY.into(),
        from: PartFrom::File,
        without_file: None,
        value: ValueNow::Fields(values),
    }]
}

/// Returns what the engine says about a door that opens with a curve.
pub(super) fn door() -> Vec<PartNow> {
    let curve = ValueNow::Choice {
        name: "CubicInOut".into(),
        values: Vec::new(),
    };
    vec![PartNow {
        name: DOOR.into(),
        from: PartFrom::File,
        without_file: None,
        value: ValueNow::Fields(vec![curve]),
    }]
}

/// Returns the thing in its file, and what the engine says about it.
pub(super) fn thing(number: u64) -> (ThingContent, ThingValues) {
    let part = |key: &str, text: String| PartInfo {
        key: key.into(),
        text: text.into(),
    };
    let content = ThingContent {
        thing: ThingInfo {
            thing: ThingNumber(number),
            name: Some("Inn".into()),
            parts: Vec::new(),
            lists: Vec::new(),
        },
        holder: ThingHolder::Top,
        parts: vec![
            part("#Inn", "#Inn".to_owned()),
            part(HOUSE, format!("{HOUSE} {{ rooms: 3, height: 2.5 }}")),
            part(
                PLACE,
                format!("{PLACE} {{ translation: glam::Vec3 {{ x: 2.0 }} }}"),
            ),
            part(
                MESH,
                format!("{MESH}(\"models/shapes.gltf#Mesh0/Primitive0\")"),
            ),
            part(
                MATERIAL,
                format!("{MATERIAL}(\"models/shapes.gltf#Material0/std\")"),
            ),
            part("village::Gone", "village::Gone { size: 1 }".to_owned()),
        ],
        version: Some(1),
    };
    let now = |name: &str, from, value| PartNow {
        name: name.into(),
        from,
        without_file: None,
        value,
    };
    let mut values = ThingValues::default();
    values.parts = vec![
        now(HOUSE, PartFrom::File, house("3")),
        PartNow {
            without_file: Some(PartFrom::Parts(vec![MESH.into()])),
            ..now(PLACE, PartFrom::File, place("2.0"))
        },
        now(
            MESH,
            PartFrom::File,
            file("models/shapes.gltf#Mesh0/Primitive0"),
        ),
        now(
            MATERIAL,
            PartFrom::File,
            file("models/shapes.gltf#Material0/std"),
        ),
        now("bevy_ecs::name::Name", PartFrom::File, one("\"Inn\"")),
        now(
            SHOWN,
            PartFrom::Parts(vec![HOUSE.into()]),
            ValueNow::Choice {
                name: "Inherited".into(),
                values: Vec::new(),
            },
        ),
    ];
    values.left_out = vec![LeftOutPart {
        name: "village::Gone".into(),
        why: WhyLeftOut::UnknownType,
    }];
    (content, values)
}

/// The same for a thing with choices that have values, and with values that can be missing.
pub(super) fn garden(number: u64) -> (ThingContent, ThingValues) {
    let (mut content, mut values) = thing(number);
    let pond = "pond: Some(village::Pond { fish: 3, is_deep: false })";
    let gate = "gate: village::Gate::Wooden { width: 1.5 }";
    let texts = [
        ("#Inn", "#Inn".to_owned()),
        (GARDEN, format!("{GARDEN} {{ {pond}, {gate} }}")),
        (SOIL, format!("{SOIL}::Deep(2.0, 1.0)")),
        (WEATHER, format!("{WEATHER}::Rain(0.5)")),
    ];
    content.parts = texts
        .map(|(key, text)| PartInfo {
            key: key.into(),
            text: text.into(),
        })
        .into();
    let now = [
        (GARDEN, values_of_garden()),
        (SOIL, deep("2.0")),
        (WEATHER, rain()),
    ];
    values.parts = now
        .map(|(name, value)| PartNow {
            name: name.into(),
            from: PartFrom::File,
            without_file: None,
            value,
        })
        .into();
    values.left_out = Vec::new();
    (content, values)
}

/// The same for a thing that names a picture and a sound.
pub(super) fn sign(number: u64, picture: &str, sound: &str) -> (ThingContent, ThingValues) {
    let (mut content, mut values) = thing(number);
    let text = format!("{SIGN} {{ picture: Some(\"{picture}\"), sound: \"{sound}\" }}");
    let parts = [("#Inn", "#Inn".to_owned()), (SIGN, text)];
    content.parts = parts
        .map(|(key, text)| PartInfo {
            key: key.into(),
            text: text.into(),
        })
        .into();
    let picture = ValueNow::Choice {
        name: "Some".into(),
        values: vec![one(&format!("\"{picture}\""))],
    };
    values.parts = vec![PartNow {
        name: SIGN.into(),
        from: PartFrom::File,
        without_file: None,
        value: ValueNow::Fields(vec![picture, one(&format!("\"{sound}\""))]),
    }];
    values.left_out = Vec::new();
    (content, values)
}

/// The same for a thing that follows another one.
pub(super) fn follower(number: u64) -> (ThingContent, ThingValues) {
    let (mut content, mut values) = thing(number);
    content.parts = [
        ("#Inn", "#Inn".to_owned()),
        (FOLLOWS, format!("{FOLLOWS} {{ leader: #Oak }}")),
    ]
    .map(|(key, text)| PartInfo {
        key: key.into(),
        text: text.into(),
    })
    .into();
    let rival = ValueNow::Choice {
        name: "None".into(),
        values: Vec::new(),
    };
    values.parts = vec![PartNow {
        name: FOLLOWS.into(),
        from: PartFrom::File,
        without_file: None,
        value: ValueNow::Fields(vec![ValueNow::Thing(Some(ThingNumber(2))), rival]),
    }];
    values.left_out = Vec::new();
    (content, values)
}
