// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::borrow::Cow;
use std::num::NonZeroU8;
use std::ops::{Range, RangeInclusive};
use std::path::PathBuf;
use std::time::Duration;

use bevy::MinimalPlugins;
use bevy::app::App;
use bevy::asset::{AssetApp as _, AssetPlugin, AssetServer, Handle};
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::reflect::{AppTypeRegistry, ReflectComponent};
use bevy::image::Image;
use bevy::math::Vec3;
use bevy::reflect::std_traits::ReflectDefault;
use bevy::reflect::{FromReflect, Reflect};
use wrensmith_bsn::{Limits, PartKind, read_part};

use super::{Files, Maker, find_type, write};

#[derive(Clone, Component, Debug, PartialEq, Reflect)]
#[reflect(Component, Default)]
struct Every {
    small: u8,
    whole: i64,
    huge: i128,
    real: f32,
    wide: f64,
    is_on: bool,
    letter: char,
    text: String,
    name: Cow<'static, str>,
    file: PathBuf,
    some: Option<u32>,
    odd: NonZeroU8,
    time: Duration,
    range: Range<f32>,
    span: RangeInclusive<u32>,
    pair: (f32, u8),
    place: Vec3,
    choice: Choice,
    picture: Handle<Image>,
    drawing: Option<Handle<Image>>,
    thing: Option<Entity>,
}

impl Default for Every {
    fn default() -> Self {
        Self {
            small: 1,
            whole: 2,
            huge: 3,
            real: 4.0,
            wide: 5.0,
            is_on: true,
            letter: 'a',
            text: "b".to_owned(),
            name: "c".into(),
            file: "d".into(),
            some: None,
            odd: NonZeroU8::MIN,
            time: Duration::from_secs(9),
            range: 0.0..1.0,
            span: 1..=2,
            pair: (1.5, 2),
            place: Vec3::new(1.0, 2.0, 3.0),
            choice: Choice::default(),
            picture: Handle::default(),
            drawing: None,
            thing: None,
        }
    }
}

#[derive(Clone, Component, Debug, PartialEq, Reflect)]
#[reflect(Component, Default)]
enum Choice {
    Nothing,
    Size { width: f32, height: f32 },
    Both(f32, u8),
}

impl Default for Choice {
    fn default() -> Self {
        Self::Size {
            width: 1.0,
            height: 2.0,
        }
    }
}

/// One value without a name, which another editor could not read again.
#[derive(Clone, Component, Debug, Default, PartialEq, Reflect)]
#[reflect(Component, Default)]
struct Only(Choice);

#[derive(Clone, Component, Debug, Default, PartialEq, Reflect)]
#[reflect(Component, Default)]
struct Deep(Only, u8);

/// It has no default, so a file has to say all of it.
#[derive(Clone, Component, Debug, PartialEq, Reflect)]
#[reflect(Component)]
struct Strict {
    size: f32,
    count: u8,
}

const EVERY: &str = "wrensmith_loader::values::tests::Every";
const CHOICE: &str = "wrensmith_loader::values::tests::Choice";
const STRICT: &str = "wrensmith_loader::values::tests::Strict";

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .init_asset::<Image>()
        .register_type::<Every>()
        .register_type::<Strict>()
        .register_type::<Only>()
        .register_type::<Deep>()
        .register_type::<Option<Handle<Image>>>();
    app
}

fn files(app: &App) -> Files {
    Files::new(app.world().resource::<AssetServer>().clone())
}

/// Makes a component from its parts, and returns what did not fit.
fn make<T: FromReflect>(app: &App, parts: &[&str]) -> (Option<T>, Vec<String>) {
    let registry = app.world().resource::<AppTypeRegistry>().read();
    let files = files(app);
    let find = |name: &str| {
        (name == "Door")
            .then_some(Entity::from_raw_u32(7))
            .flatten()
    };
    let mut maker = Maker::new(&registry, &files, &find);
    let parts: Vec<_> = parts
        .iter()
        .map(|part| match read_part(part, Limits::default()) {
            Ok(wrensmith_bsn::Part {
                kind: PartKind::Component { path, fields },
                ..
            }) => (path, fields),
            other => panic!("{part}: {other:?}"),
        })
        .collect();
    let name = parts[0].0.type_path();
    let (kind, _) = find_type(&registry, &name).expect("a known type");
    let made = maker.component(kind, &parts, None);
    let made = made.map(|made| T::from_reflect(&*made).expect("the type itself"));
    (made, maker.misfits.into_keys().collect())
}

