// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Holds `data/bevy/curves.toml` against the curves of Bevy. The app draws them from there, because it has no Bevy.

use std::fmt::Write as _;

use bevy::curve::Curve as _;
use bevy::curve::easing::{EaseFunction, EasingCurve, JumpAt};
use bevy::ecs::component::Component;
use bevy::ecs::reflect::ReflectComponent;
use bevy::reflect::enums::{DynamicEnum, DynamicVariant, VariantInfo};
use bevy::reflect::std_traits::ReflectDefault;
use bevy::reflect::{FromReflect as _, Reflect, TypeInfo, Typed as _};

use super::copy::Held;
use super::values::{edit, read, set};
use crate::desk::{Outcome, Room};

/// Our names for the usual ones, which stand first.
const NAMED: [(&str, &str); 8] = [
    ("Linear", "Straight"),
    ("CubicIn", "Soft start"),
    ("CubicOut", "Soft end"),
    ("CubicInOut", "Soft both"),
    ("BounceOut", "Bounces"),
    ("ElasticOut", "Springs"),
    ("BackOut", "Overshoots"),
    ("Steps", "In steps"),
];

const PARTS: u8 = 32;

fn named(name: &str) -> Option<EaseFunction> {
    match name {
        "Steps" => Some(EaseFunction::Steps(4, JumpAt::End)),
        "Elastic" => Some(EaseFunction::Elastic(50.)),
        _ => EaseFunction::from_reflect(&DynamicEnum::new(name, DynamicVariant::Unit)),
    }
}

#[test]
fn the_ready_curves_go_as_those_of_bevy() -> Outcome {
    let TypeInfo::Enum(all) = EaseFunction::type_info() else {
        return Err("no choice".into());
    };
    let all: Vec<&str> = all.iter().map(VariantInfo::name).collect();
    let others = all
        .iter()
        .filter(|name| NAMED.iter().all(|(it, _)| it != *name));
    let order = NAMED.iter().map(|(name, _)| *name).chain(others.copied());
    // REUSE-IgnoreStart
    let mut wanted = String::from(
        "# SPDX-FileCopyrightText: 2026 Wrensmith contributors\n\
         # SPDX-License-Identifier: MIT OR Apache-2.0\n\n\
         # How each ready curve of Bevy goes, and our name for it, with the usual ones first. A test of the engine prints this file, in\n\
         # `questions/tests/curves.rs`.\n",
    );
    // REUSE-IgnoreEnd
    for name in order {
        let curve = named(name).ok_or_else(|| format!("no curve {name}"))?;
        write!(wanted, "\n[[curve]]\nname = \"{name}\"\n")?;
        let ours = NAMED.iter().find(|(it, _)| *it == name);
        let ours = ours.map_or_else(|| in_words(name), |(_, ours)| (*ours).to_owned());
        writeln!(wanted, "ours = \"{ours}\"")?;
        if let EaseFunction::Steps(..) | EaseFunction::Elastic(_) = curve {
            let values = if name == "Steps" {
                "4, bevy_curve::easing::JumpAt::End"
            } else {
                "50.0"
            };
            writeln!(
                wanted,
                "begins = \"bevy_curve::easing::EaseFunction::{name}({values})\""
            )?;
        }
        let curve = EasingCurve::new(0.0_f32, 1.0, curve);
        let goes = (0..=PARTS).map(|at| {
            let part = curve.sample_clamped(f32::from(at) / f32::from(PARTS));
            // There is no -0 in the file.
            format!("{:.3}", (part * 1000.).round() / 1000. + 0.)
        });
        writeln!(wanted, "goes = [{}]", goes.collect::<Vec<_>>().join(", "))?;
    }
    let found = include_str!("../../../../../data/bevy/curves.toml");
    assert!(
        is_same(found, &wanted),
        "data/bevy/curves.toml has to be this:\n{wanted}"
    );
    Ok(())
}

/// A part of a game, because no component of Bevy has a ready curve.
#[derive(Component, Reflect)]
#[reflect(Component, Default)]
struct Door {
    opens: EaseFunction,
}

impl Default for Door {
    fn default() -> Self {
        Self {
            opens: EaseFunction::SmoothStep,
        }
    }
}

/// The app writes `begins` for a curve with values, and the name for the others.
#[test]
fn bevy_reads_each_curve_as_the_app_writes_it() -> Outcome {
    const DOOR: &str = "wrensmith_engine::questions::tests::curves::Door";
    let room = Room::new()?;
    let mut desk = room.start()?;
    desk.app.register_type::<Door>();
    let mut held = Held::new(&format!("#Door {DOOR}\n"))?;
    held.show(&mut desk)?;
    let list = include_str!("../../../../../data/bevy/curves.toml");
    let value = |line: &'static str, key: &str| line.strip_prefix(key)?.strip_suffix('"');
    let mut count = 0;
    for curve in list.split("[[curve]]").skip(1) {
        let name = curve.lines().find_map(|line| value(line, "name = \""));
        let name = name.ok_or("no name")?;
        let begins = curve.lines().find_map(|line| value(line, "begins = \""));
        let plain = format!("bevy_curve::easing::EaseFunction::{name}");
        let text = begins.unwrap_or(&plain);
        assert_eq!(
            edit(&mut desk, &mut held, set(DOOR, "opens", text))?,
            None,
            "{name}"
        );
        let values = read(&mut desk, &held, 1)?;
        assert_eq!(values.misfits, [], "{name}");
        let world = desk.app.world_mut();
        let door = world.query::<&Door>().single(world)?;
        assert_eq!(Some(door.opens), named(name), "{name}");
        count += 1;
    }
    assert_eq!(count, 39);
    Ok(())
}

/// Makes words of a name, such as `Sine in and out` of `SineInOut`.
fn in_words(name: &str) -> String {
    let mut words = String::new();
    for letter in name.chars() {
        if letter.is_uppercase() && !words.is_empty() {
            words.push(' ');
            words.extend(letter.to_lowercase());
        } else {
            words.push(letter);
        }
    }
    words.replace(" in out", " in and out")
}

/// Another system can count the last digit of a sine in another way.
fn is_same(found: &str, wanted: &str) -> bool {
    let words = |text: &str| -> Vec<String> {
        let words = text.split([' ', ',', '[', ']', '\n', '\r']);
        let words = words.filter(|word| !word.is_empty());
        words.map(ToOwned::to_owned).collect()
    };
    let (found, wanted) = (words(found), words(wanted));
    let is_near = |one: &str, two: &str| {
        let number = |text: &str| text.parse::<f32>().ok();
        let apart = number(one).zip(number(two)).map(|(one, two)| one - two);
        one == two || apart.is_some_and(|apart| apart.abs() < 0.0015)
    };
    let mut pairs = found.iter().zip(&wanted);
    found.len() == wanted.len() && pairs.all(|(one, two)| is_near(one, two))
}
