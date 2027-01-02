// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The app holds the scene, and the view follows a copy of it.

use std::fs;
use std::time::Instant;

use bevy::ecs::entity::Entity;
use bevy::ecs::name::Name;
use bevy::ecs::query::With;
use bevy::math::{Quat, Vec3};
use bevy::transform::components::Transform;
use wrensmith_link::app::AskError;
use wrensmith_link::message::{
    ChangeShown, CloseProject, CompleteValues, FindPlacesIn, ForgetScene, FoundPlaces, Refusal,
    SceneText, ShowScene, ThingNumber, ValueInside,
};
use wrensmith_scene::{Author, Command, Edit, OpenScene, ThingId};

use crate::desk::{Desk, LONG, Outcome, Room, scene};

pub(super) const TRANSFORM: &str = "bevy_transform::components::transform::Transform";
pub(super) const CHILDREN: &str = "bevy_ecs::hierarchy::Children";

/// The side of the app: a scene with its list of undo, and the version that the engine has.
pub(super) struct Held {
    pub(super) scene: OpenScene,
    pub(super) version: u64,
}

impl Held {
    pub(super) fn new(text: &str) -> Outcome<Self> {
        let scene = OpenScene::from_file(text)?;
        Ok(Self { scene, version: 0 })
    }

    pub(super) fn show(&self, desk: &mut Desk) -> Result<(), AskError> {
        for piece in self.pieces() {
            desk.ask(piece)?;
        }
        Ok(())
    }

    pub(super) fn pieces(&self) -> Vec<ShowScene> {
        let pieces = self.scene.document().hand_over();
        let mut more = u32::try_from(pieces.len()).expect("few pieces");
        let mut all = Vec::new();
        for (at, piece) in (0..).zip(pieces) {
            more -= 1;
            all.push(ShowScene {
                scene: scene(),
                version: self.version,
                at,
                more,
                piece: piece.into_bytes().into(),
            });
        }
        all
    }

    pub(super) fn change(
        &mut self,
        change: impl FnOnce(&mut OpenScene) -> wrensmith_scene::Done,
    ) -> ChangeShown {
        let done = change(&mut self.scene);
        self.version += 1;
        let change = self.scene.document().hand_over_change(&done);
        ChangeShown {
            scene: scene(),
            from: self.version - 1,
            to: self.version,
            change: change.into_bytes().into(),
        }
    }

    /// Sets one value of a thing.
    pub(super) fn set(&mut self, thing: u64, part: &str, field: &str, value: &str) -> ChangeShown {
        let edit = Edit::SetValue {
            things: vec![ThingId::from_number(thing)],
            part: part.to_owned(),
            field: field.parse().expect("a way"),
            value: value.to_owned(),
        };
        let command = Command::new(Author::Person, vec![edit]);
        self.change(|scene| scene.run(&command).expect("an edit"))
    }

    fn duplicate_first(&mut self) -> ChangeShown {
        let first = self.scene.document().all_things()[0];
        let edit = Edit::Duplicate {
            things: vec![first],
        };
        let command = Command::new(Author::Person, vec![edit]);
        self.change(|scene| scene.run(&command).expect("an edit"))
    }
}

/// Returns the names of the things in the world.
pub(super) fn names(desk: &mut Desk) -> Vec<String> {
    let world = desk.app.world_mut();
    let mut names = world.query_filtered::<&Name, With<Transform>>();
    let mut names: Vec<String> = names.iter(world).map(ToString::to_string).collect();
    names.sort();
    names
}

#[test]
fn the_view_follows_the_scene_of_the_app() -> Outcome {
    let room = Room::new()?;
    let mut desk = room.start()?;
    let mut held = Held::new(&format!("#Door {TRANSFORM}\n"))?;
    held.show(&mut desk)?;
    assert_eq!(names(&mut desk), ["Door"]);
    let change = held.duplicate_first();
    desk.ask(change)?;
    assert_eq!(names(&mut desk), ["Door", "Door2"]);
    let undo = held.change(|scene| scene.undo().expect("a list").expect("a step"));
    desk.ask(undo)?;
    assert_eq!(names(&mut desk), ["Door"]);
    desk.ask(ForgetScene { scene: scene() })?;
    assert_eq!(names(&mut desk).len(), 0);
    // It works too when nothing is there.
    desk.ask(ForgetScene { scene: scene() })?;
    Ok(())
}

