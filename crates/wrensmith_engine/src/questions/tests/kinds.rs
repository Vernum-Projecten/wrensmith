// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Changes the values of the real components of Bevy with the edits that the fields of the inspector send, reads each
//! one back, and lets it be as at the start again.
//!
//! No component of Bevy 0.20.1 has a single letter, and only the tree of the scene names another thing.

use std::collections::{BTreeMap, BTreeSet};

use bevy::app::App;
use bevy::asset::AssetApp as _;
use bevy::prelude::{
    AnimationGraph, ColorMaterial, DynamicWorld, Font, GizmoAsset, Mesh, StandardMaterial,
    TextureAtlasLayout, WorldAsset,
};
use wrensmith_link::message::{
    ChoiceInfo, DescribeTypes, FieldInfo, ThingValues, TypeInfo, ValueKind, ValueNow,
};
use wrensmith_scene::{Edit, ThingId};

use super::copy::Held;
use super::values::{edit, read, set};
use crate::desk::{Outcome, Room};

const COLOUR: &str = "bevy_color::color::Color";
/// Brighter than white, which only this kind of colour is without a limit.
const GLOW: &str = "bevy_color::color::Color::LinearRgba(bevy_color::linear_rgba::LinearRgba { red: 4.0, green: 0.5, \
                    blue: 0.25, alpha: 1.0 })";

/// The kinds of values that the components have. Only settings of the whole game have a time, and no thing has those.
const CHANGED: [&str; 10] = [
    "choice",
    "choice with values",
    "colour",
    "file",
    "fraction",
    "optional",
    "range",
    "text",
    "whole number",
    "yes or no",
];

/// What nobody can change so far, and why.
const LEFT_OUT: [(&str, &[&str]); 4] = [
    // Lists and pairs wait for #404, and the inspector shows them locked.
    (
        "list",
        &[
            "bevy_animation::transition::AnimationTransitions transitions",
            "bevy_camera::visibility::render_layers::RenderLayers 0",
            "bevy_light::cascade::CascadeShadowConfig bounds",
            "bevy_mesh::morph::MorphWeights weights",
            "bevy_mesh::skinning::SkinnedMesh joints",
            "bevy_picking::pointer::PointerInteraction sorted_entities",
            "bevy_sprite_render::tilemap_chunk::TilemapChunkTileData 0",
            "bevy_text::text::TextFont font_features.features",
            "bevy_text::text::TextFont font_variations.variations",
        ],
    ),
    (
        "pairs",
        &["bevy_animation::AnimationPlayer active_animations"],
    ),
    // They hold something that only the code of a game can make.
    (
        "optional",
        &[
            "bevy_animation::transition::AnimationTransitions main_animation",
            "bevy_camera::camera::Camera output_mode.blend_state",
            "bevy_mesh::components::MeshTag type_id",
        ],
    ),
    // Bevy tells no value that they begin with.
    (
        "no start",
        &[
            "bevy_camera::camera::RenderTarget",
            "bevy_camera::visibility::range::VisibilityRange",
            "bevy_camera_controller::pan_orbit_camera::controller::component::PanOrbitCamera",
            "bevy_camera_controller::pan_orbit_camera::extensions::anchor_indicator::AnchorIndicator",
            "bevy_camera_controller::pan_orbit_camera::extensions::independent_skybox::IndependentSkybox",
            "bevy_ecs::hierarchy::ChildOf",
            "bevy_gltf::assets::GltfMaterialName",
            "bevy_gltf::assets::GltfMeshName",
            "bevy_gltf::assets::GltfSceneName",
            "bevy_light::directional_light::DirectionalLightTexture",
            "bevy_light::point_light::PointLightTexture",
            "bevy_light::spot_light::SpotLightTexture",
            "bevy_mesh::morph::MeshMorphWeights",
            "bevy_picking::mesh_picking::ray_cast::SimplifiedMesh",
            "bevy_post_process::effect_stack::lens_distortion::LensDistortion",
            "bevy_render::view::window::screenshot::Screenshot",
            "bevy_text::text::LineHeight",
            "bevy_time::delayed_commands::DelayedCommandQueue",
            "bevy_window::monitor::Monitor",
        ],
    ),
];

/// A single value of a part: the way to it, its kind, what it is, and what it becomes.
struct Single {
    way: String,
    kind: &'static str,
    now: String,
    other: Option<String>,
    /// How the file writes what it is now, for a value that it cannot leave out.
    as_now: Option<String>,
}

