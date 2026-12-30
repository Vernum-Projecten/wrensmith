// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use bevy::asset::Assets;
use bevy::camera::visibility::RenderLayers;
use bevy::ecs::hierarchy::ChildOf;
use bevy::math::{Vec2, Vec3};
use bevy::mesh::{Mesh, Mesh3d};
use bevy::prelude::Cuboid;
use bevy::transform::components::Transform;
use wrensmith_link::message::{
    Button, HelperKind, NamedKey, Point, Refusal, Select, SelectHow, SelectWhat, ViewChange,
};

use crate::questions::{change_view, select_things};
use crate::scene::{self, KnownTypes, split_done};
use crate::tools::table::{SIZE, Table, button, camera, key, shift, thing, to};

const LAMP: &str = "bevy_light::point_light::PointLight";

/// One cube behind the other, one beside them, and a lamp.
fn table() -> Table {
    let things = [
        camera(),
        thing("Front", [0.0, 0.0, 0.0], ""),
        thing("Back", [0.0, 0.0, -3.0], ""),
        thing("Side", [3.0, 0.0, 0.0], ""),
        format!("{} {LAMP}", thing("Lamp", [-3.0, 2.0, 0.0], "")),
    ];
    Table::with(&things, &["Front", "Back", "Side"])
}

fn click(table: &mut Table, at: Vec2) {
    table.drag(Button::Left, &[at]);
}

#[test]
fn a_click_selects_and_the_next_one_finds_what_is_behind() {
    let mut table = table();
    let middle = SIZE / 2.0;
    click(&mut table, middle);
    assert_eq!(table.selected(), ["Front"]);
    click(&mut table, middle + Vec2::X);
    assert_eq!(table.selected(), ["Back"]);
    click(&mut table, middle);
    assert_eq!(table.selected(), ["Front"], "it starts again");
    click(&mut table, Vec2::new(5.0, 5.0));
    assert!(table.selected().is_empty(), "there is nothing");
    assert_eq!(table.steps(), 0, "a selection is no edit");
    table.rest();
}

#[test]
fn shift_selects_one_after_the_other() {
    let mut table = table();
    click(&mut table, SIZE / 2.0);
    let side = table.in_view(Vec3::new(3.0, 0.0, 0.5));
    table.hear(&[shift(true)]);
    click(&mut table, side);
    assert_eq!(table.selected(), ["Front", "Side"]);
    click(&mut table, side);
    assert_eq!(table.selected(), ["Front"]);
    click(&mut table, Vec2::new(5.0, 5.0));
    assert_eq!(
        table.selected(),
        ["Front"],
        "a click beside changes nothing"
    );
}

#[test]
fn a_box_finds_what_stands_behind_too() {
    let mut table = table();
    let (from, to_) = (SIZE / 2.0 - 80.0, SIZE / 2.0 + 80.0);
    table.drag(Button::Left, &[from, SIZE / 2.0, to_]);
    let mut found = table.selected();
    found.sort();
    assert_eq!(found, ["Back", "Front"]);
    // Also from the other corner, and until Escape.
    let everything = [SIZE - 2.0, Vec2::splat(2.0)];
    table.hear(&[to(everything[0]), button(Button::Left, true)]);
    table.hear(&[to(everything[1])]);
    table.hear(&[key(
        wrensmith_link::message::Key::Named(NamedKey::Escape),
        true,
    )]);
    table.hear(&[button(Button::Left, false)]);
    assert_eq!(table.selected().len(), 2, "Escape takes it back");
    table.drag(Button::Left, &everything);
    assert_eq!(
        table.selected().len(),
        4,
        "the lamp too: {:?}",
        table.selected()
    );
    table.rest();
}

#[test]
fn a_part_of_a_model_selects_its_thing() {
    let mut table = table();
    let side = table.entity(table.thing("Side"));
    let world = table.app.world_mut();
    let mesh = world.resource_mut::<Assets<Mesh>>();
    let mesh = mesh.into_inner().add(Cuboid::from_length(0.5));
    let part = world
        .spawn((
            Mesh3d(mesh),
            Transform::from_xyz(0.0, 2.0, 0.0),
            ChildOf(side),
        ))
        .id();
    table.rounds(3);
    let at = table.in_view(Vec3::new(3.0, 2.0, 0.25));
    click(&mut table, at);
    assert_eq!(table.selected(), ["Side"]);
    let is_outlined = |table: &Table| {
        let layers = table.app.world().get::<RenderLayers>(part);
        layers.is_some_and(|layers| layers.intersects(&RenderLayers::layer(30)))
    };
    table.rounds(1);
    assert!(is_outlined(&table), "the outline goes around the part too");
    click(&mut table, Vec2::new(5.0, 5.0));
    table.rounds(1);
    assert!(!is_outlined(&table));
    assert!(
        table.app.world().get::<RenderLayers>(part).is_none(),
        "as it was"
    );
}

#[test]
fn a_lamp_is_found_by_its_mark() {
    let mut table = table();
    let at = table.in_view(Vec3::new(-3.0, 2.0, 0.0)) + 5.0;
    click(&mut table, at);
    assert_eq!(table.selected(), ["Lamp"]);
    click(&mut table, Vec2::new(5.0, 5.0));
    let hide = ViewChange::Helper {
        kind: HelperKind::Lights,
        shown: false,
    };
    change_view(table.app.world_mut(), &[hide]).expect("it hides");
    click(&mut table, at);
    assert!(table.selected().is_empty(), "its mark is hidden");
}