#[test]
fn a_copy_with_another_version_asks_for_the_whole_scene() -> Outcome {
    let other = Err(AskError::Refused(Refusal::OtherVersion));
    let room = Room::new()?;
    let mut desk = room.start()?;
    let mut held = Held::new(&format!("#Door {TRANSFORM}\n"))?;
    let first = held.duplicate_first();
    assert_eq!(
        desk.ask(first.clone()).map(drop),
        other,
        "nothing is in the view"
    );
    held.show(&mut desk)?;
    assert_eq!(desk.ask(first).map(drop), other, "it has that already");
    let _lost = held.duplicate_first();
    let next = held.duplicate_first();
    assert_eq!(desk.ask(next).map(drop), other, "one is missing");
    assert_eq!(names(&mut desk).len(), 2, "the picture stays");
    held.show(&mut desk)?;
    assert_eq!(names(&mut desk).len(), 4);
    let mut broken = held.duplicate_first();
    broken.change = vec![1, 2, 3].into();
    assert_eq!(desk.ask(broken).map(drop), other);
    let next = held.duplicate_first();
    assert_eq!(desk.ask(next).map(drop), other, "nobody knows what it has");
    held.show(&mut desk)?;
    assert_eq!(names(&mut desk).len(), 6);
    Ok(())
}

/// Whatever a system of a game does to the world, the scene of the app does not hear of it.
#[test]
fn what_a_game_does_to_its_world_does_not_break_the_copy() -> Outcome {
    let room = Room::new()?;
    let mut desk = room.start()?;
    let mut held = Held::new(&format!("#Door {TRANSFORM}\n--\n#Wall {TRANSFORM}\n"))?;
    held.show(&mut desk)?;
    let world = desk.app.world_mut();
    let mut things = world.query_filtered::<Entity, With<Name>>();
    let things: Vec<Entity> = things.iter(world).collect();
    world.despawn(things[0]);
    let change = held.duplicate_first();
    desk.ask(change)?;
    held.show(&mut desk)?;
    assert_eq!(names(&mut desk), ["Door", "Door2", "Wall"]);
    Ok(())
}

#[test]
fn the_types_complete_a_value_that_the_file_leaves_out() -> Outcome {
    let room = Room::new()?;
    let mut desk = room.start()?;
    let value = |part: &str, field: &str| ValueInside {
        parts: vec![part.into()],
        field: field.into(),
        outer: 1,
        value: Some("2.0".into()),
        thing: None,
        part: part.into(),
    };
    let values = vec![
        value(TRANSFORM, "translation.x"),
        value("village::Size", "width.x"),
        value(TRANSFORM, "translation..x"),
    ];
    let completed = desk
        .ask(CompleteValues {
            values,
            scene: None,
        })?
        .values;
    let texts: Vec<_> = completed
        .iter()
        .map(|it| it.as_ref().map(SceneText::as_str))
        .collect();
    assert_eq!(texts, [Some("glam::Vec3 { x: 2.0 }"), None, None]);
    Ok(())
}