fn step(field: &FieldInfo, at: usize) -> String {
    let name = field.name.as_ref();
    name.map_or_else(|| at.to_string(), |name| name.as_str().to_owned())
}

/// Returns a value of a type for the file, or nothing when only a game can make one.
fn begins(types: &BTreeMap<String, TypeInfo>, of: &str, depth: u8) -> Option<String> {
    let info = types.get(of).filter(|_| depth < 8)?;
    let text = match &info.kind {
        ValueKind::YesNo => "true",
        ValueKind::Whole(_) => "1",
        ValueKind::Fraction => "0.5",
        ValueKind::Text => "\"b\"",
        ValueKind::Time => "core::time::Duration { secs: 1, nanos: 5 }",
        ValueKind::File { .. } => "\"gone.png\"",
        ValueKind::Range { with_end: true, .. } => "0.25..=0.5",
        ValueKind::Range { .. } => "0.25..0.5",
        ValueKind::Choices { choices } => {
            let mut all = choices.iter();
            return all.find_map(|choice| begins_as(types, of, choice, depth));
        }
        ValueKind::Fields { fields } => return with_fields(types, of, fields, depth),
        _ => return None,
    };
    Some(text.to_owned())
}

fn begins_as(
    types: &BTreeMap<String, TypeInfo>,
    of: &str,
    choice: &ChoiceInfo,
    depth: u8,
) -> Option<String> {
    let name = format!("{of}::{}", choice.name.as_str());
    with_fields(types, &name, &choice.fields, depth)
}

fn with_fields(
    types: &BTreeMap<String, TypeInfo>,
    name: &str,
    fields: &[FieldInfo],
    depth: u8,
) -> Option<String> {
    let values = fields.iter().map(|field| {
        let value = begins(types, field.of.as_str(), depth + 1)?;
        let name = field.name.as_ref();
        Some(name.map_or_else(
            || value.clone(),
            |name| format!("{}: {value}", name.as_str()),
        ))
    });
    let values = values.collect::<Option<Vec<_>>>()?.join(", ");
    // The values of a pair have no name in front of them.
    let name = if name.starts_with('(') { "" } else { name };
    Some(match fields.first() {
        None => name.to_owned(),
        Some(first) if first.name.is_some() => format!("{name} {{ {values} }}"),
        Some(_) => format!("{name}({values})"),
    })
}

/// Returns the name of a kind without values of its own, and another value than now.
fn simple(kind: &ValueKind, now: &str) -> Option<(&'static str, Option<String>)> {
    let either = |now: &str, one: &str, two: &str| {
        let other = if now == one { two } else { one };
        Some(other.to_owned())
    };
    Some(match kind {
        ValueKind::YesNo => ("yes or no", either(now, "true", "false")),
        ValueKind::Whole(_) => ("whole number", either(now, "1", "2")),
        ValueKind::Fraction => ("fraction", either(now, "0.5", "0.25")),
        ValueKind::Letter => ("letter", either(now, "'a'", "'b'")),
        ValueKind::Text => ("text", either(now, "\"b\"", "\"c\"")),
        ValueKind::Time => {
            let other = "core::time::Duration { secs: 1, nanos: 5 }";
            ("time", Some(other.to_owned()))
        }
        ValueKind::File { .. } => ("file", Some("\"gone.png\"".to_owned())),
        ValueKind::Range { .. } if now.contains("..=") => ("range", Some("0.25..=0.5".to_owned())),
        ValueKind::Range { .. } => ("range", Some("0.25..0.5".to_owned())),
        _ => return None,
    })
}

