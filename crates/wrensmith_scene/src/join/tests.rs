// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Joining scenes: each rule with an example, and random edits of both.

use std::collections::{BTreeMap, BTreeSet};

use proptest::prelude::*;
use proptest::sample::Index;

use wrensmith_bsn::trivia::{Piece, next_piece};

use super::*;
use crate::command::{Author, Command, Edit, Holder, Place};
use crate::file::{Recovery, SceneName};
use crate::history::OpenScene;
use crate::history::tests::{Random, is_sound, make_edit, random, soup};

const START: &str = "\
// The yard of the farm.
#Sun
Light { power: 3, size: 1 }
--
#Barn
Place { at: Vec3 { x: 1.0, y: 2.0 }, scale: 1.0 }
Children [
    #Door
    Size(1)
    --
    #Roof
    Size(2)
]
--
#Keeper
Looks { to: #Door }
--
#Rock
Size(4)
";

pub(super) fn run(scene: &mut OpenScene, edits: Vec<Edit>) {
    scene.run(&Command::new(Author::Person, edits)).unwrap();
}

fn named(scene: &OpenScene, name: &str) -> ThingId {
    let all = scene.document().all_things().into_iter();
    let mut all = all.filter(|thing| {
        let found = scene.document().thing(*thing).unwrap().name();
        found.is_some_and(|found| found.raw() == name)
    });
    all.next().unwrap_or_else(|| panic!("no {name}"))
}

pub(super) fn set(scene: &mut OpenScene, name: &str, part: &str, field: &str, value: &str) {
    let edit = Edit::SetValue {
        things: vec![named(scene, name)],
        part: part.to_owned(),
        field: field.parse().unwrap(),
        value: value.to_owned(),
    };
    run(scene, vec![edit]);
}

fn rename(scene: &mut OpenScene, name: &str, new: &str) {
    let edit = Edit::Rename {
        thing: named(scene, name),
        name: Some(new.to_owned()),
    };
    run(scene, vec![edit]);
}

pub(super) fn remove(scene: &mut OpenScene, name: &str) {
    let things = vec![named(scene, name)];
    run(scene, vec![Edit::Remove { things }]);
}

fn put_into(scene: &mut OpenScene, name: &str, owner: &str) {
    let holder = Holder::Thing {
        thing: named(scene, owner),
        relationship: "Children".to_owned(),
    };
    let edit = Edit::Move {
        things: vec![named(scene, name)],
        place: Place::LastIn(holder),
    };
    run(scene, vec![edit]);
}

/// Says what is different, in one line for each thing.
fn said(differences: &[Difference]) -> Vec<String> {
    let text = |text: &Option<Foreign<String>>| {
        let text = text.as_ref().map(|text| text.raw().clone());
        text.unwrap_or_else(|| "nothing".to_owned())
    };
    let about = |topic: &Topic| match topic {
        Topic::Part(part) => part.clone(),
        Topic::Value { part, field } => format!("{part}.{field}"),
        other => format!("{other:?}"),
    };
    let each = differences.iter().map(|it| match &it.kind {
        DifferenceKind::Changed(changes) => {
            let changes = changes.iter().map(|change| {
                let (was, now) = (text(&change.was), text(&change.now));
                format!("{} {was} -> {now}", about(&change.topic))
            });
            format!(
                "{}: {}",
                text(&it.name),
                changes.collect::<Vec<_>>().join(", ")
            )
        }
        kind => format!("{} {kind:?}", text(&it.name)),
    });
    each.collect()
}

/// Edits the same file in the open scene and in another program.
fn both(
    yours: impl FnOnce(&mut OpenScene),
    file: impl FnOnce(&mut OpenScene),
) -> (OpenScene, String) {
    let mut scene = OpenScene::from_file(START).unwrap();
    let mut other = OpenScene::from_file(START).unwrap();
    yours(&mut scene);
    file(&mut other);
    (scene, other.document().write())
}

/// Returns the joined scene. Afterwards the scene is as it was, byte for byte.
pub(super) fn joined(scene: &mut OpenScene, file: &str, choices: &Choices) -> String {
    let before = scene.document().write();
    let compared = scene.compare(file, choices).unwrap();
    let done = scene.keep_both(file, choices).unwrap();
    is_sound(scene);
    let text = scene.document().write();
    assert!(scene.has_unsaved_edits() || text == file);
    assert!(!scene.lacks_work_of_others());
    if done.step.is_none() {
        assert_eq!(text, before);
        return text;
    }
    scene.undo().unwrap();
    assert_eq!(scene.document().write(), before);
    assert!(scene.lacks_work_of_others(), "the file still has that work");
    let again = scene.compare(file, choices).unwrap();
    assert!(again.brings_back);
    assert_eq!(
        (again.clashes, again.yours),
        (compared.clashes, compared.yours)
    );
    assert_eq!(again.file, compared.file);
    scene.redo().unwrap();
    assert_eq!(scene.document().write(), text);
    assert!(!scene.lacks_work_of_others());
    scene.undo().unwrap();
    text
}

pub(super) fn choose(comparison: &Comparison, side: Side) -> Choices {
    let clashes = comparison.clashes.iter();
    clashes
        .map(|clash| {
            (
                (clash.thing, clash.topic.clone()),
                Choice {
                    side,
                    seen: clash.seen,
                },
            )
        })
        .collect()
}

#[test]
fn changes_that_do_not_touch_each_other_both_stay() {
    let (mut scene, file) = both(
        |scene| {
            set(scene, "Sun", "Light", "power", "9");
            remove(scene, "Rock");
            set(scene, "Roof", "Size", "0", "7");
        },
        |other| {
            set(other, "Sun", "Light", "size", "5");
            put_into(other, "Keeper", "Barn");
        },
    );
    let file = file.replace("#Roof\n", "#Roof // of straw\n");
    let compared = scene.compare(&file, &Choices::new()).unwrap();
    assert_eq!(
        said(&compared.yours),
        [
            "Sun: Light.power 3 -> 9",
            "Roof: Size.0 2 -> 7",
            "Rock Deleted"
        ]
    );
    assert_eq!(
        said(&compared.file),
        ["Sun: Light.size 1 -> 5", "Keeper: Place nothing -> Barn"]
    );
    assert_eq!(compared.left_to_choose(), 0);
    let sun = named(&scene, "Sun");
    assert_eq!(
        joined(&mut scene, &file, &Choices::new()),
        "\
// The yard of the farm.
#Sun
Light { power: 9, size: 5 }
--
#Barn
Place { at: Vec3 { x: 1.0, y: 2.0 }, scale: 1.0 }
Children [
    #Door
    Size(1)
    --
    #Roof // of straw
    Size(7)
    --
    #Keeper
    Looks { to: #Door }
]
"
    );
    scene.redo().unwrap();
    assert_eq!(named(&scene, "Sun"), sun, "a thing stays the same one");
}

/// What one changed inside something that the other one deleted goes with it, so it never stands below what fits.
#[test]
fn a_change_inside_a_deleted_thing_belongs_to_its_question() {
    let delete = |scene: &mut OpenScene| remove(scene, "Barn");
    let work = |scene: &mut OpenScene| {
        set(scene, "Door", "Size", "0", "5");
        set(scene, "Sun", "Light", "power", "9");
        set(scene, "Rock", "Size", "0", "7");
        put_into(scene, "Rock", "Barn");
        let place = Place::LastIn(Holder::Thing {
            thing: named(scene, "Barn"),
            relationship: "Children".to_owned(),
        });
        let things = "#Lamp\nSize(1)\n".to_owned();
        run(scene, vec![Edit::Add { place, things }]);
    };
    for by in [Side::Yours, Side::File] {
        let (scene, file) = match by {
            Side::Yours => both(work, delete),
            Side::File => both(delete, work),
        };
        let compared = scene.compare(&file, &Choices::new()).unwrap();
        let [clash] = &compared.clashes[..] else {
            panic!("{compared:?}");
        };
        let (worked, deleted) = match by {
            Side::Yours => (&compared.yours, &compared.file),
            Side::File => (&compared.file, &compared.yours),
        };
        let all = worked
            .iter()
            .partition::<Vec<_>, _>(|it| it.goes_with.is_some());
        let [goes, stays] = [all.0, all.1].map(|all| {
            assert!(
                all.iter()
                    .all(|it| it.goes_with.is_none_or(|with| with == clash.thing))
            );
            said(&all.into_iter().cloned().collect::<Vec<_>>())
        });
        let mut goes = goes;
        goes.sort();
        assert_eq!(
            goes,
            [
                "Door: Size.0 1 -> 5",
                "Lamp Added",
                "Rock: Place nothing -> Barn"
            ]
        );
        assert_eq!(stays, ["Sun: Light.power 3 -> 9", "Rock: Size.0 4 -> 7"]);
        assert_eq!(deleted[0].goes_with, Some(clash.thing));
    }
}

/// The list names only the outermost thing that is gone. The question about one in it still says so.
#[test]
fn a_question_says_which_side_deleted_the_thing() {
    let delete = |scene: &mut OpenScene| remove(scene, "Barn");
    let take_out = |scene: &mut OpenScene| {
        let edit = Edit::Move {
            things: vec![named(scene, "Door")],
            place: Place::After(named(scene, "Rock")),
        };
        run(scene, vec![edit]);
    };
    for (by, side) in [
        (Side::Yours, Side::Yours),
        (Side::Yours, Side::File),
        (Side::File, Side::Yours),
        (Side::File, Side::File),
    ] {
        let (mut scene, file) = match by {
            Side::Yours => both(take_out, delete),
            Side::File => both(delete, take_out),
        };
        let compared = scene.compare(&file, &Choices::new()).unwrap();
        let [door] = &compared.clashes[..] else {
            panic!("{compared:?}");
        };
        assert_eq!(door.topic, Topic::Exists);
        let has_it = [door.yours.is_some(), door.file.is_some()];
        assert_eq!(has_it, [by == Side::Yours, by == Side::File]);
        let text = joined(&mut scene, &file, &choose(&compared, side));
        assert_eq!(text.contains("#Door\n"), side == by, "{text}");
    }
}

/// Each version counts its rocks from 1, and the two have another order.
#[test]
fn a_question_about_an_order_names_two_different_things() {
    let rock = |size: u8| format!("bevy_ecs::name::Name(\"Rock\")\nSize({size})");
    let order = |all: [&str; 5]| all.join("\n--\n") + "\n";
    let (one, two) = (rock(1), rock(2));
    let [lamp, gate, well] = ["#Lamp\nSize(7)", "#Gate\nSize(8)", "#Well\nSize(9)"];
    let first = order([lamp, gate, well, &one, &two]);
    let mut scene = OpenScene::from_file(&first).unwrap();
    let all = scene.document().all_things();
    let edit = Edit::Move {
        things: vec![all[0]],
        place: Place::After(all[3]),
    };
    run(&mut scene, vec![edit]);
    let file = order([&two, lamp, &one, gate, well]);
    let compared = scene.compare(&file, &Choices::new()).unwrap();
    let orders = compared
        .clashes
        .iter()
        .filter(|it| it.topic == Topic::Order);
    let text = |text: &Option<Foreign<String>>| text.as_ref().map(|text| text.raw().clone());
    let orders: Vec<_> = orders.map(|it| [text(&it.yours), text(&it.file)]).collect();
    assert!(!orders.is_empty(), "{compared:?}");
    for [yours, file] in orders {
        assert_ne!(yours, file, "{compared:?}");
    }
}

#[test]
fn things_with_the_same_name_are_told_apart() {
    const ROCK: &str = "bevy_ecs::name::Name(\"Rock\") Size(1)";
    let yard = |name: &str| {
        format!("#{name}\nChildren [\n    #Barn\n    Children [\n        {ROCK}\n    ]\n]\n--\n")
    };
    let first = format!("{}{}{ROCK}\n--\n{ROCK}\n", yard("Left"), yard("Right"));
    let mut scene = OpenScene::from_file(&first).unwrap();
    for thing in scene.document().all_things() {
        let name = scene.document().thing(thing).unwrap().name();
        if name.is_some_and(|name| name.raw() == "Rock") {
            let value = "Marked(1)".to_owned();
            let edit = Edit::AddPart {
                things: vec![thing],
                part: value,
            };
            run(&mut scene, vec![edit]);
        }
    }
    let compared = scene.compare(&first, &Choices::new()).unwrap();
    let apart = compared.yours.iter().map(|it| {
        let inside = it.apart.inside.as_ref().map(|inside| inside.raw().clone());
        (inside, it.apart.number)
    });
    let inside = |name: &str| Some(name.to_owned());
    assert_eq!(
        apart.collect::<Vec<_>>(),
        [
            (inside("Left › Barn"), None),
            (inside("Right › Barn"), None),
            (None, Some(1)),
            (None, Some(2)),
        ]
    );
}

#[test]
fn a_question_says_when_a_name_cannot_be_found() {
    let first = "#Door\nLooks { to: #Hill }\n--\n#Hill\nSize(1)\n--\nSize(2)\n";
    let mut scene = OpenScene::from_file(first).unwrap();
    let nameless = scene.document().all_things()[2];
    let name = Some("Door".to_owned());
    run(
        &mut scene,
        vec![Edit::Rename {
            thing: nameless,
            name,
        }],
    );
    let file = first
        .replace("to: #Hill", "to: #Gate")
        .replace("Size(2)", "#Gate\nSize(2)");
    let compared = scene.compare(&file, &Choices::new()).unwrap();
    let [clash] = &compared.clashes[..] else {
        panic!("{compared:?}");
    };
    assert_eq!(clash.topic, Topic::Name);
    assert_eq!(clash.not_found_with, Some(Side::Yours));
}

/// Two edits of one position would give a place that nobody chose.
#[test]
fn the_same_value_needs_a_choice() {
    let (mut scene, file) = both(
        |scene| set(scene, "Barn", "Place", "at.x", "5.0"),
        |other| {
            set(other, "Barn", "Place", "at.y", "6.0");
            set(other, "Barn", "Place", "scale", "3.0");
        },
    );
    let compared = scene.compare(&file, &Choices::new()).unwrap();
    let [clash] = &*compared.clashes else {
        panic!("{compared:?}");
    };
    let text = |text: &Option<Foreign<String>>| text.as_ref().unwrap().raw().clone();
    assert_eq!(text(&clash.name), "Barn");
    assert_eq!(text(&clash.was), "Vec3 { x: 1.0, y: 2.0 }");
    assert_eq!(text(&clash.yours), "Vec3 { x: 5.0, y: 2.0 }");
    assert_eq!(text(&clash.file), "Vec3 { x: 1.0, y: 6.0 }");
    let before = scene.document().write();
    assert_eq!(
        scene.keep_both(&file, &Choices::new()),
        Err(JoinError::NotChosen(1))
    );
    assert_eq!(scene.document().write(), before);
    for (side, at) in [
        (Side::Yours, "x: 5.0, y: 2.0"),
        (Side::File, "x: 1.0, y: 6.0"),
    ] {
        let text = joined(&mut scene, &file, &choose(&compared, side));
        let expected = format!("Place {{ at: Vec3 {{ {at} }}, scale: 3.0 }}");
        assert!(text.contains(&expected), "{text}");
    }
}

/// Its rows have no names, so the second row of one side can be the third of the other.
#[test]
fn a_list_is_one_value() {
    let start = "#Cart Way { stops: wrensmith_loader::List(\"a\", \"b\"), speed: 1.0 }\n";
    let mut scene = OpenScene::from_file(start).unwrap();
    set(&mut scene, "Cart", "Way", "stops.0", "\"c\"");
    let file = start.replace("\"b\"", "\"d\"");
    let compared = scene.compare(&file, &Choices::new()).unwrap();
    let [clash] = &*compared.clashes else {
        panic!("{compared:?}");
    };
    let text = |text: &Option<Foreign<String>>| text.as_ref().unwrap().raw().clone();
    assert_eq!(text(&clash.yours), "wrensmith_loader::List(\"c\", \"b\")");
    assert_eq!(text(&clash.file), "wrensmith_loader::List(\"a\", \"d\")");
    let file = start.replace("1.0", "2.0");
    assert_eq!(
        joined(&mut scene, &file, &Choices::new()),
        file.replace("\"a\"", "\"c\"")
    );
    let differences = |file: &str| {
        let scene = OpenScene::from_file(start).unwrap();
        scene.compare(file, &Choices::new()).unwrap().file.len()
    };
    let other_space = start.replace("(\"a\", \"b\")", "(\n    \"a\",\n    \"b\",\n)");
    assert_eq!(differences(&other_space), 0);
    // Only the type knows whether the order means something, as for the points of a way.
    let other_order = start.replace("\"a\", \"b\"", "\"b\", \"a\"");
    assert_eq!(differences(&other_order), 1);
}

#[test]
fn what_is_deleted_here_and_changed_there_needs_a_choice() {
    let change = |scene: &mut OpenScene| set(scene, "Door", "Size", "0", "8");
    let (mut scene, file) = both(change, |other| remove(other, "Barn"));
    let compared = scene.compare(&file, &Choices::new()).unwrap();
    assert_eq!(compared.clashes.len(), 1);
    assert_eq!(compared.clashes[0].topic, Topic::Exists);
    assert_eq!(compared.clashes[0].file, None);
    assert_eq!(
        joined(&mut scene, &file, &choose(&compared, Side::File)),
        file
    );
    let text = joined(&mut scene, &file, &choose(&compared, Side::Yours));
    assert!(text.contains("#Barn") && text.contains("Size(8)"), "{text}");

    // The other way around, and with something new inside.
    let change = |other: &mut OpenScene| put_into(other, "Rock", "Barn");
    let (mut scene, file) = both(|scene| remove(scene, "Barn"), change);
    let compared = scene.compare(&file, &Choices::new()).unwrap();
    assert_eq!(compared.clashes.len(), 1);
    assert_eq!(compared.clashes[0].yours, None);
    let all = joined(&mut scene, &file, &choose(&compared, Side::File));
    assert_eq!(all, file);
    let text = joined(&mut scene, &file, &choose(&compared, Side::Yours));
    assert!(!text.contains("#Barn") && text.contains("#Rock"), "{text}");
}

/// A value means a thing and no name. The two owls have the same text, and each looks at its own oak.
#[test]
fn values_follow_a_new_name_and_a_new_thing() {
    let new = |name: &str| Edit::Add {
        place: Place::LastIn(Holder::Top),
        things: format!("#Oak\nSize({name})\n--\n#Owl\nLooks {{ to: #Oak }}"),
    };
    let (mut scene, file) = both(
        |scene| {
            rename(scene, "Door", "Gate");
            run(scene, vec![new("1")]);
        },
        |other| {
            run(other, vec![new("2")]);
            let guard = "#Guard\nLooks { to: #Door }".to_owned();
            let place = Place::LastIn(Holder::Top);
            run(
                other,
                vec![Edit::Add {
                    place,
                    things: guard,
                }],
            );
        },
    );
    let text = joined(&mut scene, &file, &Choices::new());
    assert!(!text.contains("#Door"), "{text}");
    assert_eq!(text.matches("to: #Gate").count(), 2, "{text}");
    for (size, name) in [("1", "Oak2"), ("2", "Oak")] {
        assert!(text.contains(&format!("#{name}\nSize({size})")), "{text}");
        assert!(text.contains(&format!("to: #{name} }}")), "{text}");
    }
}

#[test]
fn things_never_go_into_each_other() {
    let (mut scene, file) = both(
        |scene| put_into(scene, "Sun", "Rock"),
        |other| put_into(other, "Rock", "Sun"),
    );
    let compared = scene.compare(&file, &Choices::new()).unwrap();
    assert_eq!(compared.clashes.len(), 1);
    assert_eq!(compared.clashes[0].topic, Topic::Place);
    for (side, outer) in [(Side::Yours, "Rock"), (Side::File, "Sun")] {
        joined(&mut scene, &file, &choose(&compared, side));
        scene.redo().unwrap();
        let inner = if outer == "Sun" { "Rock" } else { "Sun" };
        let thing = scene.document().thing(named(&scene, inner)).unwrap();
        assert_eq!(thing.owner().unwrap().0, named(&scene, outer));
        scene.undo().unwrap();
    }
}

#[test]
fn what_both_did_the_same_is_there_once() {
    let edit = |scene: &mut OpenScene| {
        set(scene, "Rock", "Size", "0", "5");
        let things = "#Oak\nSize(3)".to_owned();
        let place = Place::LastIn(Holder::Top);
        run(scene, vec![Edit::Add { place, things }]);
        remove(scene, "Sun");
    };
    let (mut scene, file) = both(edit, edit);
    let compared = scene.compare(&file, &Choices::new()).unwrap();
    assert_eq!(compared, Comparison::default());
    scene.keep_both(&file, &Choices::new()).unwrap();
    assert_eq!(scene.document().write(), file);
    assert!(!scene.has_unsaved_edits());
}

/// The common start stays known through a save, undo and a crash.
#[test]
fn the_common_start_is_what_both_had_last() {
    let mut scene = OpenScene::from_file(START).unwrap();
    set(&mut scene, "Rock", "Size", "0", "5");
    let saved = scene.to_save();
    scene.was_saved(saved.saved.clone());
    // The file has the 5, and undo behind the save is a change of its own.
    scene.undo().unwrap();
    set(&mut scene, "Sun", "Light", "power", "4");
    let file = saved
        .text()
        .replace("Light { power: 3, size: 1 }", "Light { power: 3, size: 6 }");
    let expected = ["Sun: Light.power 3 -> 4", "Rock: Size.0 5 -> 4"];
    let compared = scene.compare(&file, &Choices::new()).unwrap();
    assert_eq!(said(&compared.yours), expected);
    assert_eq!(said(&compared.file), ["Sun: Light.size 1 -> 6"]);
    scene.keep_both(&file, &Choices::new()).unwrap();
    scene.undo().unwrap();
    let kept = Recovery::of(&scene, &SceneName::new("a.bsn", None));
    let mut scene = Recovery::open(kept.bytes()).unwrap().scene;
    let again = Comparison {
        brings_back: true,
        ..compared
    };
    assert_eq!(scene.compare(&file, &Choices::new()).unwrap(), again);
    scene.redo().unwrap();
    let compared = scene.compare(&file, &Choices::new()).unwrap();
    assert_eq!(said(&compared.yours), expected);
    assert_eq!(said(&compared.file), [""; 0]);
}

/// Runs the edits that fit the scene.
fn run_all(scene: &mut OpenScene, randoms: &[Random]) {
    for random in randoms {
        if let Some(edit) = make_edit(scene.document(), random) {
            // One that does not fit changes nothing.
            drop(scene.run(&Command::new(Author::Person, vec![edit])));
        }
    }
}

/// Chooses until nothing is left, because a choice can bring another one.
pub(super) fn choose_all(scene: &OpenScene, file: &str, sides: &[bool]) -> Choices {
    let mut choices = Choices::new();
    for _ in 0..1_000 {
        let compared = scene.compare(file, &choices).unwrap();
        let open = compared
            .clashes
            .iter()
            .filter(|clash| clash.chosen.is_none());
        let open: Vec<&Clash> = open.collect();
        if open.is_empty() {
            return choices;
        }
        for clash in open {
            let side = sides[choices.len() % sides.len()];
            let side = if side { Side::Yours } else { Side::File };
            choices.insert(
                (clash.thing, clash.topic.clone()),
                Choice {
                    side,
                    seen: clash.seen,
                },
            );
        }
    }
    panic!("the choices never end");
}

/// A comment beside a value that goes can stay.
fn without_comments(text: &str) -> String {
    let (mut left, mut at) = (String::new(), 0);
    while let Some(found) = next_piece(text, at) {
        if !matches!(found.piece, Piece::LineComment | Piece::BlockComment) {
            left.push_str(text.get(at..found.end).unwrap());
        }
        at = found.end;
    }
    left
}

/// A thing with its own name, so that it is the same one in every version.
type Simple = (Option<String>, BTreeMap<String, String>);

fn simple(text: &str) -> BTreeMap<String, Simple> {
    let document = Document::read(text).unwrap();
    let name = |thing: ThingId| document.thing(thing).unwrap().name().unwrap().into_raw();
    let all = document.all_things().into_iter();
    all.map(|thing| {
        let view = document.thing(thing).unwrap();
        let parts = view
            .parts()
            .map(|part| (part.key().into_raw(), part.text().into_raw()));
        let owner = view.owner().map(|(owner, _)| name(owner));
        (name(thing), (owner, parts.collect()))
    })
    .collect()
}

proptest! {
    /// Whatever both did, the joined scene can be read, undo brings every byte back, and redo does it again.
    #[test]
    fn any_two_scenes_come_together(
        text in soup::scene(),
        yours in prop::collection::vec(random(), 0..6),
        file in prop::collection::vec(random(), 0..6),
        sides in prop::collection::vec(any::<bool>(), 1..5),
    ) {
        let mut scene = OpenScene::from_file(&text).unwrap();
        let mut other = OpenScene::from_file(&text).unwrap();
        run_all(&mut scene, &yours);
        run_all(&mut other, &file);
        let file = other.document().write();
        let choices = choose_all(&scene, &file, &sides);
        joined(&mut scene, &file, &choices);
        let kept = Recovery::of(&scene, &SceneName::new("a.bsn", None));
        let back = Recovery::open(kept.bytes()).unwrap();
        prop_assert!(!back.lost_steps);
        prop_assert_eq!(back.scene.document().write(), scene.document().write());
    }

    /// A scene without changes becomes the file, byte for byte, and a file without changes changes nothing.
    #[test]
    fn the_changes_of_one_stay_as_they_are(
        text in soup::scene(),
        edits in prop::collection::vec(random(), 0..8),
    ) {
        let mut other = OpenScene::from_file(&text).unwrap();
        run_all(&mut other, &edits);
        let mut scene = OpenScene::from_file(&text).unwrap();
        let file = other.document().write();
        scene.keep_both(&file, &Choices::new()).unwrap();
        prop_assert_eq!(scene.document().write(), &*file);
        let compared = other.compare(&text, &Choices::new()).unwrap();
        prop_assert_eq!((compared.file.len(), compared.clashes.len()), (0, 0));
        other.keep_both(&text, &Choices::new()).unwrap();
        // The fields of a value can come in another order, and mean the same.
        let sorted = |text: &str| {
            let mut letters: Vec<char> = text.chars().collect();
            letters.sort_unstable();
            letters
        };
        let shape = |text: &str| {
            let document = Document::read(text).unwrap();
            let all = document.all_things().into_iter();
            let all = all.map(|thing| {
                let parts = document.thing(thing).unwrap().parts();
                let parts = parts.map(|part| {
                    let text = plain(&without_comments(part.text().raw())).replace("{}", "");
                    let text = (2..10).fold(text, |text, number| text.replace(&format!("Door{number}"), "Door"));
                    sorted(text.trim_start_matches("::"))
                });
                (document.tree.above(thing).count(), parts.collect::<BTreeSet<_>>())
            });
            // The lists of a thing can come in another order. Then another thing with the same name is the first one,
            // and a number keeps the values at theirs.
            let mut all = all.collect::<Vec<_>>();
            all.sort();
            all
        };
        prop_assert_eq!(shape(&other.document().write()), shape(&file));
    }

    /// Who has the scene open makes no difference, and each change that only one made is there.
    #[test]
    fn both_orders_give_the_same(
        edits in prop::collection::vec(
            (any::<bool>(), 0_u8..5, any::<Index>(), any::<Index>(), 3_u8..6),
            1..10,
        ),
    ) {
        let things = (0..6).map(|number| format!("#T{number}\nA {{ x: 1, y: 2 }} B({number})"));
        let text = things.collect::<Vec<_>>().join("\n--\n");
        let mut scenes = [(); 2].map(|()| OpenScene::from_file(&text).unwrap());
        for (at, (is_first, kind, one, two, value)) in edits.into_iter().enumerate() {
            let scene = &mut scenes[usize::from(is_first)];
            let all = scene.document().all_things();
            if all.is_empty() {
                continue;
            }
            let (one, two) = (all[one.index(all.len())], all[two.index(all.len())]);
            let value = value.to_string();
            let holder = Holder::Thing { thing: two, relationship: "Children".to_owned() };
            let set = |part: &str, field: &str| Edit::SetValue {
                things: vec![one],
                part: part.to_owned(),
                field: field.parse().unwrap(),
                value: value.clone(),
            };
            let edit = match kind {
                0 => set("A", "x"),
                1 => set("B", "0"),
                2 => Edit::Move { things: vec![one], place: Place::LastIn(holder) },
                3 => Edit::Remove { things: vec![one] },
                _ => Edit::Add {
                    place: Place::LastIn(holder),
                    things: format!("#N{at}\nA {{ x: {value}, y: 2 }} B(0)"),
                },
            };
            // A thing does not move into itself.
            drop(scene.run(&Command::new(Author::Person, vec![edit])));
        }
        let [mut one, mut two] = scenes;
        let (first, second) = (one.document().write(), two.document().write());
        let compared = one.compare(&second, &Choices::new()).unwrap();
        let other = two.compare(&first, &Choices::new()).unwrap();
        prop_assert_eq!(said(&compared.yours), said(&other.file));
        prop_assert_eq!(said(&compared.file), said(&other.yours));
        let clashes = |it: &Comparison| -> BTreeSet<_> {
            it.clashes.iter().map(|clash| (clash.name.clone().map(Foreign::into_raw), clash.topic.clone())).collect()
        };
        // Two that went into each other are asked about by the one that the open scene moved.
        if compared.clashes.iter().chain(&other.clashes).all(|clash| clash.topic != Topic::Place) {
            prop_assert_eq!(clashes(&compared), clashes(&other));
        }
        if compared.clashes.is_empty() {
            let one = simple(&joined(&mut one, &second, &Choices::new()));
            let two = simple(&joined(&mut two, &first, &Choices::new()));
            prop_assert_eq!(&one, &two);
            let [start, first, second] = [&*text, &*first, &*second].map(simple);
            for (name, now) in &one {
                let was = start.get(name);
                let changed = [&first, &second].map(|it| it.get(name).filter(|it| Some(*it) != was));
                let parts = changed.into_iter().flatten().flat_map(|(_, parts)| parts);
                for (key, text) in parts {
                    let old = was.and_then(|(_, parts)| parts.get(key));
                    prop_assert!(old == Some(text) || now.1.get(key) == Some(text), "{name} {key}");
                }
            }
        }
    }
}