/// The app can fail to send one, and half a scene would look like a whole one.
#[test]
fn a_scene_without_one_of_its_pieces_is_not_shown() -> Outcome {
    let room = Room::new()?;
    let mut desk = room.start()?;
    let long = "x".repeat(400_000);
    let things: Vec<String> = (0..10)
        .map(|at| format!("#Thing{at} {TRANSFORM} village::Sign(\"{long}\")"))
        .collect();
    let held = Held::new(&things.join("\n--\n"))?;
    let pieces = held.pieces();
    assert!(pieces.len() > 3, "{}", pieces.len());
    let door = Held::new(&format!("#Door {TRANSFORM}\n"))?;
    for lost in 0..pieces.len() {
        door.show(&mut desk)?;
        let mut last = None;
        for (at, piece) in pieces.iter().enumerate() {
            if at != lost {
                last = Some(desk.ask(piece.clone()).map(drop));
            }
        }
        if lost + 1 < pieces.len() {
            let other = Err(AskError::Refused(Refusal::OtherVersion));
            assert_eq!(last, Some(other), "{lost}");
        }
        assert_eq!(names(&mut desk), ["Door"], "{lost}");
    }
    // What is left over does not get into the next scene.
    door.show(&mut desk)?;
    held.show(&mut desk)?;
    assert_eq!(names(&mut desk).len(), 10);
    // Pieces of two versions do not go together.
    desk.ask(pieces[0].clone())?;
    let mut other = pieces[1].clone();
    other.version += 1;
    let refused = Err(AskError::Refused(Refusal::OtherVersion));
    assert_eq!(desk.ask(other).map(drop), refused);
    Ok(())
}

#[test]
fn the_view_is_empty_after_its_project_closed() -> Outcome {
    let room = Room::new()?;
    let mut desk = room.start()?;
    let mut held = Held::new(&format!("#Door {TRANSFORM}\n"))?;
    held.show(&mut desk)?;
    desk.ask(CloseProject::default())?;
    assert_eq!(names(&mut desk).len(), 0);
    let change = held.duplicate_first();
    let other = Err(AskError::Refused(Refusal::OtherVersion));
    assert_eq!(desk.ask(change).map(drop), other);
    Ok(())
}

/// Another thread reads it, and the thing that starts from it is made when it is there.
#[test]
fn a_scene_in_the_scene_of_the_app_is_shown_when_it_is_read() -> Outcome {
    let room = Room::new()?;
    let nest = room.game().join("assets/nest.bsn");
    fs::write(nest, format!("#Egg {TRANSFORM}"))?;
    let mut desk = room.start()?;
    Held::new(&format!("#Top {TRANSFORM} {CHILDREN} [ :\"nest.bsn\" ]"))?.show(&mut desk)?;
    let start = Instant::now();
    while names(&mut desk) != ["Egg", "Top"] {
        assert!(start.elapsed() < LONG, "only {:?}", names(&mut desk));
        desk.round();
    }
    Ok(())
}

/// As `set_parent_in_place` of Bevy.
#[test]
fn a_thing_that_goes_into_another_one_stays_where_it_is() -> Outcome {
    let room = Room::new()?;
    let mut desk = room.start()?;
    let held = Held::new(&format!(
        "#Cart {TRANSFORM} {{ translation: glam::Vec3 {{ x: 10.0 }}, \
         rotation: glam::Quat {{ x: 0.0, y: 0.70710677, z: 0.0, w: 0.70710677 }}, \
         scale: glam::Vec3 {{ x: 2.0, y: 2.0, z: 2.0 }} }}\n--\n\
         #Box {TRANSFORM} {{ translation: glam::Vec3 {{ x: 1.0, y: 2.0, z: 3.0 }} }}\n"
    ))?;
    held.show(&mut desk)?;
    let mut ask = |version| {
        desk.ask(FindPlacesIn {
            scene: scene(),
            version,
            things: vec![ThingNumber(2)],
            inside: Some(ThingNumber(1)),
            in_a_new_one: false,
        })
    };
    let found = ask(held.version)?.places;
    let [place] = &found[..] else {
        return Err("one place".into());
    };
    let cart = Transform::from_xyz(10.0, 0.0, 0.0)
        .with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2))
        .with_scale(Vec3::splat(2.0));
    let new = Transform {
        translation: place.translation.ok_or("a place")?.into(),
        rotation: Quat::from_array(place.rotation.ok_or("a turn")?),
        scale: place.scale.ok_or("a scale")?.into(),
    };
    let world = cart * new;
    assert!(
        world
            .translation
            .abs_diff_eq(Vec3::new(1.0, 2.0, 3.0), 1e-3),
        "{world:?}"
    );
    assert!(
        world.rotation.angle_between(Quat::IDENTITY) < 1e-3,
        "{world:?}"
    );
    assert!(world.scale.abs_diff_eq(Vec3::ONE, 1e-3), "{world:?}");
    assert_eq!(ask(7), Err(AskError::Refused(Refusal::OtherVersion)));
    Ok(())
}

