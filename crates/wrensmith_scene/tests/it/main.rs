// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Tests of the public side of `wrensmith_scene`.

#![expect(
    clippy::expect_used,
    clippy::panic_in_result_fn,
    clippy::unwrap_used,
    reason = "a helper of a test fails it, and a test uses `?` for its setup"
)]

mod commands;
mod document;
mod files;
mod gestures;
mod reading_again;
mod recovery;
mod types;

use wrensmith_scene::{
    Author, Command, CommandError, Done, Edit, Holder, OpenScene, Place, ThingId,
};

type Outcome = Result<(), Box<dyn std::error::Error>>;

/// Finds a thing by its name.
fn named(scene: &OpenScene, name: &str) -> ThingId {
    let document = scene.document();
    let mut all = document.all_things().into_iter();
    let is_it = |thing: &ThingId| {
        let found = document.thing(*thing).and_then(|thing| thing.name());
        found.is_some_and(|found| found.raw() == name)
    };
    all.find(is_it).expect("a thing with this name")
}

fn run(scene: &mut OpenScene, edit: Edit) -> Result<Done, CommandError> {
    scene.run(&Command::new(Author::Person, vec![edit]))
}

fn children_of(thing: ThingId) -> Holder {
    Holder::Thing {
        thing,
        relationship: "Children".to_owned(),
    }
}

fn set(thing: ThingId, part: &str, field: &str, value: &str) -> Edit {
    Edit::SetValue {
        things: vec![thing],
        part: part.to_owned(),
        field: field.parse().expect("a way to a value"),
        value: value.to_owned(),
    }
}

fn paste(place: Place, things: &str) -> Edit {
    Edit::Paste {
        place,
        things: things.to_owned(),
    }
}
