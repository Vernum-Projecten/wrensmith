// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::ops::RangeInclusive;
use std::time::Duration;

use bevy::app::App;
use bevy::asset::{Assets, Handle};
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::reflect::{AppTypeRegistry, ReflectComponent};
use bevy::image::Image;
use bevy::math::Vec3;
use bevy::reflect::Reflect;
use bevy::reflect::std_traits::ReflectDefault;
use wrensmith_bsn::{Limits, read_value};
use wrensmith_link::message::{
    DescribeTypes, FieldInfo, SceneText, ThingNumber, TypeInfo, ValueKind, ValueLimits, ValueNow,
    WhyLocked,
};
use wrensmith_loader::values::{Maker, is_part_of_a_thing, write};

use super::{Teller, describe};
use crate::pace::tests::engine;
use crate::scene;

/// A part of a game with one value of each kind.
#[derive(Component, Default, Reflect)]
#[reflect(Component, Default)]
struct Lamp {
    /// How bright it is.
    ///
    /// It is off at 0.
    #[reflect(@0.0..=1.0)]
    glow: f32,
    #[reflect(@1..10)]
    count: u8,
    is_on: bool,
    letter: char,
    text: String,
    time: Duration,
    range: Range,
    picture: Handle<Image>,
    owner: Option<Entity>,
    place: Vec3,
    shape: Shape,
    list: Vec<Shape>,
    pairs: HashMap<String, f64>,
    hidden: Hidden,
}