fn every(app: &App, fields: &str) -> Every {
    let (made, misfits) = make(app, &[&format!("{EVERY} {{ {fields} }}")]);
    assert_eq!(misfits, [""; 0], "{fields}");
    made.expect("a component")
}

/// Returns the only thing that does not fit, and checks that the rest is the default.
fn misfit(app: &App, field: &str) -> String {
    let (made, misfits) = make::<Every>(app, &[&format!("{EVERY} {{ {field} }}")]);
    assert_eq!(made, Some(Every::default()), "{field}");
    let [misfit] = &misfits[..] else {
        panic!("{field}: {misfits:?}");
    };
    misfit.clone()
}

#[test]
fn each_kind_of_value_finds_its_type() {
    let app = app();
    let made = every(
        &app,
        r#"small: 255, whole: -3, huge: 170141183460469231731687303715884105727, real: 1,
        wide: -2.5, is_on: false, letter: 'é', text: "a \"b\"", name: "n", file: "a/b", some: 7,
        odd: 9, range: 1..2.5, span: 3..=4, pair: (0, 1), choice: Choice::Nothing, thing: #Door"#,
    );
    let expected = Every {
        small: 255,
        whole: -3,
        huge: i128::MAX,
        real: 1.0,
        wide: -2.5,
        is_on: false,
        letter: 'é',
        text: "a \"b\"".to_owned(),
        name: "n".into(),
        file: "a/b".into(),
        some: Some(7),
        odd: NonZeroU8::new(9).expect("nine"),
        range: 1.0..2.5,
        span: 3..=4,
        pair: (0.0, 1),
        choice: Choice::Nothing,
        thing: Entity::from_raw_u32(7),
        ..Every::default()
    };
    assert_eq!(made, expected);
    assert_eq!(every(&app, "some: Some(7)").some, Some(7));
    assert_eq!(every(&app, "some: core::option::Option::None").some, None);
}

#[test]
fn what_the_file_leaves_out_stays() {
    let app = app();
    let made = every(&app, "place: glam::Vec3 { y: 9.0 }, pair: (7.0)");
    assert_eq!(made.place, Vec3::new(1.0, 9.0, 3.0));
    assert_eq!(made.pair, (7.0, 2));
    // The same choice keeps its other value, and another one starts anew.
    let size = every(&app, "choice: Choice::Size { height: 9.0 }").choice;
    let (width, height) = (1.0, 9.0);
    assert_eq!(size, Choice::Size { width, height });
    // A later part goes over an earlier one.
    let parts = [
        &format!("{EVERY} {{ small: 7, whole: 8 }}"),
        &format!("{EVERY} {{ whole: 9 }}"),
    ];
    let (made, misfits) = make::<Every>(&app, &parts.map(String::as_str));
    assert_eq!(misfits, [""; 0]);
    let made = made.expect("a component");
    assert_eq!((made.small, made.whole), (7, 9));
}

