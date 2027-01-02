// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The view follows each edit, and then has the same as a view that was made anew.

mod bases;
mod changed;
mod games;
mod parts;
mod places;
mod unknown;

use std::any::TypeId;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Once, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use bevy::app::App;
use bevy::asset::{AssetServer, Assets, Handle};
use bevy::camera::visibility::Visibility;
use bevy::ecs::change_detection::Mut;
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::{ChildOf, Children};
use bevy::ecs::name::Name;
use bevy::ecs::reflect::{AppTypeRegistry, ReflectComponent};
use bevy::ecs::resource::Resource;
use bevy::ecs::world::World;
use bevy::reflect::Reflect;
use bevy::sprite::Sprite;
use bevy::transform::components::Transform;
use bevy::world_serialization::{WorldAsset, WorldAssetRoot, WorldSerializationPlugin};
use proptest::prelude::*;
use wrensmith_link::message::PathInProject;
use wrensmith_scene::{
    Author, Command, Done, Edit, FoundValues, Holder, OpenScene, Place, RowChange, StepId, ThingId,
    Types as _,
};

use super::{ShownScene, show, take};
use crate::desk;
use crate::scene::problems::Problems;
use crate::scene::source::Loader;
use crate::scene::types::KnownTypes;
use crate::tools::table::Held;

/// Points to another thing, as a component of a game does.
#[derive(Clone, Component, Copy, Debug, PartialEq, Reflect)]
#[reflect(Component)]
struct Link(Entity);

const LINK: &str = "wrensmith_engine::scene::shown::tests::Link";
const TRANSFORM: &str = "bevy_transform::components::transform::Transform";
const VISIBILITY: &str = "bevy_camera::visibility::Visibility";
const MODEL: &str = "bevy_world_serialization::components::WorldAssetRoot";
const SPRITE: &str = "bevy_sprite::sprite::Sprite";
const CHILDREN: &str = "bevy_ecs::hierarchy::Children";

