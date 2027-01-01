// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the inspector asks about a thing in the view.

use bevy::ecs::component::Component;
use bevy::ecs::reflect::ReflectComponent;
use bevy::reflect::Reflect;
use bevy::reflect::std_traits::ReflectDefault;
use wrensmith_link::app::AskError;
use wrensmith_link::message::{
    PartFrom, PartNow, ReadValues, Refusal, ThingNumber, ThingValues, ValueNow, WhyLeftOut,
};

use super::copy::Held;
use crate::desk::{Desk, Outcome, Room, scene};

const PLACE: &str = "bevy_transform::components::transform::Transform";
const IN_WORLD: &str = "bevy_transform::components::global_transform::GlobalTransform";
const HOUSE: &str = "wrensmith_engine::questions::tests::values::village::House";

/// The engine keeps what starts with its own name to itself, and here the game is a part of it.
mod village {
    use super::*;

    #[derive(Component, Default, Reflect)]
    #[reflect(Component, Default)]
    pub(super) struct House {
        pub(super) height: f32,
        pub(super) rooms: u8,
    }
}

fn read(desk: &mut Desk, held: &Held, thing: u64) -> Result<ThingValues, AskError> {
    desk.ask(ReadValues {
        scene: scene(),
        version: held.version,
        thing: ThingNumber(thing),
    })
}

fn part<'v>(values: &'v ThingValues, name: &str) -> &'v PartNow {
    let mut parts = values.parts.iter();
    parts
        .find(|part| part.name.as_str() == name)
        .unwrap_or_else(|| panic!("no {name}"))
}

fn first(value: &ValueNow) -> &ValueNow {
    match value {
        ValueNow::Fields(fields) => &fields[0],
        other => panic!("{other:?}"),
    }
}

fn one(text: &str) -> ValueNow {
    ValueNow::One(text.into())
}

#[test]
fn a_thing_tells_every_value_with_what_its_file_leaves_out() -> Outcome {
    let room = Room::with("")?;
    let mut desk = room.start_empty()?;
    desk.app.register_type::<village::House>();
    let held = Held::new(&format!(
        "#Door {PLACE} {{ translation: glam::Vec3 {{ x: 2.0 }} }} {HOUSE} {{ rooms: 3, floors: 2 }} \
         village::Gone {{ size: 1 }} @village::Plan\n"
    ))?;
    held.show(&mut desk)?;
    let values = read(&mut desk, &held, 1)?;
    let place = part(&values, PLACE);
    assert_eq!(place.from, PartFrom::File);
    let ValueNow::Fields(fields) = &place.value else {
        panic!("{place:?}");
    };
    let moved = ValueNow::Fields(vec![one("2.0"), one("0.0"), one("0.0")]);
    assert_eq!(fields[0], moved);
    assert_eq!(fields[2], ValueNow::Fields(vec![one("1.0"); 3]), "left out");
    let house = part(&values, HOUSE);
    assert_eq!(house.value, ValueNow::Fields(vec![one("0.0"), one("3")]));
    let brought = part(&values, IN_WORLD);
    assert_eq!(brought.from, PartFrom::Parts(vec![PLACE.into()]));
    let left_out: Vec<_> = values
        .left_out
        .iter()
        .map(|part| (part.name.as_str(), part.why))
        .collect();
    assert_eq!(
        left_out,
        [
            ("village::Gone", WhyLeftOut::UnknownType),
            ("village::Plan", WhyLeftOut::Template)
        ]
    );
    let [misfit] = &values.misfits[..] else {
        panic!("{:?}", values.misfits);
    };
    assert!(misfit.as_str().contains("floors"), "{}", misfit.as_str());
    let text = held.scene.document().write();
    assert!(text.contains("floors: 2") && text.contains("village::Gone { size: 1 }"));
    Ok(())
}

/// Bevy works out the place in the world after the edit, and the answer waits for that.
#[test]
fn the_values_after_an_edit_have_what_follows_from_it() -> Outcome {
    let room = Room::with("")?;
    let mut desk = room.start_empty()?;
    let mut held = Held::new(&format!("#Door {PLACE}\n"))?;
    held.show(&mut desk)?;
    let old = held.version;
    let change = held.set(1, PLACE, "translation", "Vec3 { x: 4.0 }");
    desk.ask(change)?;
    let values = read(&mut desk, &held, 1)?;
    assert_eq!(first(first(&part(&values, PLACE).value)), &one("4.0"));
    let in_world = deep(&part(&values, IN_WORLD).value);
    assert!(in_world.contains(&"4.0".to_owned()), "{in_world:?}");
    let stale = desk.ask(ReadValues {
        scene: scene(),
        version: old,
        thing: ThingNumber(1),
    });
    assert_eq!(stale, Err(AskError::Refused(Refusal::OtherVersion)));
    let gone = read(&mut desk, &held, 99);
    assert_eq!(gone, Err(AskError::Refused(Refusal::NoSuchThing)));
    Ok(())
}

/// Returns every single value, because a text of the project does not show itself in a log.
fn deep(value: &ValueNow) -> Vec<String> {
    match value {
        ValueNow::One(text) => vec![text.as_str().to_owned()],
        ValueNow::Fields(all) | ValueNow::Choice { values: all, .. } => {
            all.iter().flat_map(deep).collect()
        }
        _ => Vec::new(),
    }
}