#[test]
fn what_is_gone_is_not_selected_any_more() {
    let mut table = table();
    table.select(&["Front", "Side"]);
    let front = table.thing("Front");
    let path = table.path.clone();
    let world = table.app.world_mut();
    let types = KnownTypes::of(world);
    let things = vec![front];
    let remove = vec![wrensmith_scene::Edit::Remove { things }];
    let remove = wrensmith_scene::Command::new(wrensmith_scene::Author::Person, remove);
    let done = scene::edit(world, &path, |opened| {
        let done = opened.scene.run_knowing(&remove, &types)?;
        Ok::<_, wrensmith_scene::CommandError>(((), split_done(done).1))
    });
    assert!(matches!(done, Some(Ok(()))));
    assert_eq!(table.selected(), ["Side"]);
}

#[test]
fn everything_the_other_way_round_and_nothing() {
    let mut table = table();
    table.select(&["Front"]);
    let mut ask = |what, how| {
        let scene = table.path.clone();
        let question = Select { scene, what, how };
        let found = select_things(table.app.world_mut(), question).expect("it selects");
        found.things.len()
    };
    let all = ask(SelectWhat::All, SelectHow::Only);
    assert!(all >= 5, "only {all}");
    assert_eq!(ask(SelectWhat::All, SelectHow::Switch), 0);
    assert_eq!(ask(SelectWhat::All, SelectHow::Switch), all);
    assert_eq!(ask(SelectWhat::Things(Vec::new()), SelectHow::Only), 0);
    let at = Point::new(SIZE.x, SIZE.y).expect("a place");
    assert_eq!(ask(SelectWhat::At(at), SelectHow::Only), 1, "in pixels");
    let nobody = wrensmith_link::message::ThingNumber(u64::MAX);
    let question = Select {
        scene: table.path.clone(),
        what: SelectWhat::Things(vec![nobody]),
        how: SelectHow::Only,
    };
    let refused = select_things(table.app.world_mut(), question);
    assert_eq!(refused, Err(Refusal::NoSuchThing));
}

/// Something that only holds a place, a lamp and a camera, each also inside something hidden.
fn signs() -> String {
    let hidden = "bevy_camera::visibility::Visibility::Hidden";
    let three = |end: &str, y: f32| {
        [
            thing(&format!("Empty{end}"), [-3.0, y, 0.0], ""),
            format!("{} {LAMP}", thing(&format!("Lamp{end}"), [0.0, y, 0.0], "")),
            format!(
                "{} bevy_camera::components::Camera3d",
                thing(&format!("Eye{end}"), [3.0, y, 0.0], "")
            ),
        ]
        .join(" -- ")
    };
    let holder = thing("Holder", [0.0; 3], &three("Inside", -2.0));
    let all = [camera(), three("", 2.0), format!("{holder} {hidden}")];
    format!("bevy_ecs::hierarchy::Children [ {} ]", all.join(" -- "))
}

#[test]
fn everything_without_a_body_has_a_mark_also_after_opening_again() {
    let mut table = Table::with(&[camera()], &[]);
    let path = table.path.clone();
    let other = wrensmith_link::message::PathInProject::try_from("assets/b.bsn".to_owned());
    let other = other.expect("a path");
    let everything = [Vec2::splat(2.0), SIZE - 2.0];
    let open = |table: &mut Table| {
        scene::add(table.app.world_mut(), scene::opened(&path, &signs()));
        table.rounds(4);
    };
    open(&mut table);
    for how in 0..3 {
        match how {
            0 => {}
            1 => {
                scene::close(table.app.world_mut(), &path).expect("it was open");
                table.rounds(2);
                open(&mut table);
            }
            _ => {
                scene::add(table.app.world_mut(), scene::opened(&other, "#Nothing"));
                table.rounds(4);
                assert!(scene::show_open(table.app.world_mut(), &path));
                table.rounds(4);
            }
        }
        // Nothing hidden is found, neither by a box nor by a click.
        table.drag(Button::Left, &everything);
        let mut found = table.selected();
        found.sort();
        assert_eq!(found, ["Empty", "Eye", "Lamp"], "{how}");
        for (name, x) in [("Empty", -3.0), ("Lamp", 0.0), ("Eye", 3.0)] {
            let at = table.in_view(Vec3::new(x, 2.0, 0.0));
            click(&mut table, at);
            assert_eq!(table.selected(), [name]);
            let at = table.in_view(Vec3::new(x, -2.0, 0.0));
            click(&mut table, at);
            assert!(table.selected().is_empty(), "{name} is hidden");
        }
    }
    let hide = ViewChange::Helper {
        kind: HelperKind::Empty,
        shown: false,
    };
    change_view(table.app.world_mut(), &[hide]).expect("it hides");
    let at = table.in_view(Vec3::new(-3.0, 2.0, 0.0));
    click(&mut table, at);
    assert!(table.selected().is_empty(), "its mark is hidden");
    table.rest();
}

#[test]
fn a_hidden_thing_is_not_found() {
    let hidden = "bevy_camera::visibility::Visibility::Hidden";
    let things = [
        camera(),
        format!("{} {hidden}", thing("Front", [0.0; 3], "")),
        thing("Back", [0.0, 0.0, -3.0], ""),
    ];
    let mut table = Table::with(&things, &["Front", "Back"]);
    click(&mut table, SIZE / 2.0);
    assert_eq!(table.selected(), ["Back"]);
    table.drag(Button::Left, &[Vec2::splat(2.0), SIZE - 2.0]);
    assert_eq!(table.selected(), ["Back"]);
}
