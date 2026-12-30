// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Random edits on random scenes, and what must hold after each of them.

use std::collections::{BTreeMap, BTreeSet};

use proptest::prelude::*;
use proptest::sample::Index;
use wrensmith_bsn::trivia::next_piece;
use wrensmith_bsn::{Fields, PartKind, ValueKind};
use wrensmith_project::Foreign;

use super::*;
use crate::command::{Author, Edit, Gesture, Holder, Place};
use crate::document::Tree;
use crate::file::Recovery;

#[path = "../../../wrensmith_bsn/tests/it/soup.rs"]
#[expect(
    dead_code,
    reason = "the texts that are no scenes are for the reader alone"
)]
mod soup;

/// What a view of the scene knows. It only follows the changes that it hears of.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct Mirror(BTreeMap<ThingId, Seat>);

#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct Seat {
    owner: Option<(ThingId, String)>,
    before: Option<ThingId>,
    parts: BTreeMap<String, Vec<String>>,
}

fn without_space(text: &str) -> String {
    let (mut out, mut at) = (String::new(), 0);
    while let Some(found) = next_piece(text, at) {
        if !found.piece.is_trivia() {
            out.push_str(text.get(at..found.end).unwrap());
        }
        at = found.end;
    }
    out
}

impl Mirror {
    fn of(document: &Document) -> Self {
        let mut mirror = Self::default();
        for thing in document.all_things() {
            mirror.look_at_all(document, thing);
        }
        mirror
    }

    fn look_at_all(&mut self, document: &Document, thing: ThingId) {
        self.0.insert(thing, Seat::default());
        self.look_at_place(document, thing);
        let keys: Vec<String> = document
            .thing(thing)
            .unwrap()
            .parts()
            .map(|part| part.key().into_raw())
            .collect();
        for key in keys {
            self.look_at_part(document, thing, key);
        }
    }

    fn look_at_place(&mut self, document: &Document, thing: ThingId) {
        let view = document.thing(thing).unwrap();
        let seat = self.0.get_mut(&thing).unwrap();
        seat.owner = view.owner().map(|(owner, list)| (owner, list.into_raw()));
        seat.before = view.before();
    }

    fn look_at_part(&mut self, document: &Document, thing: ThingId, key: String) {
        let parts = document.thing(thing).unwrap().parts();
        let same = parts.filter(|part| *part.key().raw() == key);
        // A move changes the space at the start of lines, which means nothing to a view.
        let texts: Vec<String> = same.map(|part| without_space(part.text().raw())).collect();
        let seat = self.0.get_mut(&thing).unwrap();
        if texts.is_empty() {
            seat.parts.remove(&key);
        } else {
            seat.parts.insert(key, texts);
        }
    }

    /// Follows the changes as [`Changes`] tells it to.
    fn follow(&mut self, document: &Document, changes: &Changes) {
        for thing in &changes.added {
            assert!(!self.0.contains_key(thing), "it was there: {thing}");
            self.look_at_all(document, *thing);
        }
        for thing in &changes.moved {
            assert!(self.0.contains_key(thing), "it was not there: {thing}");
        }
        for changed in &changes.parts {
            for key in &changed.keys {
                self.look_at_part(document, changed.thing, key.clone());
            }
        }
        for thing in &changes.removed {
            assert!(self.0.remove(thing).is_some(), "it was gone: {thing}");
        }
        // Who stands before whom follows from the places of the others.
        let all: Vec<ThingId> = self.0.keys().copied().collect();
        let moved: BTreeSet<ThingId> = changes.moved.iter().copied().collect();
        for thing in all {
            let old = self.0.get(&thing).unwrap().owner.clone();
            self.look_at_place(document, thing);
            let new = &self.0.get(&thing).unwrap().owner;
            assert!(old == *new || moved.contains(&thing) || changes.added.contains(&thing));
        }
    }
}

/// Checks what is always true of an open scene.
fn is_sound(scene: &OpenScene) {
    let tree = &scene.document.tree;
    let text = scene.document.write();
    let read = Document::read(&text).unwrap_or_else(|mistake| panic!("{mistake}\n{text}"));
    let shape = |tree: &Tree| -> Vec<(usize, Vec<String>)> {
        let all = tree.all_of(tree.top).into_iter();
        all.map(|thing| {
            let parts = tree.things.get(&thing).unwrap().parts.iter();
            let parts = parts.map(|part| part.core().to_owned()).collect();
            (tree.above(thing).count(), parts)
        })
        .collect()
    };
    assert_eq!(shape(tree), shape(&read.tree), "{text}");
    assert_eq!(tree.weight.bytes, text.trim_start_matches('\u{feff}').len());
    assert_eq!(tree.weight.parts, read.tree.weight.parts);
    // Nothing stays in memory that no step can bring back.
    let mut known: BTreeSet<ThingId> = tree.all_of(tree.top).into_iter().collect();
    for held in scene.done.iter().chain(&scene.undone).flat_map(Step::held) {
        match held {
            Held::Thing(thing) => known.extend(tree.with_all_in_it(thing)),
            Held::List(list) => known.extend(tree.all_of(list)),
        }
    }
    assert_eq!(known, tree.things.keys().copied().collect());
}

