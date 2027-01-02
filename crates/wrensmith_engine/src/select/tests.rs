// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::sync::mpsc::{Sender, channel};
use std::time::{Duration, Instant};

use bevy::asset::{Asset, AssetServer, Assets, Handle};
use bevy::camera::Projection;
use bevy::camera::visibility::{
    DynamicSkinnedMeshBounds, InheritedVisibility, RenderLayers, Visibility,
};
use bevy::color::{Color, Luminance as _};
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::{ChildOf, Children};
use bevy::ecs::query::With;
use bevy::ecs::system::In;
use bevy::ecs::world::{EntityWorldMut, World};
use bevy::gizmos::transform_gizmo::TransformGizmoFocus;
use bevy::image::Image;
use bevy::math::{Vec2, Vec3};
use bevy::mesh::skinning::SkinnedMesh;
use bevy::mesh::{Mesh, Mesh3d, MeshTag};
use bevy::pbr::{MeshMaterial3d, StandardMaterial};
use bevy::prelude::Cuboid;
use bevy::transform::components::Transform;
use bevy::world_serialization::{WorldAsset, WorldAssetRoot};
use wrensmith_link::message::{
    Button, CameraMove, HandleSpace, HandleTool, HelperKind, HideAndLock, NamedKey, NamedThing,
    Point, Refusal, Select, SelectHow, SelectWhat, ThingMove, ThingNumber, ViewChange, ViewSide,
    WhyUnseen,
};
use wrensmith_scene::Edit;

use super::{Bodies, COLOUR, EDGE, HiddenOrLocked, Marks, Twin, select_at, unseen};
use crate::pace::tests::round;
use crate::questions::{change_view, move_camera, select_things};
use crate::scene;
use crate::tools::table::{SIZE, Table, button, camera, key, shift, thing, to};
use crate::view::ViewCamera;

const LAMP: &str = "bevy_light::point_light::PointLight";

/// One cube behind the other, one beside them, and a lamp.
fn things() -> [String; 5] {
    [
        camera(),
        thing("Front", [0.0, 0.0, 0.0], ""),
        thing("Back", [0.0, 0.0, -3.0], ""),
        thing("Side", [3.0, 0.0, 0.0], ""),
        format!("{} {LAMP}", thing("Lamp", [-3.0, 2.0, 0.0], "")),
    ]
}

fn table() -> Table {
    Table::with(&things(), &["Front", "Back", "Side"])
}

fn click(table: &mut Table, at: Vec2) {
    table.drag(Button::Left, &[at]);
}

#[test]
fn a_click_selects_and_the_next_one_finds_what_is_behind() {
    let mut table = table();
    let before = table.text();
    let middle = SIZE / 2.0;
    click(&mut table, middle);
    assert_eq!(table.selected(), ["Front"]);
    click(&mut table, middle + Vec2::X);
    assert_eq!(table.selected(), ["Back"]);
    click(&mut table, middle);
    assert_eq!(table.selected(), ["Front"], "it starts again");
    click(&mut table, Vec2::new(5.0, 5.0));
    assert!(table.selected().is_empty(), "there is nothing");
    assert_eq!(table.text(), before, "a selection is no edit");
    table.rest();
}