#[derive(Default, Reflect)]
struct Range(#[reflect(@0..=5_u64)] u64);

#[derive(Clone, Default, Reflect)]
enum Shape {
    #[default]
    Point,
    Round {
        radius: f32,
    },
    Both(f32, u8),
}

/// A part of a game whose start value fails. Only the test that wants it gets it, because another one tries all parts.
#[derive(Component, Reflect)]
#[reflect(Component, Default, no_auto_register)]
struct Fussy {
    size: u8,
}

impl Default for Fussy {
    fn default() -> Self {
        panic!("this part needs something of the game");
    }
}

/// A part of a game that fails when somebody asks how its value looks in code.
#[derive(Clone, Component, Default, Reflect)]
#[reflect(opaque, Component, Debug, Default, no_auto_register)]
struct Silent;

impl fmt::Debug for Silent {
    fn fmt(&self, _: &mut fmt::Formatter<'_>) -> fmt::Result {
        panic!("this part does not say what it is");
    }
}

/// A part of a game that fails when it goes.
#[derive(Component, Default, Reflect)]
#[reflect(Component, Default, no_auto_register)]
struct Clingy {
    size: u8,
}

impl Drop for Clingy {
    fn drop(&mut self) {
        panic!("this part wants to stay");
    }
}

/// Bevy knows nothing of its inside.
#[derive(Clone, Debug, Default, Reflect)]
#[reflect(opaque, Debug)]
struct Hidden;

fn with_lamp() -> App {
    let mut app = engine();
    app.register_type::<Lamp>();
    app
}

fn described(app: &App, names: &[&str]) -> BTreeMap<String, TypeInfo> {
    let types = names.iter().map(|name| (*name).into()).collect();
    let described = describe(app.world(), &DescribeTypes { types });
    let types = described.types.into_iter();
    types
        .map(|one| (one.name.as_str().to_owned(), one))
        .collect()
}

fn limits(least: Option<&str>, most: Option<&str>, below: Option<&str>) -> ValueLimits {
    ValueLimits {
        least: least.map(Into::into),
        most: most.map(Into::into),
        below: below.map(Into::into),
    }
}

const LAMP: &str = "wrensmith_engine::values::tests::Lamp";
const FUSSY: &str = "wrensmith_engine::values::tests::Fussy";
const SILENT: &str = "wrensmith_engine::values::tests::Silent";
const CLINGY: &str = "wrensmith_engine::values::tests::Clingy";
const SHAPE: &str = "wrensmith_engine::values::tests::Shape";

#[test]
fn a_start_value_that_fails_leaves_the_rest() {
    let mut app = with_lamp();
    app.register_type::<Fussy>()
        .register_type::<Silent>()
        .register_type::<Clingy>();
    let types = described(&app, &[FUSSY, SILENT, CLINGY, LAMP]);
    for name in [FUSSY, CLINGY] {
        assert!(types[name].start.is_none(), "{name}");
    }
    // Nobody asks that, because the answer says nothing to a person.
    assert!(types[SILENT].start.is_some());
    assert!(matches!(types[FUSSY].kind, ValueKind::Fields { .. }));
    assert!(types[LAMP].start.is_some());
}

#[test]
fn a_part_of_a_game_says_what_it_is_made_of() {
    let app = with_lamp();
    let types = described(&app, &[LAMP, "village::Nothing"]);
    let ValueKind::Fields { fields } = &types[LAMP].kind else {
        panic!("{:?}", types[LAMP]);
    };
    let kind = |name: &str| {
        let is_it = |field: &&FieldInfo| field.name.as_ref().is_some_and(|it| it.as_str() == name);
        let field = fields.iter().find(is_it).expect("a field");
        (field, &types[field.of.as_str()].kind)
    };
    let (glow, number) = kind("glow");
    assert_eq!(glow.limits, limits(Some("0.0"), Some("1.0"), None));
    assert_eq!(*number, ValueKind::Fraction);
    let help = |text: &Option<SceneText>| text.as_ref().map(|text| text.as_str().to_owned());
    assert_eq!(
        help(&types[LAMP].help).as_deref(),
        Some("A part of a game with one value of each kind.")
    );
    assert_eq!(
        help(&glow.help).as_deref(),
        Some("How bright it is.\n\nIt is off at 0.")
    );
    let (count, number) = kind("count");
    assert_eq!(count.limits, limits(Some("1"), None, Some("10")));
    assert_eq!(
        *number,
        ValueKind::Whole(limits(Some("0"), Some("255"), None))
    );
    for (name, wanted) in [
        ("is_on", ValueKind::YesNo),
        ("letter", ValueKind::Letter),
        ("text", ValueKind::Text),
        ("time", ValueKind::Time),
        ("hidden", ValueKind::Other),
        ("list", ValueKind::List { of: SHAPE.into() }),
        (
            "pairs",
            ValueKind::Pairs {
                name: "alloc::string::String".into(),
                value: "f64".into(),
            },
        ),
        (
            "picture",
            ValueKind::File {
                of: Some("bevy_image::image::Image".into()),
            },
        ),
        (
            "owner",
            ValueKind::Optional {
                of: "bevy_ecs::entity::Entity".into(),
            },
        ),
    ] {
        assert_eq!(*kind(name).1, wanted, "{name}");
    }
    assert_eq!(types["bevy_ecs::entity::Entity"].kind, ValueKind::Thing);
    let ValueKind::Fields { fields: inside } = kind("range").1 else {
        panic!("no fields");
    };
    assert_eq!(inside[0].name, None);
    assert_eq!(inside[0].limits, limits(Some("0"), Some("5"), None));
    let ValueKind::Choices { choices } = &types[SHAPE].kind else {
        panic!("no choices");
    };
    let choices: Vec<_> = choices
        .iter()
        .map(|choice| (choice.name.as_str(), choice.fields.len()))
        .collect();
    assert_eq!(choices, [("Point", 0), ("Round", 1), ("Both", 2)]);
}

/// One value for each kind of file that the view reads. It has no sound.
#[derive(Component, Default, Reflect)]
#[reflect(Component, Default)]
struct Named {
    font: Handle<bevy::text::Font>,
    model: Handle<bevy::gltf::Gltf>,
    picture: Handle<Image>,
    scene: Handle<bevy::world_serialization::WorldAsset>,
}

/// The app finds the files that fit by these names. Bevy lists only some of the types, such as pictures.
#[test]
fn a_value_that_names_a_file_says_of_which_kind() {
    let list = include_str!("../../../../data/bevy/parts.toml");
    let ours = list.split_once("[file]\n").unwrap().1;
    let ours = ours.split("\n[").next().unwrap().lines();
    let ours = ours.filter_map(|line| Some(line.strip_prefix('"')?.split_once('"')?.0));
    let ours: BTreeSet<&str> = ours.collect();
    let mut app = with_lamp();
    app.register_type::<Named>();
    let types = described(&app, &["wrensmith_engine::values::tests::Named"]);
    let of = |info: &TypeInfo| match &info.kind {
        ValueKind::File { of } => Some(of.as_ref().unwrap().as_str().to_owned()),
        _ => None,
    };
    let mut found: BTreeSet<String> = types.values().filter_map(of).collect();
    assert_eq!(found.len(), 4);
    found.insert("bevy_audio::audio_source::AudioSource".to_owned());
    assert!(found.iter().map(String::as_str).eq(ours), "{found:?}");
}

/// What a game can write by mistake. `f64::clamp` ends a program when the two ends do not fit.
#[derive(Component, Default, Reflect)]
#[reflect(Component, Default)]
struct Odd {
    #[reflect(@f32::NAN..=1.0)]
    no_start: f32,
    #[reflect(@0.0..=f64::INFINITY)]
    no_end: f32,
    #[reflect(@2.0..=1.0)]
    turned: f64,
    #[reflect(@1.0..1.0)]
    empty: f64,
}

#[test]
fn limits_that_make_no_sense_do_not_reach_the_app() {
    let mut app = engine();
    app.register_type::<Odd>();
    let odd = LAMP.replace("Lamp", "Odd");
    let types = described(&app, &[&odd]);
    let ValueKind::Fields { fields } = &types[&odd].kind else {
        panic!("no fields");
    };
    assert_eq!(fields.len(), 4);
    for field in fields {
        assert_eq!(field.limits, limits(None, None, None), "{:?}", field.name);
    }
}

#[test]
fn a_type_says_where_it_starts() {
    let app = with_lamp();
    let types = described(&app, &[LAMP]);
    let Some(ValueNow::Fields(start)) = &types[LAMP].start else {
        panic!("{:?}", types[LAMP]);
    };
    let one = |text: &str| ValueNow::One(text.into());
    assert_eq!(start[0], one("0.0"));
    assert_eq!(start[2], one("false"));
    assert_eq!(start[5], one("core::time::Duration { secs: 0, nanos: 0 }"));
    assert_eq!(start[7], one("\"\""), "no file");
    assert_eq!(start[9], ValueNow::Fields(vec![one("0.0"); 3]));
    assert_eq!(start[11], ValueNow::Many(0));
    let hidden = &start[13];
    assert!(
        matches!(
            hidden,
            ValueNow::Locked {
                why: WhyLocked::NoText,
                ..
            }
        ),
        "{hidden:?}"
    );
    assert_eq!(types[SHAPE].start, None, "it has no default for Bevy");
}

/// Every part of Bevy that a thing can have gets a field for each of its values.
#[test]
fn every_part_of_bevy_can_be_described() {
    let app = engine();
    let registry = app.world().resource::<AppTypeRegistry>().read();
    let parts = registry.iter().filter(|kind| is_part_of_a_thing(kind));
    let parts: Vec<&str> = parts.map(|kind| kind.type_info().type_path()).collect();
    assert!(parts.len() > 150, "{}", parts.len());
    let types = described(&app, &parts);
    for part in &parts {
        assert!(types.contains_key(*part), "{part}");
    }
    let others = types.values().filter(|one| one.kind == ValueKind::Other);
    let mut others: BTreeSet<&str> = others.map(|one| one.name.as_str()).collect();
    // None of these is a value that a person sets in a part. Bevy does not say what is in the first ones.
    let known = [
        "bevy_camera::camera::CameraMainTextureUsages",
        "bevy_camera::camera::Exposure",
        "bevy_render::camera::CameraRenderGraph",
        // When a `PanOrbitCamera` began to move.
        "bevy_platform::time::Instant",
        "wgpu_types::BlendState",
        "&str",
        "bevy_platform::hash::Hashed<alloc::borrow::Cow<str>, bevy_platform::hash::FixedHasher>",
        "core::any::TypeId",
        "petgraph::graph::NodeIndex",
        "uuid::Uuid",
    ];
    let is_known = |name: &&str| known.contains(name) || name.starts_with("wrensmith_");
    others.retain(|name| !is_known(name));
    assert!(others.is_empty(), "these have no field: {others:#?}");
    let mut no_text = BTreeSet::new();
    for one in types.values() {
        if matches!(&one.start, Some(ValueNow::Locked { .. })) {
            no_text.insert((one.name.as_str(), format!("{:?}", one.start)));
        }
        assert_ne!(one.start, Some(ValueNow::Unknown), "{:?}", one.name);
    }
    println!("no text: {no_text:#?}");
}

#[test]
fn a_value_that_no_file_can_hold_says_why() {
    let mut app = with_lamp();
    let door = app.world_mut().spawn_empty().id();
    let mut pictures = app.world_mut().resource_mut::<Assets<Image>>();
    let made = pictures.add(Image::default());
    let registry = app.world().resource::<AppTypeRegistry>().read();
    let files = scene::files_now(app.world());
    let find = |entity| (entity == door).then_some(ThingNumber(7));
    let mut teller = Teller::new(&registry, &files, &find);
    let why = |value: ValueNow| match value {
        ValueNow::Locked { why, text } => (why, text.into_string()),
        other => panic!("{other:?}"),
    };
    assert_eq!(
        why(teller.tell(&f32::NAN)),
        (WhyLocked::NoNumber, "NaN".to_owned())
    );
    assert_eq!(why(teller.tell(&made)).0, WhyLocked::MadeByGame);
    assert_eq!(
        why(teller.tell(&Hidden)),
        (WhyLocked::NoText, String::new()),
        "its name in the code says nothing to a person"
    );
    assert_eq!(teller.tell(&door), ValueNow::Thing(Some(ThingNumber(7))));
    assert_eq!(teller.tell(&Entity::PLACEHOLDER), ValueNow::Thing(None));
    let range: RangeInclusive<f32> = 0.0..=1.5;
    assert_eq!(teller.tell(&range), ValueNow::One("0.0..=1.5".into()));
    assert_eq!(teller.tell(&vec![1_u8, 2]), ValueNow::Many(2));
    let long = "x".repeat(5 * 1024 * 1024);
    assert!(matches!(teller.tell(&long), ValueNow::One(_)));
    assert_eq!(
        why(teller.tell(&long)).0,
        WhyLocked::TooMuch,
        "two do not fit into one answer"
    );
}

/// A value that the app writes and no game reads would be lost in the next start.
#[test]
fn what_is_written_of_each_type_reads_the_same() {
    let app = engine();
    let registry = app.world().resource::<AppTypeRegistry>().read();
    let files = scene::files_now(app.world());
    let mut count = 0;
    for kind in registry.iter() {
        let Some(default) = kind.data::<ReflectDefault>() else {
            continue;
        };
        let value = default.default();
        let Some(text) = write(&registry, &files, value.as_partial_reflect()) else {
            continue;
        };
        let name = kind.type_info().type_path();
        let read = read_value(&text, Limits::default());
        let read = read.unwrap_or_else(|error| panic!("{name}: {error}: {text}"));
        let nobody = |_: &str| None;
        let mut maker = Maker::new(&registry, &files, &nobody);
        let mut made = default.default();
        let done = maker.write_value(made.as_partial_reflect_mut(), &read);
        assert!(
            done.is_ok() && maker.misfits.is_empty(),
            "{name}: {done:?} {:?}: {text}",
            maker.misfits
        );
        assert_ne!(
            made.reflect_partial_eq(value.as_partial_reflect()),
            Some(false),
            "{name}: {text}"
        );
        count += 1;
    }
    assert!(count > 300, "only {count}");
}