#[derive(Clone, Debug)]
enum Action {
    Edit(Vec<Random>, Option<u64>),
    Undo,
    Redo,
    GoTo(Index),
    /// The file is saved, and another program writes this.
    ReadAgain(String),
    /// The scene as it is, with a piece cut out and put somewhere else.
    Shuffle(Index, Index, Index),
    Crash,
}

#[derive(Clone, Debug)]
struct Random {
    kind: u8,
    things: Vec<Index>,
    place: Index,
    where_to: u8,
    text: String,
    pick: Index,
}

fn random() -> impl Strategy<Value = Random> {
    let things = prop::collection::vec(any::<Index>(), 1..4);
    (
        0_u8..12,
        things,
        any::<Index>(),
        0_u8..6,
        soup::scene(),
        any::<Index>(),
    )
        .prop_map(|(kind, things, place, where_to, text, pick)| Random {
            kind,
            things,
            place,
            where_to,
            text,
            pick,
        })
}

fn action() -> impl Strategy<Value = Action> {
    let edits = prop::collection::vec(random(), 1..3);
    let gesture = prop::option::weighted(0.4, 0_u64..2);
    prop_oneof![
        12 => (edits, gesture).prop_map(|(edits, gesture)| Action::Edit(edits, gesture)),
        3 => Just(Action::Undo),
        2 => Just(Action::Redo),
        1 => any::<Index>().prop_map(Action::GoTo),
        1 => soup::scene().prop_map(Action::ReadAgain),
        2 => any::<(Index, Index, Index)>().prop_map(|(a, b, c)| Action::Shuffle(a, b, c)),
        1 => Just(Action::Crash),
    ]
}

/// Finds a value in a part, and the way to it.
fn some_field(part: &wrensmith_bsn::Part<'_>, pick: Index) -> Option<(String, bool)> {
    let (PartKind::Component { fields, .. }
    | PartKind::Template { fields, .. }
    | PartKind::TemplateValue { fields, .. }) = &part.kind
    else {
        return None;
    };
    let mut found = Vec::new();
    let mut waiting = vec![(String::new(), fields)];
    while let Some((way, fields)) = waiting.pop() {
        let mut inside = Vec::new();
        match fields {
            Fields::None => {}
            Fields::Named { values, .. } => {
                inside.extend(
                    values
                        .iter()
                        .map(|value| (value.name.to_owned(), &value.value)),
                );
            }
            Fields::Listed { values, .. } => {
                let values = values.iter().enumerate();
                inside.extend(values.map(|(at, value)| (at.to_string(), &value.value)));
            }
        }
        // One that is not there yet.
        let new = match fields {
            Fields::Listed { values, .. } => values.len().to_string(),
            _ => "newest".to_owned(),
        };
        found.push((format!("{way}{new}"), false));
        for (step, value) in inside {
            found.push((format!("{way}{step}"), true));
            if let ValueKind::Type { fields, .. } = &value.kind {
                waiting.push((format!("{way}{step}."), fields));
            }
        }
    }
    let at = pick.index(found.len());
    found.into_iter().nth(at)
}

