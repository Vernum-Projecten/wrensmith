// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Things inside one without a place, which gets its place later.

use bevy::asset::Assets;
use bevy::ecs::name::Name;
use bevy::ecs::world::World;
use bevy::math::Vec3;
use bevy::transform::components::{GlobalTransform, Transform};
use bevy::world_serialization::WorldAsset;
use wrensmith_scene::Edit;

use super::bases::{Both, NEST, STANDS};
use super::{CHILDREN, MODEL, TRANSFORM, model, named, open, run};
use crate::desk::Outcome;
use crate::tools::{Aside, Group, Shift};

fn place_for(both: &Both, name: &str) -> Edit {
    Edit::AddPart {
        things: vec![named(&both.view, name)],
        part: TRANSFORM.to_owned(),
    }
}

/// Random tries at night found this one. What the link points to goes, so its thing is made again.
#[test]
fn another_scene_that_is_made_again_gets_its_place_later() -> Outcome {
    let text = "#Out CHILDREN [ #In :\"nest.bsn\" Link(#Gone) CHILDREN [ #Gone ] ]";
    let mut both = Both::new(&[("a.bsn", text), ("nest.bsn", NEST)])?;
    both.run(Edit::Remove {
        things: vec![named(&both.view, "Gone")],
    })?;
    both.check()?;
    both.run(place_for(&both, "Out"))?;
    both.check()
}

/// The place in the world is only for the view. What a drag writes comes from the document.
#[test]
fn a_thing_that_is_made_again_gets_its_place_later() -> Outcome {
    let text = "#Out CHILDREN [ #Middle Transform CHILDREN [
        #In Transform { translation: glam::Vec3 { z: 1.0 } } Link(#Gone) -- #Gone
    ] ]";
    let mut both = Both::new(&[("a.bsn", text)])?;
    both.run(Edit::Remove {
        things: vec![named(&both.view, "Gone")],
    })?;
    both.run(place_for(&both, "Out"))?;
    let things = [named(&both.view, "In")];
    let places = |both: &Both| {
        let group = Group::of(both.view.world(), &things, &Aside::new());
        group.map(|group| group.places(Shift::Move(Vec3::X)))
    };
    let [place] = &places(&both).ok_or("a group")?[..] else {
        return Err("one place".into());
    };
    assert_eq!(place.translation, Some([1.0, 0.0, 1.0]));
    both.check()
}

/// Bevy keeps this one, because it works out a place only with a `Transform`.
#[test]
fn a_place_in_the_world_that_the_file_says_stays() -> Outcome {
    let text = format!(
        "#Alone {STANDS} -- #Out {STANDS} CHILDREN [
            #In Transform {STANDS} CHILDREN [ #Deep {STANDS} Transform ]
        ]"
    );
    let mut both = Both::new(&[("a.bsn", &text)])?;
    both.check()?;
    both.run(Edit::Rename {
        thing: named(&both.view, "Alone"),
        name: Some("Other".to_owned()),
    })?;
    both.check()?;
    both.run(place_for(&both, "Out"))?;
    both.check()?;
    both.run(Edit::RemovePart {
        things: vec![named(&both.view, "Out")],
        part: TRANSFORM.to_owned(),
    })?;
    both.check()
}

/// A model comes when Bevy has time for it, and then nobody of us looks at it.
#[test]
fn a_model_that_came_into_a_thing_without_a_place_gets_it_later() -> Outcome {
    let mut both = Both::new(&[("a.bsn", "#First")])?;
    let mut deep = World::new();
    deep.spawn((Name::new("Deep"), Transform::from_xyz(0.0, 0.0, 1.0)));
    let handle = model(&both.view, "deep.model");
    let mut all = both.view.world_mut().resource_mut::<Assets<WorldAsset>>();
    all.insert(&handle, WorldAsset::new(deep))?;
    let text = format!("#Out {CHILDREN} [ #In {MODEL}(\"deep.model\") ]");
    open(&mut both.view, &text);
    let stands = |both: &mut Both| {
        (0..4).for_each(|_| both.view.update());
        let world = both.view.world();
        let mut names = world.try_query::<(&Name, &GlobalTransform)>()?;
        let deep = names.iter(world).find(|(name, _)| name.as_str() == "Deep");
        deep.map(|(_, place)| place.translation().z)
    };
    assert_eq!(stands(&mut both), Some(0.0), "it stands nowhere");
    let edit = place_for(&both, "Out");
    assert!(run(&mut both.view, edit));
    assert_eq!(stands(&mut both), Some(1.0));
    Ok(())
}