#[test]
fn a_click_for_a_menu_leaves_what_is_selected_there() {
    let mut table = table();
    let at = |table: &mut Table, place| {
        select_at(table.app.world_mut(), place, SelectHow::OnlyIfNew);
        table.selected()
    };
    table.select(&["Front", "Side"]);
    assert_eq!(at(&mut table, SIZE / 2.0), ["Front", "Side"]);
    // What stands behind the nearest thing is not what the person points at.
    table.select(&["Back"]);
    assert_eq!(at(&mut table, SIZE / 2.0), ["Front"]);
    // Two clicks at a place choose it there.
    for chosen in ["Front", "Back"] {
        click(&mut table, SIZE / 2.0);
        assert_eq!(table.selected(), [chosen]);
    }
    assert_eq!(at(&mut table, SIZE / 2.0), ["Back"]);
    let lamp = table.in_view(Vec3::new(-3.0, 2.0, 0.0));
    assert_eq!(at(&mut table, lamp), ["Lamp"]);
    for _ in 0..2 {
        assert_eq!(at(&mut table, SIZE / 2.0), ["Front"]);
    }
    assert_eq!(at(&mut table, Vec2::splat(5.0)), [""; 0]);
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
        let children = table.app.world().get::<Children>(part);
        children.is_some_and(|children| !children.is_empty())
    };
    table.rounds(1);
    assert!(is_outlined(&table), "the outline goes around the part too");
    click(&mut table, Vec2::new(5.0, 5.0));
    table.rounds(1);
    assert!(!is_outlined(&table));
    assert!(
        table.app.world().get::<RenderLayers>(part).is_none(),
        "the part itself stays as it is"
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
    let things = vec![table.thing("Front")];
    table.edits(vec![Edit::Remove { things }]);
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
    all.join(" -- ")
}