/// A turned thing gets slanted edges in one that is scaled unevenly, and nothing has a place in one without a size.
#[test]
fn a_thing_says_when_it_cannot_stay_the_same_inside_another_one() -> Outcome {
    let room = Room::new()?;
    let mut desk = room.start()?;
    let scaled = |name: &str, x: &str| {
        format!("#{name} {TRANSFORM} {{ scale: glam::Vec3 {{ x: {x}, y: 1.0, z: 1.0 }} }}\n--\n")
    };
    let held = Held::new(&format!(
        "{}{}#Box {TRANSFORM} {{ translation: glam::Vec3 {{ x: 3.0 }}, \
         rotation: glam::Quat {{ x: 0.0, y: 0.38268343, z: 0.0, w: 0.9238795 }} }}\n",
        scaled("Long", "3.0"),
        scaled("Flat", "0.0"),
    ))?;
    held.show(&mut desk)?;
    let mut ask = |inside| {
        desk.ask(FindPlacesIn {
            scene: scene(),
            version: held.version,
            things: vec![ThingNumber(3)],
            inside: Some(ThingNumber(inside)),
            in_a_new_one: false,
        })
    };
    let long = ask(1)?;
    assert_eq!(long.slanted, [ThingNumber(3)]);
    let to = long.places.first().and_then(|place| place.translation);
    assert_eq!(to, Some([1.0, 0.0, 0.0]), "it stands at the same place");
    let flat = ask(2)?;
    assert_eq!(flat.lost, [ThingNumber(3)]);
    assert_eq!(flat.places, []);
    Ok(())
}

/// A cart that is moved and turned, with a holder in a holder that both have no `Transform`.
fn cart(inside: &str, beside: &str) -> Outcome<Held> {
    Held::new(&format!(
        "#Cart {TRANSFORM} {{ translation: glam::Vec3 {{ x: 10.0 }}, \
         rotation: glam::Quat {{ x: 0.0, y: 0.70710677, z: 0.0, w: 0.70710677 }} }} {CHILDREN} [\n\
         #Holder {CHILDREN} [ #Inner {CHILDREN} [ {inside} ] ] ]\n--\n{beside}\n"
    ))
}

const BOX: &str = "bevy_transform::components::transform::Transform { translation: glam::Vec3 { x: 1.0, y: 2.0, z: 3.0 } }";

/// Nothing may jump on the way in, and on the way out it is where it was.
#[test]
fn a_thing_goes_through_holders_without_a_transform_and_back() -> Outcome {
    let room = Room::new()?;
    let mut desk = room.start()?;
    let mut held = cart("#Seat", &format!("#Box {BOX}"))?;
    held.show(&mut desk)?;
    let all = held.scene.document().all_things();
    let [holder, inner, the_box] = [1, 2, 4].map(|at| all[at]);
    let ask = |desk: &mut Desk, version, inside: Option<ThingId>, in_a_new_one| {
        desk.ask(FindPlacesIn {
            scene: scene(),
            version,
            things: vec![ThingNumber(the_box.number())],
            inside: inside.map(|it| ThingNumber(it.number())),
            in_a_new_one,
        })
    };
    let first = ask(&mut desk, held.version, Some(holder), true)?;
    assert_eq!(first.without_transform, [ThingNumber(holder.number())]);
    let found = ask(&mut desk, held.version, Some(inner), false)?;
    let without = [inner, holder].map(|it| ThingNumber(it.number()));
    assert_eq!(found.without_transform, without);
    let new = place_of(&found)?;
    let turned = Transform::from_xyz(10.0, 0.0, 0.0)
        .with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2));
    let at = Vec3::new(1.0, 2.0, 3.0);
    let world = turned * new;
    assert!(world.translation.abs_diff_eq(at, 1e-3), "{world:?}");
    assert!(world.rotation.angle_between(Quat::IDENTITY) < 1e-3);
    let middle = turned.transform_point(first.middle.ok_or("a middle")?.into());
    assert!(middle.abs_diff_eq(at, 1e-3), "{middle:?}");

    // A file written by hand can have it in there without them.
    let (to, by) = (new.translation, new.rotation);
    let text = format!(
        "#Box {TRANSFORM} {{ translation: glam::Vec3 {{ x: {:?}, y: {:?}, z: {:?} }}, \
         rotation: glam::Quat {{ x: {:?}, y: {:?}, z: {:?}, w: {:?} }} }}",
        to.x, to.y, to.z, by.x, by.y, by.z, by.w
    );
    held.scene = cart(&text, "#Ground")?.scene;
    held.version += 1;
    held.show(&mut desk)?;
    let the_box = held.scene.document().all_things()[3];
    let out = desk.ask(FindPlacesIn {
        scene: scene(),
        version: held.version,
        things: vec![ThingNumber(the_box.number())],
        inside: None,
        in_a_new_one: false,
    })?;
    assert_eq!(out.without_transform, []);
    let back = place_of(&out)?;
    assert!(back.translation.abs_diff_eq(at, 1e-3), "{back:?}");
    assert!(back.rotation.angle_between(Quat::IDENTITY) < 1e-3);
    Ok(())
}