/// Finds the single values in a value, as the inspector does.
fn singles(
    types: &BTreeMap<String, TypeInfo>,
    of: &str,
    value: &ValueNow,
    way: &[String],
    all: &mut Vec<Single>,
) {
    let Some(info) = types.get(of) else {
        return;
    };
    let (kind, now, other) = match (&info.kind, value) {
        (ValueKind::Fields { fields }, ValueNow::Fields(values)) => {
            for (at, (field, value)) in fields.iter().zip(values).enumerate() {
                let way = [way, &[step(field, at)]].concat();
                singles(types, field.of.as_str(), value, &way, all);
            }
            return;
        }
        (ValueKind::Choices { .. }, _) if of == COLOUR => {
            let ValueNow::Choice { name, values } = value else {
                return;
            };
            let [ValueNow::Fields(parts)] = &values[..] else {
                return;
            };
            let parts = parts.iter().filter_map(|part| match part {
                ValueNow::One(text) => Some(text.as_str()),
                _ => None,
            });
            let now = [name.as_str()].into_iter().chain(parts);
            let now = now.collect::<Vec<_>>().join(" ");
            ("colour", now, Some(GLOW.to_owned()))
        }
        (ValueKind::Choices { choices }, ValueNow::Choice { name, values }) => {
            let chosen = choices.iter().find(|it| it.name == *name);
            let inside = chosen.into_iter().flat_map(|it| &it.fields).zip(values);
            for (at, (field, value)) in inside.enumerate() {
                let way = [way, &[step(field, at)]].concat();
                singles(types, field.of.as_str(), value, &way, all);
            }
            let others = choices.iter().filter(|it| it.name != *name);
            let other = others
                .clone()
                .find(|it| it.fields.is_empty())
                .or_else(|| others.clone().next());
            let other = other.and_then(|other| begins_as(types, of, other, 0));
            let kind = if chosen.is_some_and(|it| !it.fields.is_empty()) {
                "choice with values"
            } else {
                "choice"
            };
            (kind, name.as_str().to_owned(), other)
        }
        (ValueKind::Optional { of }, ValueNow::Choice { name, values }) => {
            if let [value] = &values[..] {
                let way = [way, &["0".to_owned()]].concat();
                singles(types, of.as_str(), value, &way, all);
            }
            let other = if values.is_empty() {
                begins(types, of.as_str(), 0).map(|begins| format!("Some({begins})"))
            } else {
                Some("None".to_owned())
            };
            ("optional", name.as_str().to_owned(), other)
        }
        (ValueKind::List { .. }, _) => ("list", String::new(), None),
        (ValueKind::Pairs { .. }, _) => ("pairs", String::new(), None),
        (ValueKind::Thing, _) => ("thing", String::new(), None),
        (kind, ValueNow::One(text)) => {
            let Some((kind, other)) = simple(kind, text.as_str()) else {
                return;
            };
            (kind, text.as_str().to_owned(), other)
        }
        _ => return,
    };
    let as_now = match value {
        ValueNow::One(text) => Some(text.as_str().to_owned()),
        ValueNow::Choice { name, values } if values.is_empty() => {
            Some(format!("{of}::{}", name.as_str()))
        }
        _ => None,
    };
    all.push(Single {
        way: way.join("."),
        kind,
        now,
        other,
        as_now,
    });
}

/// Whether a value is what an edit wrote. A choice has its short name then, and a colour its parts.
fn is(now: &Single, other: &str) -> bool {
    match now.kind {
        "choice" | "choice with values" | "optional" => {
            let name = other.split(['(', ' ']).next().unwrap_or(other);
            name.rsplit("::").next() == Some(&now.now)
        }
        "colour" => now.now == "LinearRgba 4.0 0.5 0.25 1.0",
        _ => now.now == other,
    }
}

/// Returns the values of a part, as the engine tells them now.
fn values_of(types: &BTreeMap<String, TypeInfo>, part: &str, values: &ThingValues) -> Vec<Single> {
    let mut now = Vec::new();
    let there = values.parts.iter().find(|it| it.name.as_str() == part);
    if let Some(there) = there {
        singles(types, part, &there.value, &[], &mut now);
    }
    now
}

fn holds_all_kinds(changed: &BTreeMap<&str, u32>, left: &BTreeMap<&str, BTreeSet<String>>) {
    println!("changed {changed:#?}, and left out {left:#?}");
    let kinds: Vec<&str> = changed.keys().copied().collect();
    assert_eq!(kinds, CHANGED);
    assert!(changed.values().sum::<u32>() > 300, "{changed:?}");
    for (why, names) in LEFT_OUT {
        let found: Vec<&str> = left
            .get(why)
            .into_iter()
            .flatten()
            .map(String::as_str)
            .collect();
        assert_eq!(found, *names, "{why}");
    }
    // What the 3D view is built without, such as menus, and settings of the whole game, which no thing has.
    let others: Vec<&str> = left.keys().copied().collect();
    let others: Vec<&str> = others
        .into_iter()
        .filter(|why| LEFT_OUT.iter().all(|(it, _)| it != why))
        .collect();
    assert_eq!(
        others,
        ["is a resource", "is the component itself", "not here"]
    );
}