/// Two models, which are there from the start.
#[derive(Resource)]
struct Models(#[expect(dead_code, reason = "it keeps them")] Vec<Handle<WorldAsset>>);

/// Returns the model that a scene gets for this name.
fn model(app: &App, name: &'static str) -> Handle<WorldAsset> {
    let loader = Loader::of(app.world());
    loader
        .now()
        .load(TypeId::of::<WorldAsset>(), name.into())
        .typed()
}

fn app() -> App {
    let mut app = desk::app();
    app.add_plugins(WorldSerializationPlugin);
    app.register_type::<Link>()
        .register_type::<Sprite>()
        .register_type::<WorldAssetRoot>();
    let models = ["one.model", "two.model"].map(|path| {
        let mut world = World::new();
        world.spawn((Name::new(format!("in {path}")), Transform::default()));
        let model = model(&app, path);
        let mut all = app.world_mut().resource_mut::<Assets<WorldAsset>>();
        all.insert(&model, WorldAsset::new(world)).expect("a place");
        model
    });
    app.insert_resource(Models(models.into()));
    app
}

fn path() -> PathInProject {
    desk::scene()
}

/// What the world has of a thing, with the numbers of the document for other things.
#[derive(Debug, PartialEq)]
struct Look {
    name: Option<Name>,
    place: Option<Transform>,
    visibility: Option<Visibility>,
    size: String,
    link: String,
    parent: String,
    children: Vec<ThingId>,
    components: Vec<String>,
}

fn look(world: &World) -> BTreeMap<ThingId, Look> {
    let shown = world.resource::<ShownScene>();
    let id = |entity: Entity| shown.entities.get(&entity).copied();
    let looks = shown.things.iter().map(|(thing, entity)| {
        let entity = world.entity(*entity);
        let kinds = world.inspect_entity(entity.id()).expect("it is there");
        let kinds = kinds.map(|(_, kind)| kind.name().to_string());
        // Bevy adds two of these in the next round for a model. The last one is our note about a place
        // that has to be worked out again, and a new view has nothing to note.
        let others = ["::WorldInstance", "::Children", "::Nowhere"];
        let kinds = kinds.filter(|kind| !others.iter().any(|name| kind.ends_with(name)));
        let mut components: Vec<String> = kinds.collect();
        components.sort();
        let children = entity.get::<Children>().into_iter();
        let look = Look {
            name: entity.get().cloned(),
            place: entity.get().copied(),
            visibility: entity.get().copied(),
            size: format!(
                "{:?}",
                entity.get::<Sprite>().map(|sprite| sprite.custom_size)
            ),
            link: format!("{:?}", entity.get::<Link>().map(|link| id(link.0))),
            parent: format!("{:?}", entity.get::<ChildOf>().map(|of| id(of.parent()))),
            children: children
                .flat_map(|all| all.iter())
                .filter_map(|child| id(*child))
                .collect(),
            components,
        };
        (*thing, look)
    });
    looks.collect()
}

/// Puts a scene into the view, and keeps it as the app does.
fn open(app: &mut App, text: &str) {
    let held = Held::new(text);
    held.show(app.world_mut(), &path());
    app.insert_resource(held);
}

fn scene(app: &App) -> &OpenScene {
    &app.world().resource::<Held>().scene
}

/// Changes the scene as the app does.
fn change(app: &mut App, go: impl FnOnce(&mut OpenScene) -> Option<Done>) -> bool {
    app.world_mut()
        .resource_scope(|world, mut held: Mut<Held>| held.change(world, &path(), go).is_some())
}

fn run(app: &mut App, wanted: Edit) -> bool {
    let command = Command::new(Author::Person, vec![wanted]);
    let mut found = FoundValues::default();
    loop {
        let mut held = app.world_mut().resource_mut::<Held>();
        let missing = held.scene.missing_values(&command, &found);
        if missing.is_empty() {
            return change(app, |scene| scene.run_knowing(&command, &found).ok());
        }
        // As the desk asks over the link.
        let path = path();
        let types = KnownTypes::of(app.world(), Some(&path));
        for value in missing {
            let whole = types.whole_value(&value);
            found.add(value, whole);
        }
    }
}

/// Lets Bevy see a model as changed, as after its file was read again.
fn touch_model(app: &mut App, name: &'static str) {
    let model = model(app, name);
    let mut all = app.world_mut().resource_mut::<Assets<WorldAsset>>();
    let changed = all.get_mut(&model).expect("a model");
    drop(changed);
}

/// Returns what models brought into each thing, after Bevy had time for that.
fn models(app: &mut App) -> BTreeMap<ThingId, Vec<String>> {
    for _ in 0..4 {
        app.update();
    }
    let world = app.world();
    let shown = world.resource::<ShownScene>();
    let models = shown.things.iter().map(|(thing, entity)| {
        let children = world.get::<Children>(*entity).into_iter();
        let children = children.flat_map(|all| all.iter()).copied();
        let brought = children.filter(|child| !shown.entities.contains_key(child));
        let names = brought.map(|child| format!("{:?}", world.get::<Name>(child)));
        (*thing, names.collect())
    });
    models.collect()
}

/// Checks that the models are the same as in a view that was made anew.
fn check_models(app: &mut App, anew: &mut App) {
    show(anew.world_mut(), &path(), scene(app).document());
    let expected = models(anew);
    take(anew.world_mut());
    assert_eq!(models(app), expected, "{}", scene(app).document().write());
}

/// Checks that a view that was made anew has the same.
fn check(app: &App, anew: &mut App) {
    show(anew.world_mut(), &path(), scene(app).document());
    let expected = look(anew.world());
    take(anew.world_mut());
    let text = scene(app).document().write();
    // Nothing moved here, so the world has each thing where the scene has it.
    let shown = app.world().resource::<ShownScene>();
    for thing in &scene(app).document().all_things() {
        let entity = &shown.things[thing];
        let place = app.world().get::<Transform>(*entity).copied();
        assert_eq!(shown.place_of(*thing), place, "{thing:?} in {text}");
        let parent = app.world().get::<ChildOf>(*entity).map(ChildOf::parent);
        let known = shown.parent_of(*thing);
        let known = known.and_then(|parent| shown.entity_of(parent));
        assert_eq!(known, parent, "{thing:?} in {text}");
    }
    assert!(shown.places.len() <= shown.things.len() && shown.parents.len() <= shown.things.len());
    let mut found = look(app.world());
    for (thing, expected) in expected {
        assert_eq!(found.remove(&thing), Some(expected), "{thing:?} in {text}");
    }
    assert!(found.is_empty(), "{found:?} in {text}");
}

const SCENE: &str = "#House Transform
CHILDREN [
    #Door Transform { translation: glam::Vec3 { x: 1.0 } } Link(#Roof)
    --
    #Window Sprite
    CHILDREN [ #Glass Transform -- #Frame Visibility::Hidden Transform -- Link(#Door) ]
    --
    CHILDREN [ #Loose Transform ]
    --
    #Roof village::Tiles(3) Transform { size: 1 }
    village::Birds [ #Crow Transform -- #Owl ]
]
--
#Sun Transform Transform { scale: glam::Vec3 { x: 2.0 } }
--
#Moon Link(#Nobody)
--
#Tree Transform Model(\"one.model\") Visibility::Hidden
";

fn text() -> String {
    SCENE
        .replace("Transform", TRANSFORM)
        .replace("CHILDREN", CHILDREN)
        .replace("Link", LINK)
        .replace("Model(", &format!("{MODEL}("))
        .replace("Visibility", VISIBILITY)
        .replace("Sprite", SPRITE)
}

fn things(app: &App) -> Vec<ThingId> {
    scene(app).document().all_things()
}

fn named(app: &App, name: &str) -> ThingId {
    let document = scene(app).document();
    let mut all = document.all_things().into_iter();
    all.find(|thing| {
        let name_of = document.thing(*thing).and_then(|thing| thing.name());
        name_of.is_some_and(|found| found.raw() == name)
    })
    .expect("a thing with this name")
}

fn entity(app: &App, thing: ThingId) -> Entity {
    app.world().resource::<ShownScene>().things[&thing]
}

/// A test makes thousands of engines, and each one that stayed took half a megabyte.
#[test]
fn nothing_is_left_when_an_engine_goes() {
    let mut app = app();
    open(&mut app, &text());
    app.update();
    let registry = app.world().resource::<AppTypeRegistry>();
    let registry = Arc::downgrade(&registry.internal);
    drop(app);
    let begun = Instant::now();
    // A thread can still be at the end of its work.
    while registry.strong_count() > 0 {
        assert!(begun.elapsed() < desk::LONG, "something keeps the engine");
        thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn a_value_that_changes_leaves_everything_else_as_it_is() {
    let mut app = app();
    open(&mut app, &text());
    app.update();
    let (door, sun) = (named(&app, "Door"), named(&app, "Sun"));
    let before = entity(&app, door);
    // The file has no `y`, and no `scale` at all.
    for (thing, field) in [(door, "translation.y"), (door, "scale.z"), (sun, "scale.y")] {
        assert!(run(
            &mut app,
            Edit::SetValue {
                things: vec![thing],
                part: TRANSFORM.to_owned(),
                field: field.parse().expect("a way"),
                value: "5.0".to_owned(),
            }
        ));
    }
    assert_eq!(entity(&app, door), before, "it is the same thing");
    let place = app.world().get::<Transform>(before).copied();
    let place = place.expect("a place");
    assert_eq!(place.translation, bevy::math::Vec3::new(1.0, 5.0, 0.0));
    assert_eq!(place.scale, bevy::math::Vec3::new(1.0, 1.0, 5.0));
    let text = scene(&app).document().write();
    assert!(
        text.contains("scale: glam::Vec3 { z: 5.0 }"),
        "the file gets only what was set: {text}"
    );
    let mut anew = self::app();
    check(&app, &mut anew);
}

#[test]
fn a_value_finds_its_thing_when_that_comes_back() {
    let mut app = app();
    open(&mut app, &text());
    let (door, roof) = (named(&app, "Door"), named(&app, "Roof"));
    let points_to = |app: &App| {
        let link = app.world().get::<Link>(entity(app, door)).copied();
        link.map(|link| link.0)
    };
    assert_eq!(points_to(&app), Some(entity(&app, roof)));
    assert!(run(&mut app, Edit::Remove { things: vec![roof] }));
    assert_eq!(points_to(&app), None);
    assert!(change(&mut app, |scene| scene.undo().ok()?));
    assert_eq!(points_to(&app), Some(entity(&app, roof)));
    // A name that a value asked for all the time.
    let moon = named(&app, "Moon");
    assert!(app.world().get::<Link>(entity(&app, moon)).is_none());
    let things = "#Nobody".to_owned();
    let place = Place::LastIn(Holder::Top);
    assert!(run(&mut app, Edit::Paste { place, things }));
    let link = app.world().get::<Link>(entity(&app, moon)).copied();
    assert_eq!(link, Some(Link(entity(&app, named(&app, "Nobody")))));
    check(&app, &mut self::app());
}

#[test]
fn what_an_edit_brings_and_the_view_leaves_out_is_told_once() {
    let mut app = app();
    open(&mut app, "#A -- #B");
    let (a, b) = (named(&app, "A"), named(&app, "B"));
    let told = |app: &App| app.world().resource::<Problems>().waiting().count();
    let part = |part: &str, thing| Edit::AddPart {
        things: vec![thing],
        part: part.to_owned(),
    };
    assert_eq!(told(&app), 0);
    assert!(run(&mut app, part("village::Goblin(1)", a)));
    assert_eq!(told(&app), 1);
    assert!(run(&mut app, part("village::Goblin(2)", b)));
    assert_eq!(told(&app), 1, "the user knows that already");
    assert!(run(
        &mut app,
        part(&format!("{TRANSFORM} {{ size: 1 }}"), b)
    ));
    assert_eq!(told(&app), 2);
    // A circle would keep Bevy busy for ever.
    assert!(run(&mut app, part("bevy_ecs::hierarchy::ChildOf(#A)", a)));
    assert_eq!(told(&app), 3);
    assert!(app.world().get::<ChildOf>(entity(&app, a)).is_none());
    app.update();
}

#[test]
fn many_things_that_move_or_go_keep_their_order() {
    let mut app = app();
    let children: Vec<String> = (0..100).map(|number| format!("#C{number}")).collect();
    let children = children.join(" -- ");
    let text = format!("#A {CHILDREN} [ {children} ] -- #B {CHILDREN} [ #X -- #Y ]");
    open(&mut app, &text);
    let mut anew = self::app();
    check(&app, &mut anew);
    let every = |app: &App, step: usize| -> Vec<ThingId> {
        let all = (0..100).step_by(step);
        all.map(|number| named(app, &format!("C{number}")))
            .collect()
    };
    for step in [40, 3] {
        let (things, last) = (every(&app, step), named(&app, "Y"));
        let place = Place::Before(last);
        assert!(run(&mut app, Edit::Move { things, place }));
        check(&app, &mut anew);
        assert!(change(&mut app, |scene| scene.undo().ok()?));
        check(&app, &mut anew);
        let things = every(&app, step);
        assert!(run(&mut app, Edit::Remove { things }));
        check(&app, &mut anew);
        assert!(change(&mut app, |scene| scene.undo().ok()?));
        check(&app, &mut anew);
    }
}

/// Bevy forgets a model without removing it when its component goes.
#[test]
fn a_changed_model_of_a_thing_that_is_gone_breaks_nothing() {
    let mut app = app();
    open(&mut app, &text());
    let tree = named(&app, "Tree");
    let brought = |app: &mut App| models(app).into_values().flatten().count();
    let before = brought(&mut app);
    let things = vec![tree];
    let part = MODEL.to_owned();
    assert!(run(&mut app, Edit::RemovePart { things, part }));
    assert!(run(&mut app, Edit::Remove { things: vec![tree] }));
    touch_model(&mut app, "one.model");
    assert!(brought(&mut app) < before);
}

#[test]
fn a_model_goes_with_its_part_and_never_stands_there_twice() {
    let mut app = app();
    open(&mut app, &text());
    let tree = named(&app, "Tree");
    let there = |app: &mut App| models(app).remove(&tree).unwrap_or_default().len();
    let part = |part: &str| Edit::RemovePart {
        things: vec![tree],
        part: part.to_owned(),
    };
    let set = |file: &str| Edit::SetValue {
        things: vec![tree],
        part: MODEL.to_owned(),
        field: "0".parse().expect("a way"),
        value: format!("{file:?}"),
    };
    assert_eq!(there(&mut app), 1);
    assert!(run(&mut app, part(&format!("{VISIBILITY}::Hidden"))));
    assert_eq!(there(&mut app), 1);
    assert!(run(&mut app, set("two.model")));
    assert_eq!(there(&mut app), 1);
    assert!(run(&mut app, part(MODEL)));
    assert_eq!(there(&mut app), 0);
    // Bevy makes the things of a changed model again, where it still has one.
    touch_model(&mut app, "two.model");
    assert_eq!(there(&mut app), 0);
    // Several edits before Bevy comes to it.
    for step in 0..3 {
        assert!(change(&mut app, |scene| scene.undo().ok()?), "step {step}");
    }
    assert!(run(&mut app, set("two.model")));
    app.update();
    assert!(run(&mut app, set("late.model")));
    app.update();
    assert!(run(&mut app, set("one.model")));
    // This one was asked for and is only there now.
    let late = model(&app, "late.model");
    let mut world = World::new();
    world.spawn(Name::new("late"));
    let mut all = app.world_mut().resource_mut::<Assets<WorldAsset>>();
    all.insert(&late, WorldAsset::new(world)).expect("a place");
    assert_eq!(there(&mut app), 1);
}

/// Bevy takes the first in the file when a value points to a name that several have.
#[test]
fn a_name_that_two_things_have_means_the_first() {
    let mut app = app();
    let text = format!("#Door -- #Door {TRANSFORM} -- #L {LINK}(#Door)");
    open(&mut app, &text);
    let all = things(&app);
    let points_to = |app: &App| {
        let link = app.world().get::<Link>(entity(app, all[2])).copied();
        link.map(|link| link.0)
    };
    assert_eq!(points_to(&app), Some(entity(&app, all[0])));
    let moved = Edit::Move {
        things: vec![all[1]],
        place: Place::Before(all[0]),
    };
    assert!(run(&mut app, moved));
    assert_eq!(points_to(&app), Some(entity(&app, all[1])));
    let gone = Edit::Remove {
        things: vec![all[1]],
    };
    assert!(run(&mut app, gone));
    assert_eq!(points_to(&app), Some(entity(&app, all[0])));
    assert!(change(&mut app, |scene| scene.undo().ok()?));
    assert_eq!(points_to(&app), Some(entity(&app, all[1])));
    check(&app, &mut self::app());
}

#[test]
fn a_part_that_stands_twice_keeps_the_values_of_both() {
    let mut app = app();
    let text = format!("#A {TRANSFORM} {{ scale: glam::Vec3 {{ x: 5.0 }} }} {TRANSFORM}");
    open(&mut app, &text);
    let place = app.world().get::<Transform>(entity(&app, things(&app)[0]));
    assert_eq!(place.map(|place| place.scale.x), Some(5.0));
}

#[derive(Clone, Debug)]
struct Random {
    kind: u8,
    one: prop::sample::Index,
    other: prop::sample::Index,
    value: u8,
}

fn any_edit() -> impl Strategy<Value = Random> {
    let place = any::<prop::sample::Index>;
    (0..16_u8, place(), place(), any::<u8>()).prop_map(|(kind, one, other, value)| Random {
        kind,
        one,
        other,
        value,
    })
}

/// Adds, removes or replaces a part.
fn edit_of_parts(random: &Random, things: Vec<ThingId>) -> Edit {
    let part = |part: &str| part.to_owned();
    match random.kind {
        9 => Edit::AddPart {
            things,
            part: match random.value % 7 {
                5 => format!("{MODEL}(\"one.model\")"),
                6 => format!("{MODEL}(\"two.model\")"),
                0 => part(SPRITE),
                1 => part(TRANSFORM),
                2 => format!("{VISIBILITY}::Visible"),
                3 => format!("{LINK}(#Roof)"),
                _ => part("bevy_ecs::name::Name(\"Long name\")"),
            },
        },
        10 => Edit::RemovePart {
            things,
            part: match random.value % 8 {
                6 => part(MODEL),
                7 => format!("{VISIBILITY}::Hidden"),
                0 => part(SPRITE),
                1 | 2 => part(TRANSFORM),
                3 => part(LINK),
                4 => part("#"),
                _ => part(CHILDREN),
            },
        },
        11 if random.value % 2 == 0 => Edit::SetValue {
            things,
            part: part(MODEL),
            field: "0".parse().expect("a way"),
            value: ["\"one.model\"", "\"two.model\"", "\"\""][usize::from(random.value % 3)]
                .to_owned(),
        },
        _ => Edit::ReplacePart {
            things,
            part: format!("{VISIBILITY}::Hidden"),
            new: format!("{VISIBILITY}::Visible"),
        },
    }
}

/// Does something with a scene. Some of it is refused.
fn does(app: &mut App, random: &Random) {
    let things = things(app);
    if things.is_empty() {
        change(app, |scene| scene.undo().ok()?);
        return;
    }
    let (one, other) = (*random.one.get(&things), *random.other.get(&things));
    let holder = || Holder::Thing {
        thing: other,
        relationship: CHILDREN.to_owned(),
    };
    let part = |part: &str| part.to_owned();
    let things = if random.value % 4 == 0 {
        vec![one, other]
    } else {
        vec![one]
    };
    let wanted = match random.kind {
        0 => Edit::Remove { things },
        1 => Edit::Duplicate { things },
        2 => Edit::Move {
            things,
            place: Place::Before(other),
        },
        3 => Edit::Move {
            things,
            place: Place::After(other),
        },
        4 => Edit::Move {
            things,
            place: Place::FirstIn(holder()),
        },
        5 => Edit::Move {
            things,
            place: Place::LastIn(if random.value > 99 {
                holder()
            } else {
                Holder::Top
            }),
        },
        6 => Edit::Rename {
            thing: one,
            name: ["Roof", "Nobody", "Door", "A b"]
                .get(usize::from(random.value % 5))
                .map(|name| part(name)),
        },
        7 | 8 => Edit::SetValue {
            things,
            part: part(TRANSFORM),
            field: ["translation.x", "scale.y", "size", "scale"][usize::from(random.value % 4)]
                .parse()
                .expect("a way"),
            value: if random.value % 4 == 3 {
                "glam::Vec3 { y: 2.0 }".to_owned()
            } else {
                format!("{:?}", f32::from(random.value))
            },
        },
        9..=11 => edit_of_parts(random, things),
        12 => Edit::Paste {
            place: Place::Before(other),
            things: format!("#Door {TRANSFORM} {LINK}(#Door) {CHILDREN} [ #Roof {SPRITE} ]"),
        },
        13 | 14 => {
            change(app, |scene| scene.undo().ok()?);
            return;
        }
        _ => {
            if random.value > 128 {
                change(app, |scene| scene.redo().ok()?);
                return;
            }
            let steps: Vec<StepId> = scene(app).steps().map(|step| step.id).collect();
            let step = (!steps.is_empty()).then(|| *random.other.get(&steps));
            change(app, |scene| scene.go_to(step).ok()?);
            return;
        }
    };
    run(app, wanted);
}

/// So long a test looks for edits, whatever number of cases is asked for.
///
/// At night that is 10,240 cases, and Windows needs much longer than the others. A test may take five
/// minutes, so this leaves room for making a finding smaller.
const LOOKS_FOR: Duration = Duration::from_mins(2);

/// Whether a random test tried for long enough. Then it says how many cases it did.
///
/// `cargo nextest` gives each test its own process.
fn time_is_over() -> bool {
    static START: OnceLock<Instant> = OnceLock::new();
    static CASES: AtomicUsize = AtomicUsize::new(0);
    static IS_TOLD: Once = Once::new();
    let is_over = START.get_or_init(Instant::now).elapsed() > LOOKS_FOR;
    if is_over {
        IS_TOLD.call_once(|| {
            let cases = CASES.load(Ordering::Relaxed);
            println!("the time was over after {cases} random cases");
        });
    } else {
        CASES.fetch_add(1, Ordering::Relaxed);
    }
    is_over
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn any_edits_give_the_same_view_as_a_new_one(edits in prop::collection::vec(any_edit(), 1..30)) {
        if time_is_over() {
            return Ok(());
        }
        let (mut app, mut anew) = (app(), app());
        open(&mut app, &text());
        check(&app, &mut anew);
        for (number, edit) in edits.iter().enumerate() {
            does(&mut app, edit);
            check(&app, &mut anew);
            if number % 5 == 0 {
                app.update();
            }
            if number % 7 == 0 {
                check_models(&mut app, &mut anew);
            }
        }
        check_models(&mut app, &mut anew);
        // The files of the scene stay with it, and nothing is left when it closes.
        drop(app.world().resource::<AssetServer>().clone());
        crate::scene::forget_all(app.world_mut());
        let left = app.world_mut().query::<&Name>().iter(app.world()).count();
        prop_assert_eq!(left, 0);
    }
}