/// Turns random numbers into an edit that fits the scene, most of the time.
fn make_edit(document: &Document, random: &Random) -> Option<Edit> {
    let all = document.all_things();
    let thing = |index: &Index| (!all.is_empty()).then(|| all[index.index(all.len())]);
    let first = random.things.first().and_then(thing);
    let things: Vec<ThingId> = random.things.iter().filter_map(thing).collect();
    let holder = match thing(&random.place) {
        Some(thing) if random.where_to > 2 => Holder::Thing {
            thing,
            relationship: if random.where_to == 5 {
                "a::Riders"
            } else {
                "Children"
            }
            .to_owned(),
        },
        _ => Holder::Top,
    };
    let place = match (random.where_to, thing(&random.place)) {
        (0, Some(thing)) => Place::Before(thing),
        (1, Some(thing)) => Place::After(thing),
        (2 | 3, _) => Place::FirstIn(holder),
        _ => Place::LastIn(holder),
    };
    let text = random.text.clone();
    if random.kind < 2 {
        return Some(Edit::Paste {
            place,
            things: text,
        });
    }
    let first = first?;
    let parts: Vec<_> = document.thing(first)?.parts().collect();
    let part = (!parts.is_empty()).then(|| parts[random.pick.index(parts.len())]);
    let key = part.map_or_else(|| "Nobody".to_owned(), |part| part.key().into_raw());
    let field = part.and_then(|part| some_field(&part.read()?, random.pick));
    // The first component of the random scene, for an edit that needs one.
    let new = Document::read(&text).ok().and_then(|scene| {
        let parts = scene.things().flat_map(|thing| thing.parts());
        parts.map(|part| part.text().into_raw()).next()
    });
    let new = new.unwrap_or_else(|| "New { a: 1 }".to_owned());
    Some(match random.kind {
        2 => Edit::Remove { things },
        3 => Edit::Duplicate { things },
        4 => Edit::Rename {
            thing: first,
            name: [None, Some("Gate"), Some("Main \"Gate\""), Some("Door")]
                [usize::from(random.where_to % 4)]
            .map(ToOwned::to_owned),
        },
        5 | 6 => Edit::Move { things, place },
        7 | 8 => {
            let (field, _) = field?;
            Edit::SetValue {
                things: vec![first],
                part: key,
                field: field.parse().ok()?,
                value: ["1.5", "B {\n  c: \"x\ny\",\n}", "#Door"][usize::from(random.where_to % 3)]
                    .to_owned(),
            }
        }
        9 => {
            let (field, _) = field.filter(|(_, is_there)| *is_there)?;
            Edit::ResetValue {
                things: vec![first],
                part: key,
                field: field.parse().ok()?,
            }
        }
        10 => Edit::AddPart { things, part: new },
        _ if random.where_to < 3 => Edit::RemovePart {
            things: vec![first],
            part: key,
        },
        _ => Edit::ReplacePart {
            things: vec![first],
            part: key,
            new,
        },
    })
}

/// Checks that only one place of the text differs, and that it lies in the part that was meant.
fn only_the_part_differs(before: &str, after: &str, part: &str) {
    let same = |(a, b): &(u8, u8)| a == b;
    let start = before.bytes().zip(after.bytes()).take_while(same).count();
    let end = before
        .bytes()
        .rev()
        .zip(after.bytes().rev())
        .take_while(same)
        .count();
    let differs = before.len().saturating_sub(start + end);
    assert!(differs <= part.len(), "{before:?}\n{after:?}");
}

fn run_edit(scene: &mut OpenScene, randoms: &[Random], gesture: Option<u64>) -> Option<Done> {
    let edits = randoms
        .iter()
        .filter_map(|random| make_edit(&scene.document, random));
    let edits: Vec<Edit> = edits.collect();
    let mut command = Command::new(Author::Person, edits.clone());
    command.gesture = gesture.map(Gesture);
    let before = (
        scene.document.write(),
        scene.document.tree.next,
        scene.steps().count(),
    );
    let part = match edits.as_slice() {
        [Edit::SetValue { things, part, .. }] => {
            let mut parts = scene.document.thing(things[0]).unwrap().parts();
            // Several parts can have this key, and any of them can be the one.
            parts.any(|other| other.key().raw() == part).then(|| {
                let parts = scene.document.thing(things[0]).unwrap().parts();
                let same = parts.filter(|other| other.key().raw() == part);
                same.map(|part| part.text().into_raw())
                    .max_by_key(String::len)
                    .unwrap()
            })
        }
        _ => None,
    };
    match scene.run(&command) {
        Ok(done) => {
            let after = scene.document.write();
            if let Some(part) = part {
                only_the_part_differs(&before.0, &after, &part);
            }
            assert!(done.step.is_some() || before.0 == after);
            Some(done)
        }
        Err(error) => {
            assert!(!matches!(error.reason, EditError::Broken(_)), "{edits:?}");
            let now = (
                scene.document.write(),
                scene.document.tree.next,
                scene.steps().count(),
            );
            assert_eq!(before, now, "{error:?}");
            None
        }
    }
}

