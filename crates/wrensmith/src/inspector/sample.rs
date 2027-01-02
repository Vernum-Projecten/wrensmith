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
pub(super) const SHOWN: &str = "bevy_camera::visibility::Visibility";

fn one(text: &str) -> ValueNow {
    ValueNow::One(text.into())
}

fn field(name: &str, of: &str) -> FieldInfo {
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

fn kind(name: &str, kind: ValueKind, start: Option<ValueNow>) -> (String, TypeInfo) {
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

/// Returns what the types are.
pub(super) fn types() -> BTreeMap<String, TypeInfo> {
    let fields = |fields| ValueKind::Fields { fields };
    let xyz = ["x", "y", "z"].map(|name| field(name, "f32")).to_vec();
    let xyzw = ["x", "y", "z", "w"].map(|name| field(name, "f32")).to_vec();
    let mut rooms = field("rooms", "u8");
    rooms.limits.least = Some("1".into());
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
        kind(HOUSE, fields(of_house), Some(house("1"))),
        kind(AIR, ValueKind::File { of: None }, None),
        kind(SKY, fields(of_sky), None),
        kind(PLACE, fields(of_place), Some(place("0.0"))),
    ]
    .into_iter()
    .collect()
}

/// Returns what the engine says about a sky as it comes.
pub(super) fn sky() -> Vec<PartNow> {
    let values = vec![one("\"\""), one("6360000.0"), three(["0.3"; 3])];
    vec![PartNow {
        name: SKY.into(),
        from: PartFrom::File,
        value: ValueNow::Fields(values),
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
        value,
    };
    let mut values = ThingValues::default();
    values.parts = vec![
        now(HOUSE, PartFrom::File, house("3")),
        now(PLACE, PartFrom::File, place("2.0")),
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