#[test]
fn a_value_that_does_not_fit_is_left_out_with_its_place() {
    let app = app();
    for (field, words) in [
        ("small: 256", ["small", "`256` does not fit"]),
        ("small: -1", ["small", "`u8`"]),
        ("small: 1.0", ["small", "`u8`"]),
        ("small: \"1\"", ["small", "`u8`"]),
        ("odd: 0", ["odd", "`0` does not fit"]),
        ("is_on: 1", ["is_on", "`bool`"]),
        ("letter: \"ab\"", ["letter", "`char`"]),
        ("range: 1", ["range", "does not fit"]),
        ("range: 1..=2", ["range", "does not fit"]),
        ("range: \"a\"..2", ["range", "does not fit"]),
        ("place: 3", ["place", "`Vec3`"]),
        ("place: glam::Vec3::ONE", ["place", "no choices"]),
        ("place: glam::Vec3 { w: 1.0 }", ["place.w", "no such field"]),
        ("place: glam::Vec3 { x: 'a' }", ["place.x", "`f32`"]),
        ("place: glam::Quat { x: 1.0 }", ["place", "`Vec3`"]),
        ("place: (1.0, 2.0)", ["place", "does not fit"]),
        ("pair: (1.0, 2, 3)", ["pair", "it has 3 values"]),
        ("choice: Choice::Other", ["choice", "Nothing, Size, Both"]),
        (
            "choice: Choice::Both(1.0)",
            ["choice", "a value is missing"],
        ),
        ("choice: Choice::Nothing(1)", ["choice", "no values"]),
        ("choice: Choice::Size(1.0)", ["choice", "have names"]),
        ("choice: Choice::Both { a: 1 }", ["choice", "without names"]),
        ("thing: #Window", ["thing", "`#Window`"]),
        ("picture: 3", ["picture", "Handle"]),
        ("picture: \"#Door\"", ["picture", "no path of a file"]),
        ("@small: 3", ["small", "only a template"]),
        ("none: 3", ["none", "no such field"]),
    ] {
        let misfit = misfit(&app, field);
        for word in words {
            assert!(misfit.contains(word), "{field}: {misfit}");
        }
    }
    let long = format!("text: {}", "9".repeat(30));
    assert!(misfit(&app, &long).len() < 200, "a long value is cut");
}

#[test]
fn a_component_that_does_not_fit_at_all_is_not_there() {
    let app = app();
    for (part, word) in [
        (format!("{CHOICE}::Other"), "no choice `Other`"),
        (format!("{CHOICE}::Both(\"a\", 1)"), "does not fit"),
        (format!("{CHOICE} {{ x: 1 }}"), "a choice has to stand here"),
    ] {
        let (made, misfits) = make::<Choice>(&app, &[&part]);
        assert_eq!(made, None, "{part}");
        assert!(misfits[0].contains(word), "{part}: {misfits:?}");
    }
    let (made, _) = make::<Choice>(&app, &[CHOICE]);
    assert_eq!(made, Some(Choice::default()));
    let strict = |part: &str| make::<Strict>(&app, &[&format!("{STRICT} {part}")]);
    let whole = Strict {
        size: 1.0,
        count: 2,
    };
    assert_eq!(strict("{ size: 1.0, count: 2 }"), (Some(whole), Vec::new()));
    for part in ["", "{ size: 1.0 }", "{ size: 1.0, count: 'a' }", "(1.0, 2)"] {
        let (made, misfits) = strict(part);
        assert_eq!((made, misfits.len()), (None, 1), "{part}");
    }
}

/// Nothing here knows these types. Each one writes itself, as a text or as a number.
#[test]
fn a_type_that_is_one_value_writes_itself() {
    let app = app();
    let registry = app.world().resource::<AppTypeRegistry>().read();
    let first = Every {
        odd: NonZeroU8::MAX,
        name: "1".into(),
        file: "a \"b\".png".into(),
        ..Every::default()
    };
    let odd = write(&registry, &files(&app), &first.odd).expect("it can be written");
    let name = write(&registry, &files(&app), &first.name).expect("it can be written");
    let file = write(&registry, &files(&app), &first.file).expect("it can be written");
    assert_eq!((&*odd, &*name), ("255", "\"1\""));
    let again = every(&app, &format!("odd: {odd}, name: {name}, file: {file}"));
    assert_eq!(again, first);
}