proptest! {
    #[test]
    fn edits_undo_and_crashes_keep_every_byte(
        text in soup::scene(),
        actions in prop::collection::vec(action(), 1..14),
    ) {
        let mut scene = OpenScene::from_file(&text).unwrap();
        is_sound(&scene);
        let mut mirror = Mirror::of(&scene.document);
        // The text after each step that is in the list, and the one before the first.
        let mut texts: BTreeMap<Option<StepId>, String> = BTreeMap::from([(None, text.clone())]);
        for action in actions {
            let done = match action {
                Action::Edit(randoms, gesture) => run_edit(&mut scene, &randoms, gesture),
                Action::Undo => scene.undo().unwrap(),
                Action::Redo => scene.redo().unwrap(),
                Action::GoTo(index) => {
                    let steps: Vec<_> = scene.steps().map(|step| step.id).collect();
                    let at = index.index(steps.len() + 1);
                    scene.go_to(at.checked_sub(1).map(|at| steps[at])).unwrap()
                }
                Action::ReadAgain(other) => {
                    let done = scene.read_again_over_edits(&other).unwrap();
                    prop_assert_eq!(scene.document.write(), other);
                    prop_assert!(!scene.has_unsaved_edits());
                    Some(done)
                }
                Action::Shuffle(from, to, at) => {
                    let mut letters: Vec<char> = scene.document.write().chars().collect();
                    if letters.is_empty() {
                        continue;
                    }
                    let (from, to) = (from.index(letters.len()), to.index(letters.len()));
                    let cut: Vec<char> = letters.drain(from.min(to)..from.max(to)).collect();
                    let at = at.index(letters.len() + 1);
                    letters.splice(at..at, cut);
                    let other: String = letters.into_iter().collect();
                    let before = scene.document.write();
                    let done = scene.read_again_over_edits(&other).ok();
                    let expected = if done.is_some() { other } else { before };
                    prop_assert_eq!(scene.document.write(), expected);
                    done
                }
                Action::Crash => {
                    let kept = Recovery::of(&scene, "a.bsn");
                    let steps: Vec<_> = scene.steps().collect();
                    let recovered = Recovery::open(kept.bytes()).unwrap();
                    prop_assert!(!recovered.lost_steps);
                    prop_assert_eq!(recovered.scene.document.write(), scene.document.write());
                    prop_assert_eq!(recovered.scene.steps().collect::<Vec<_>>(), steps);
                    prop_assert_eq!(recovered.scene.saved, scene.saved);
                    scene = recovered.scene;
                    prop_assert_eq!(&Mirror::of(&scene.document), &mirror);
                    None
                }
            };
            is_sound(&scene);
            if let Some(done) = done {
                mirror.follow(&scene.document, &done.changes);
            }
            prop_assert_eq!(&Mirror::of(&scene.document), &mirror);
            let now = scene.done.back().map(|step| step.id);
            let known: BTreeSet<_> = scene.steps().map(|step| Some(step.id)).collect();
            texts.retain(|step, _| step.is_none() || known.contains(step));
            texts.insert(now, scene.document.write());
        }
        let last = scene.document.write();
        let count = scene.done.len();
        while !scene.done.is_empty() {
            scene.undo().unwrap();
            let now = scene.done.back().map(|step| step.id);
            prop_assert_eq!(Some(&scene.document.write()), texts.get(&now));
        }
        prop_assert_eq!(scene.document.write(), text);
        for _ in 0..count {
            scene.redo().unwrap();
        }
        prop_assert_eq!(scene.document.write(), last);
        is_sound(&scene);
    }

    /// With a short list, the oldest steps go and the others still work.
    #[test]
    fn a_full_list_forgets_the_oldest(
        text in soup::scene(),
        edits in prop::collection::vec(prop::collection::vec(random(), 1..2), 1..12),
    ) {
        let mut scene = OpenScene::from_file(&text).unwrap();
        scene.set_limits(HistoryLimits { steps: 3, bytes: 1 << 20 });
        for randoms in edits {
            run_edit(&mut scene, &randoms, None);
            prop_assert!(scene.steps().count() <= 3);
            is_sound(&scene);
        }
        let last = scene.document.write();
        while scene.undo().unwrap().is_some() {
            is_sound(&scene);
        }
        while scene.redo().unwrap().is_some() {}
        prop_assert_eq!(scene.document.write(), last);
    }
}

#[test]
fn the_name_of_an_author_is_kept() {
    let mut scene = OpenScene::from_file("#A").unwrap();
    let thing = scene.document.all_things()[0];
    let author = Author::Agent {
        tool: Foreign::from("claude"),
        task: Foreign::from("make a door"),
    };
    let edit = Edit::Rename {
        thing,
        name: Some("Door".to_owned()),
    };
    scene
        .run(&Command::new(author.clone(), vec![edit]))
        .unwrap();
    let kept = Recovery::of(&scene, "a.bsn");
    let recovered = Recovery::open(kept.bytes()).unwrap();
    assert_eq!(recovered.scene.steps().next().unwrap().author, author);
}