fn place_of(found: &FoundPlaces) -> Outcome<Transform> {
    let place = found.places.first().ok_or("one place")?;
    let rotation = Quat::from_array(place.rotation.ok_or("a turn")?);
    let at = Vec3::from(place.translation.ok_or("a place")?);
    Ok(Transform::from_translation(at).with_rotation(rotation))
}

/// An ungroup puts the things of the group into the holder that it is in.
#[test]
fn only_what_has_a_place_gives_a_transform_to_what_is_around_it() -> Outcome {
    let room = Room::new()?;
    let mut desk = room.start()?;
    let held = Held::new(&format!(
        "#Holder {CHILDREN} [ #Group {BOX} {CHILDREN} [ #Box {BOX} ] ]\n--\n#Plain\n"
    ))?;
    held.show(&mut desk)?;
    let all = held.scene.document().all_things();
    let [holder, the_box, plain] = [0, 2, 3].map(|at| ThingNumber(all[at].number()));
    let mut ask = |thing, inside| {
        desk.ask(FindPlacesIn {
            scene: scene(),
            version: held.version,
            things: vec![thing],
            inside: Some(inside),
            in_a_new_one: false,
        })
    };
    let out_of_the_group = ask(the_box, holder)?;
    assert_eq!(out_of_the_group.without_transform, [holder]);
    let to = out_of_the_group.places[0].translation;
    assert_eq!(to, Some([2.0, 4.0, 6.0]));
    assert_eq!(ask(plain, holder)?.without_transform, []);
    Ok(())
}

#[test]
fn a_new_group_stands_in_the_middle_of_its_things() -> Outcome {
    let room = Room::new()?;
    let mut desk = room.start()?;
    let held = Held::new(&format!(
        "#One {TRANSFORM} {{ translation: glam::Vec3 {{ x: 1.0, y: 2.0, z: 3.0 }} }}\n--\n\
         #Other {TRANSFORM} {{ translation: glam::Vec3 {{ x: 5.0, y: 2.0, z: 3.0 }} }}\n"
    ))?;
    held.show(&mut desk)?;
    let found = desk.ask(FindPlacesIn {
        scene: scene(),
        version: held.version,
        things: vec![ThingNumber(1), ThingNumber(2)],
        inside: None,
        in_a_new_one: true,
    })?;
    assert_eq!(found.middle, Some([3.0, 2.0, 3.0]));
    let places = found.places.iter().map(|place| place.translation);
    let wanted = [Some([-2.0, 0.0, 0.0]), Some([2.0, 0.0, 0.0])];
    assert_eq!(places.collect::<Vec<_>>(), wanted);
    Ok(())
}