#[test]
fn every_value_of_the_components_of_bevy_changes_and_comes_back() -> Outcome {
    let list = include_str!("../../../../../data/bevy/parts.toml");
    let parts = list
        .lines()
        .filter_map(|line| line.strip_prefix("[part.\"")?.strip_suffix("\"]"));
    let room = Room::new()?;
    let mut desk = room.start()?;
    with_every_asset(&mut desk.app);
    let asked = parts.clone().map(Into::into).collect();
    let types = desk.ask(DescribeTypes { types: asked })?.types.into_iter();
    let types: BTreeMap<String, TypeInfo> = types
        .map(|info| (info.name.as_str().to_owned(), info))
        .collect();
    let mut changed = BTreeMap::<&str, u32>::new();
    let (mut left, mut wrong) = (BTreeMap::<&str, BTreeSet<String>>::new(), Vec::new());
    for part in parts {
        let Some(info) = types.get(part) else {
            left.entry("not here").or_default().insert(part.to_owned());
            continue;
        };
        let Some(start) = &info.start else {
            left.entry("no start").or_default().insert(part.to_owned());
            continue;
        };
        let mut all = Vec::new();
        singles(&types, part, start, &[], &mut all);
        for one in all {
            let name = format!("{part} {}", one.way);
            if one.way.is_empty() {
                // A person changes it with the component, which `every_choice_of_our_list_goes_back_to_its_start` has.
                left.entry("is the component itself")
                    .or_default()
                    .insert(name);
                continue;
            }
            let Some(other) = &one.other else {
                left.entry(one.kind).or_default().insert(name);
                continue;
            };
            let mut held = Held::new(&format!("#Thing {part}\n"))?;
            held.show(&mut desk)?;
            if !read(&mut desk, &held, 1)?.left_out.is_empty() {
                left.entry("is a resource")
                    .or_default()
                    .insert(part.to_owned());
                break;
            }
            let refused = edit(&mut desk, &mut held, set(part, &one.way, other))?;
            let values = read(&mut desk, &held, 1)?;
            let now = values_of(&types, part, &values);
            let now = now.iter().find(|it| it.way == one.way);
            let is_there = now.is_some_and(|now| is(now, other));
            if refused.is_some() || !values.misfits.is_empty() || !is_there {
                let now = now.map(|now| &now.now);
                wrong.push(format!("{name}: {other}, {now:?}, {refused:?}"));
                continue;
            }
            // A value without a name keeps its place, so the inspector writes what it starts with.
            let has_no_name = one.way.ends_with(|last: char| last.is_ascii_digit());
            let back = match one.as_now.as_ref().filter(|_| has_no_name) {
                Some(start) => set(part, &one.way, start),
                None => Edit::ResetValue {
                    things: vec![ThingId::from_number(1)],
                    part: part.to_owned(),
                    field: one.way.parse()?,
                },
            };
            let refused = edit(&mut desk, &mut held, back)?;
            let now = values_of(&types, part, &read(&mut desk, &held, 1)?);
            let now = now.iter().find(|it| it.way == one.way);
            if now.is_none_or(|now| now.now != one.now) {
                let now = now.map(|now| &now.now);
                wrong.push(format!(
                    "{name} back to {}: {now:?}, {refused:?}, {}",
                    one.now,
                    held.scene.document().write()
                ));
            }
            *changed.entry(one.kind).or_default() += 1;
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    holds_all_kinds(&changed, &left);
    Ok(())
}

/// The real engine has these from its plugins.
fn with_every_asset(app: &mut App) {
    app.init_asset::<Mesh>()
        .init_asset::<StandardMaterial>()
        .init_asset::<ColorMaterial>()
        .init_asset::<Font>()
        .init_asset::<AnimationGraph>()
        .init_asset::<TextureAtlasLayout>()
        .init_asset::<WorldAsset>()
        .init_asset::<DynamicWorld>()
        .init_asset::<GizmoAsset>()
        .init_asset::<bevy::mesh::skinning::SkinnedMeshInverseBindposes>()
        .init_asset::<bevy::light::atmosphere::ScatteringMedium>()
        .init_asset::<bevy::post_process::auto_exposure::AutoExposureCompensationCurve>()
        .init_asset::<bevy::sprite_render::Wireframe2dMaterial>()
        .init_asset::<bevy::sprite_render::SpriteMeshMaterial>()
        .init_asset::<bevy::sprite_render::TilemapChunkMaterial>()
        .init_asset::<bevy::pbr::wireframe::WireframeMaterial>();
}