#[test]
fn everything_without_a_body_has_a_mark_also_after_opening_again() {
    let mut table = Table::with(&[camera()], &[]);
    let path = table.path.clone();
    let other = wrensmith_link::message::PathInProject::try_from("assets/b.bsn".to_owned());
    let other = other.expect("a path");
    let everything = [Vec2::splat(2.0), SIZE - 2.0];
    let open = |table: &mut Table| {
        table.show(&path, &signs());
    };
    open(&mut table);
    for how in 0..3 {
        match how {
            0 => {}
            1 => {
                scene::forget(table.app.world_mut(), &path);
                table.rounds(2);
                open(&mut table);
            }
            _ => {
                table.show(&other, "#Nothing");
                open(&mut table);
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

/// Hides and locks things by their names.
fn hide_and_lock(table: &mut Table, hidden: &[&str], locked: &[&str]) {
    let numbers = |names: &[&str]| {
        let things = names.iter().map(|name| table.thing(name).number());
        things.map(ThingNumber).collect()
    };
    let question = HideAndLock {
        scene: table.path.clone(),
        hidden: numbers(hidden),
        locked: numbers(locked),
    };
    let world = table.app.world_mut();
    world.resource_mut::<HiddenOrLocked>().set(question);
    table.rounds(2);
}

#[test]
fn what_a_person_hides_or_locks_is_not_found_until_they_take_it_back() {
    let sees = "bevy_camera::visibility::Visibility::Visible";
    let inside = format!("{} {sees}", thing("Inside", [0.0, 0.0, 0.2], ""));
    let things = [
        camera(),
        thing("Front", [0.0; 3], &inside),
        thing("Back", [0.0, 0.0, -3.0], ""),
        format!("{} {LAMP}", thing("Lamp", [-3.0, 2.0, 0.0], "")),
        thing("Empty", [3.0, 2.0, 0.0], ""),
    ];
    let mut table = Table::with(&things, &["Front", "Inside", "Back"]);
    let before = table.text();
    let middle = SIZE / 2.0;
    let everything = [Vec2::splat(2.0), SIZE - 2.0];
    let all = ["Back", "Empty", "Front", "Inside", "Lamp"];
    let found = |table: &mut Table| {
        table.drag(Button::Left, &everything);
        let mut found = table.selected();
        found.sort();
        found
    };
    assert_eq!(found(&mut table), all);
    hide_and_lock(&mut table, &["Front", "Lamp", "Empty"], &[]);
    click(&mut table, middle);
    assert_eq!(table.selected(), ["Back"], "what is inside is hidden too");
    assert_eq!(found(&mut table), ["Back"]);
    hide_and_lock(&mut table, &["Lamp"], &["Front", "Empty"]);
    click(&mut table, middle);
    assert_eq!(table.selected(), ["Back"]);
    assert_eq!(found(&mut table), ["Back"]);
    for name in ["Front", "Inside"] {
        let entity = table.entity(table.thing(name));
        let visible = table.app.world().get::<InheritedVisibility>(entity);
        assert!(visible.is_some_and(|visible| visible.get()), "{name} shows");
    }
    // The tree of the scene can choose what is locked, and the mouse gets no handles for it.
    let world = table.app.world_mut();
    change_view(world, &[ViewChange::Tool(HandleTool::Move)]).expect("a tool");
    let handles = |table: &mut Table| {
        table.select(&["Inside"]);
        table.rounds(2);
        let world = table.app.world_mut();
        let mut handles = world.query_filtered::<(), With<TransformGizmoFocus>>();
        handles.iter(world).count()
    };
    assert_eq!(handles(&mut table), 0);
    hide_and_lock(&mut table, &[], &[]);
    assert_eq!(handles(&mut table), 1);
    assert_eq!(found(&mut table), all);
    assert_eq!(table.text(), before, "the scene knows nothing of it");
    table.rest();
}

/// Begins to read a file, which comes when the test sends it and fails when the test lets go.
fn read<A: Asset>(table: &Table) -> (Handle<A>, Sender<A>) {
    let (send, file) = channel();
    let server = table.app.world().resource::<AssetServer>();
    let shape = server.add_async(async move { file.recv_timeout(Duration::from_secs(60)) });
    (shape, send)
}

/// Whether the thing in the middle can be found, by its body or its mark.
fn is_found(table: &mut Table) -> bool {
    table.rounds(4);
    click(table, SIZE / 2.0);
    let found = !table.selected().is_empty();
    click(table, Vec2::splat(5.0));
    found
}

#[test]
fn a_shape_that_is_still_read_has_no_mark() {
    let table = || Table::with(&[camera(), thing("Box", [0.0; 3], "")], &[]);
    let give = |table: &mut Table, shape: &dyn Fn(&mut EntityWorldMut<'_>)| {
        let entity = table.entity(table.thing("Box"));
        shape(&mut table.app.world_mut().entity_mut(entity));
    };

    let mut waiting = table();
    assert!(is_found(&mut waiting), "nothing is read, and it has a mark");
    let (mesh, file) = read::<Mesh>(&waiting);
    give(&mut waiting, &|thing| {
        thing.insert(Mesh3d(mesh.clone()));
    });
    assert!(!is_found(&mut waiting));
    waiting.rest();
    // Nothing in the world changes, so the view has to notice this by itself.
    drop(file);
    let start = Instant::now();
    while !round(&mut waiting.app) {
        assert!(start.elapsed() < Duration::from_secs(60), "no new picture");
    }
    assert!(is_found(&mut waiting), "a file that failed leaves a mark");
    waiting.rest();

    let mut waiting = table();
    let (model, file) = read::<WorldAsset>(&waiting);
    give(&mut waiting, &|thing| {
        thing.insert(WorldAssetRoot(model.clone()));
    });
    assert!(!is_found(&mut waiting));
    let mut parts = World::new();
    let meshes = waiting.app.world_mut().resource_mut::<Assets<Mesh>>();
    let cube = meshes.into_inner().add(Cuboid::from_length(1.0));
    parts.spawn((Mesh3d(cube), Transform::default(), Visibility::default()));
    file.send(WorldAsset::new(parts)).expect("somebody waits");
    let entity = waiting.entity(waiting.thing("Box"));
    let start = Instant::now();
    loop {
        round(&mut waiting.app);
        let world = waiting.app.world_mut();
        let has_body = world
            .run_system_cached_with(has_body, entity)
            .expect("it runs");
        let has_mark = world
            .run_system_cached_with(has_mark, entity)
            .expect("it runs");
        assert!(!has_mark, "it has a mark for a moment");
        if has_body {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(60), "no model");
    }
    assert!(is_found(&mut waiting));
}

fn has_body(In(of): In<Entity>, bodies: Bodies) -> bool {
    bodies.parts(of).next().is_some()
}

fn has_mark(In(of): In<Entity>, marks: Marks) -> bool {
    marks.contains(of)
}

/// Returns the number of the line around each part, in the order of the numbers.
fn numbers(table: &mut Table) -> Vec<(Entity, u32)> {
    let world = table.app.world_mut();
    let mut twins = world.query_filtered::<(&ChildOf, &MeshTag, &RenderLayers), With<Twin>>();
    let twins = twins.iter(world).map(|(of, tag, layers)| {
        assert_eq!(*layers, RenderLayers::layer(30), "only one camera sees it");
        (of.parent(), tag.value)
    });
    let mut twins: Vec<_> = twins.collect();
    twins.sort_unstable_by_key(|(_, number)| *number);
    twins
}

#[test]
fn each_selected_thing_has_a_line_of_its_own() {
    let inner = thing("Inner", [0.0, 2.0, 0.0], "");
    let things = [
        camera(),
        thing("Outer", [0.0; 3], &inner),
        thing("Other", [0.0, 0.0, -3.0], ""),
    ];
    let mut table = Table::with(&things, &["Outer", "Inner", "Other"]);
    let [outer, inner, other] =
        ["Outer", "Inner", "Other"].map(|name| table.entity(table.thing(name)));
    assert_eq!(numbers(&mut table).len(), 0);
    table.select(&["Other", "Outer"]);
    table.rest();
    let found = numbers(&mut table);
    let of = |entity| {
        found
            .iter()
            .find(|(of, _)| *of == entity)
            .expect("a line")
            .1
    };
    assert_eq!(found.len(), 3);
    assert_eq!(of(outer), of(inner), "what is inside belongs to it");
    assert_ne!(of(outer), of(other));
    // On its own it has a line of its own, and the first two stay as they are.
    table.select(&["Other", "Outer", "Inner"]);
    table.rest();
    let found = numbers(&mut table);
    let of = |entity| {
        found
            .iter()
            .find(|(of, _)| *of == entity)
            .expect("a line")
            .1
    };
    assert_eq!(found.len(), 3);
    assert_ne!(of(outer), of(inner));
    // The twins are no things of the scene.
    click(&mut table, SIZE / 2.0);
    assert_eq!(table.selected(), ["Outer"]);
    table.select(&[]);
    table.rest();
    assert_eq!(numbers(&mut table).len(), 0);
}

/// Something of the world that changes later has to change on the twin too.
#[test]
fn a_twin_follows_its_part() {
    let things = [camera(), thing("Box", [0.0; 3], "")];
    let mut table = Table::with(&things, &["Box"]);
    table.select(&["Box"]);
    table.rest();
    let part = table.entity(table.thing("Box"));
    let twin_of = |table: &mut Table, part: Entity| {
        let world = table.app.world_mut();
        let mut twins = world.query_filtered::<(Entity, &ChildOf), With<Twin>>();
        let twin = twins.iter(world).find(|(_, of)| of.parent() == part);
        twin.map(|(twin, _)| twin).expect("a twin")
    };
    let add_mesh = |table: &mut Table| {
        let meshes = table.app.world_mut().resource_mut::<Assets<Mesh>>();
        Mesh3d(meshes.into_inner().add(Cuboid::from_length(2.0)))
    };

    let mesh = add_mesh(&mut table);
    let skeleton = SkinnedMesh {
        joints: vec![part],
        ..SkinnedMesh::default()
    };
    let mut entity = table.app.world_mut().entity_mut(part);
    entity.insert((mesh.clone(), skeleton, DynamicSkinnedMeshBounds));
    table.rounds(4);
    let twin = twin_of(&mut table, part);
    let world = table.app.world();
    assert_eq!(world.get::<Mesh3d>(twin), Some(&mesh));
    let skeleton = world.get::<SkinnedMesh>(twin).expect("the skeleton");
    assert_eq!(skeleton.joints, [part]);
    assert!(world.entity(twin).contains::<DynamicSkinnedMeshBounds>());

    // A part of the model that is there later.
    let mesh = add_mesh(&mut table);
    let world = table.app.world_mut();
    let late = world
        .spawn((mesh, Transform::default(), ChildOf(part)))
        .id();
    table.rounds(4);
    twin_of(&mut table, late);
    assert_eq!(numbers(&mut table).len(), 2);
}

/// The camera of the selection sees as the view does, also when the view has another lens.
#[test]
fn the_line_follows_the_lens() {
    let mut table = table();
    table.select(&["Front"]);
    table.rest();
    let lenses = |table: &mut Table| {
        let world = table.app.world_mut();
        let mut views = world.query_filtered::<&Projection, With<ViewCamera>>();
        let view = views.single(world).expect("the view").get_clip_from_view();
        let mut others = world.query::<(&Projection, &RenderLayers)>();
        let layer = RenderLayers::layer(30);
        let other = others.iter(world).find(|(_, layers)| **layers == layer);
        [view, other.expect("a camera").0.get_clip_from_view()]
    };
    let [deep, same] = lenses(&mut table);
    assert_eq!(deep, same);
    let side = CameraMove::Side(ViewSide::Top);
    move_camera(table.app.world_mut(), &side).expect("it moves");
    table.rest();
    let [straight, same] = lenses(&mut table);
    assert_ne!(deep, straight);
    assert_eq!(straight, same);
}

/// A selected thing keeps its picture only as long as the scene does.
#[test]
fn a_closed_scene_leaves_no_picture_behind() {
    let things = [camera(), thing("Box", [0.0; 3], "")];
    let mut table = Table::with(&things, &["Box"]);
    let world = table.app.world_mut();
    let pictures = world.resource_mut::<Assets<Image>>().into_inner();
    let picture = pictures.add(Image::default());
    let id = picture.id();
    let look = StandardMaterial {
        base_color_texture: Some(picture),
        ..StandardMaterial::default()
    };
    let materials = world.resource_mut::<Assets<StandardMaterial>>();
    let look = MeshMaterial3d(materials.into_inner().add(look));
    let part = table.entity(table.thing("Box"));
    table.app.world_mut().entity_mut(part).insert(look);
    table.select(&["Box"]);
    table.rest();
    assert_eq!(numbers(&mut table).len(), 1);
    let has_picture = |table: &Table| table.app.world().resource::<Assets<Image>>().contains(id);
    assert!(has_picture(&table));
    let path = table.path.clone();
    scene::forget(table.app.world_mut(), &path);
    table.rest();
    assert!(!has_picture(&table));
}

/// The contrast of two colours as <https://www.w3.org/TR/WCAG22/#dfn-contrast-ratio> has it, which
/// asks for 3 to 1 for what is no text.
#[test]
fn a_line_shows_on_every_colour() {
    let contrast = |one: f32, other: f32| (one.max(other) + 0.05) / (one.min(other) + 0.05);
    for line in [COLOUR, Color::WHITE].map(|line| line.to_linear().luminance()) {
        for step in 0_u8..=100 {
            let below = f32::from(step) / 100.0;
            let edge = below * (1.0 - EDGE.to_linear().alpha);
            let shows = contrast(line, edge);
            assert!(shows >= 3.0, "{line} on {below}: {shows}");
        }
    }
}

/// Returns why nobody can see a thing, as the app would hear it.
fn why(table: &mut Table, name: &str) -> Option<WhyUnseen> {
    let (path, thing) = (table.path.clone(), table.thing(name));
    unseen::why(table.app.world_mut(), &path, thing)
}

#[test]
fn a_thing_that_nobody_can_see_says_why() {
    const MATERIAL: &str =
        "bevy_pbr::mesh_material::MeshMaterial3d<bevy_pbr::pbr_material::StandardMaterial>";
    let hidden = "bevy_camera::visibility::Visibility::Hidden";
    let inside = thing("Inside", [0.0; 3], "");
    let flat = "bevy_transform::components::transform::Transform { scale: glam::Vec3 { x: 0.0, y: 0.0, z: 1.0 } }";
    let things = [
        camera(),
        thing("Good", [0.0; 3], ""),
        format!("{} {hidden}", thing("Group", [0.0; 3], &inside)),
        format!("#Flat {flat}"),
        thing("Away", [500.0, 0.0, 0.0], ""),
        thing("Far", [0.0, 0.0, -9_000.0], ""),
        thing("Lost", [0.0; 3], ""),
        format!("{} {MATERIAL}", thing("Bare", [0.0; 3], "")),
        format!(
            "{} bevy_mesh::components::Mesh3d",
            thing("Grey", [0.0; 3], "")
        ),
        format!("{} {LAMP}", thing("Lamp", [0.0; 3], "")),
        format!(
            "{} bevy_camera::components::Camera3d",
            thing("Eye", [0.0; 3], "")
        ),
        thing("Place", [0.0; 3], ""),
        "#Sky bevy_light::atmosphere::Atmosphere".to_owned(),
        format!(
            "#Rules bevy_ecs::hierarchy::Children [ {} ]",
            thing("Rule", [0.0; 3], "")
        ),
    ];
    let cubes = ["Good", "Inside", "Flat", "Away", "Far"];
    let mut table = Table::with(&things, &cubes);
    for name in cubes {
        let cube = table.entity(table.thing(name));
        let material = MeshMaterial3d::<StandardMaterial>::default();
        table.app.world_mut().entity_mut(cube).insert(material);
    }
    table.rest();
    let (mesh, file) = read::<Mesh>(&table);
    let lost = table.entity(table.thing("Lost"));
    table.app.world_mut().entity_mut(lost).insert(Mesh3d(mesh));
    assert_eq!(why(&mut table, "Lost"), None, "it can still come");
    drop(file);
    let start = Instant::now();
    while why(&mut table, "Lost") != Some(WhyUnseen::File { file: None }) {
        assert!(start.elapsed() < Duration::from_secs(60), "it never fails");
        table.rounds(1);
    }
    let by = |table: &Table, name: &str| NamedThing {
        thing: ThingNumber(table.thing(name).number()),
        name: Some(wrensmith_link::message::Text::shortened(name)),
    };
    let (group, flat) = (by(&table, "Group"), by(&table, "Flat"));
    let rules = by(&table, "Rules");
    for (name, wanted) in [
        ("Good", None),
        ("Lamp", None),
        ("Sky", None),
        ("Group", Some(WhyUnseen::Hidden { by: group.clone() })),
        ("Inside", Some(WhyUnseen::Hidden { by: group })),
        ("Flat", Some(WhyUnseen::NoSize { by: flat })),
        ("Away", Some(WhyUnseen::OutOfView {})),
        ("Far", Some(WhyUnseen::TooFar {})),
        ("Bare", Some(WhyUnseen::NoMesh {})),
        ("Grey", Some(WhyUnseen::NoMaterial {})),
        ("Rules", Some(WhyUnseen::NoPlace { by: rules.clone() })),
        ("Rule", Some(WhyUnseen::NoPlace { by: rules })),
    ] {
        assert_eq!(why(&mut table, name), wanted, "{name}");
    }
    let camera = table.thing("Eye");
    table.moves(&[camera], ThingMove::ToTheView {}, HandleSpace::World);
    assert_eq!(why(&mut table, "Eye"), None, "the person looks from there");
    table.undo();
    // Without its mark, something without a body is not far away for that.
    let kinds = [HelperKind::Lights, HelperKind::Cameras, HelperKind::Empty];
    let changes = kinds.map(|kind| ViewChange::Helper { kind, shown: false });
    change_view(table.app.world_mut(), &changes).expect("it changes");
    for name in ["Lamp", "Eye", "Place"] {
        assert_eq!(why(&mut table, name), None, "{name}");
    }
}