/// The number of a thing means something in one run only, and `Entity` can write itself as one.
#[test]
fn a_thing_is_never_written_as_a_number() {
    #[derive(Default, Reflect)]
    #[reflect(Default)]
    struct Deep {
        to: Vec<Entity>,
        pair: (u8, Option<Entity>),
    }
    let mut app = app();
    app.register_type::<Deep>().register_type::<Entity>();
    let thing = app.world_mut().spawn_empty().id();
    let registry = app.world().resource::<AppTypeRegistry>().read();
    let files = files(&app);
    assert_eq!(write(&registry, &files, &thing), None);
    assert_eq!(write(&registry, &files, &Entity::PLACEHOLDER), None);
    assert_eq!(write(&registry, &files, &(1_u8, Some(thing))), None);
    let every = Every {
        thing: Some(thing),
        ..Every::default()
    };
    assert_eq!(write(&registry, &files, &every), None);
    let deep = Deep {
        to: vec![thing],
        pair: (1, Some(thing)),
    };
    assert_eq!(write(&registry, &files, &deep.pair), None);
    assert_eq!(write(&registry, &files, &deep), None);
}

/// Bevy offers the seconds of a length of time only to its reader.
#[test]
fn a_length_of_time_reads_and_writes() {
    let app = app();
    let registry = app.world().resource::<AppTypeRegistry>().read();
    for time in [
        Duration::ZERO,
        Duration::from_millis(1500),
        Duration::MAX,
        Duration::from_nanos(1),
    ] {
        let text = write(&registry, &files(&app), &time).expect("it can be written");
        assert_eq!(every(&app, &format!("time: {text}")).time, time, "{text}");
    }
    for wrong in [
        "core::time::Duration { secs: 1 }",
        "core::time::Duration { secs: -1, nanos: 0 }",
        "core::time::Duration { secs: 1, nanos: \"a\" }",
        "core::time::Duration(1)",
        "1.5",
    ] {
        let misfit = misfit(&app, &format!("time: {wrong}"));
        assert!(misfit.contains("time"), "{misfit}");
    }
}

/// What the engine writes for an edit means the same when it is read.
#[test]
fn a_value_that_is_written_reads_the_same() {
    let app = app();
    let registry = app.world().resource::<AppTypeRegistry>().read();
    let first = Every {
        real: -1.0e20,
        wide: 1.0e-7,
        text: "a \"b\" \\ \n é".to_owned(),
        choice: Choice::Both(0.1, 3),
        some: Some(2),
        ..Every::default()
    };
    let choice = write(&registry, &files(&app), &first.choice).expect("it can be written");
    let real = write(&registry, &files(&app), &first.real).expect("it can be written");
    let wide = write(&registry, &files(&app), &first.wide).expect("it can be written");
    let text = write(&registry, &files(&app), &first.text).expect("it can be written");
    let some = write(&registry, &files(&app), &first.some).expect("it can be written");
    let place = write(&registry, &files(&app), &first.place).expect("it can be written");
    assert_eq!(place, "glam::Vec3 { x: 1.0, y: 2.0, z: 3.0 }");
    let again = every(
        &app,
        &format!("choice: {choice}, real: {real}, wide: {wide}, text: {text}, some: {some}"),
    );
    assert_eq!(again, first);
    assert_eq!(write(&registry, &files(&app), &f32::NAN), None);
    assert_eq!(
        write(&registry, &files(&app), &vec![1_u8]),
        None,
        "a scene has no lists"
    );
}

#[test]
fn a_value_without_a_name_is_written_so_that_it_reads_the_same() {
    let app = app();
    let registry = app.world().resource::<AppTypeRegistry>().read();
    let size = Choice::Size {
        width: 3.0,
        height: 4.5,
    };
    for choice in [Choice::Nothing, Choice::Both(1.5, 2), size] {
        let only = Only(choice);
        let text = write(&registry, &files(&app), &only).expect("it can be written");
        assert!(!text.contains("0:"), "{text}");
        assert_eq!(make(&app, &[&text]), (Some(only.clone()), vec![]), "{text}");
        let deep = Deep(only, 7);
        let text = write(&registry, &files(&app), &deep).expect("it can be written");
        assert_eq!(make(&app, &[&text]), (Some(deep), vec![]), "{text}");
    }
}
