// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Comparing and joining a scene and its file after another program changed the file.
//!
//! There are three versions: the common start, which is what both had last, the open scene and the file. A change is what
//! differs from the start: a thing, its place, its name, a part or one value. Changes of both go together unless they are
//! about the same. Then a person chooses. The joined scene begins with the text of the file, and the changes of the
//! scene go into it, so comments and space of the file stay.

mod apart;
mod changes;
mod list;
#[cfg(test)]
mod nothing_lost;
mod plan;
#[cfg(test)]
mod tests;
mod values;
mod version;
mod write;

use std::collections::{BTreeMap, HashMap, VecDeque};

use wrensmith_bsn::Mistake;
use wrensmith_place::Foreign;

use crate::document::{Document, Kind, ThingId, Tree, name_in, pointers_in};
use crate::edit::{EditError, FieldPath};
use crate::reload;
use plan::Plan;
use values::Three;
pub(crate) use values::plain;
use version::{Row, Version};

/// What both had last, with the things of the open scene that were in it.
#[derive(Debug, Default)]
pub(crate) struct Start {
    pub(crate) text: String,
    /// The things, in the order of the text.
    pub(crate) things: Vec<ThingId>,
}

impl Start {
    /// Notes a scene as it is now.
    pub(crate) fn of(document: &Document) -> Self {
        Self {
            text: document.write(),
            things: document.all_things(),
        }
    }

    /// Returns about how many bytes it takes.
    pub(crate) fn memory(&self) -> usize {
        let things = self.things.len().saturating_mul(size_of::<ThingId>());
        self.text.len().saturating_add(things)
    }

    /// Notes another text, with the things of the open scene that are the same.
    #[cfg(feature = "saving")]
    pub(crate) fn matched(text: &str, tree: &Tree) -> Result<Self, Mistake> {
        let read = Document::read(text)?;
        let pairs = reload::same_things(tree, &read.tree);
        // A thing that the open scene does not have gets a number that no thing has.
        let things = read.all_things().into_iter().zip(0..);
        let things = things.map(|(thing, at)| {
            let same = pairs.get(&thing).copied();
            same.unwrap_or(nobody(at))
        });
        Ok(Self {
            text: text.to_owned(),
            things: things.collect(),
        })
    }
}

/// Returns a number that no thing has, for one that is in the file alone.
const fn nobody(at: u64) -> ThingId {
    ThingId(u64::MAX.saturating_sub(at))
}

/// The two that changed a scene.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Side {
    /// The open scene.
    Yours,
    /// The file.
    File,
}

/// What a change of a thing is about.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Topic {
    /// Whether the thing is there.
    Exists,
    /// The thing that it is in.
    Place,
    /// Where it stands among the others in its list. The question about it is about the order of the whole list.
    Order,
    /// What it is called.
    Name,
    /// A whole part, by its key.
    Part(String),
    /// One value of a part.
    Value {
        /// The key of the part.
        part: String,
        /// The way to the value.
        field: FieldPath,
    },
}

/// What is different about a thing.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Change {
    /// What it is about.
    pub topic: Topic,
    /// What it was. Nothing when it was not there.
    pub was: Option<Foreign<String>>,
    /// What it is now. Nothing when it is gone.
    pub now: Option<Foreign<String>>,
}

/// What tells a thing from others with the same name. It is empty when there are none.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ToldApart {
    /// The names of what it is in, as far up as it takes, such as `Farm › Barn`.
    pub inside: Option<Foreign<String>>,
    /// Its number among those that are in the same, counted from 1.
    pub number: Option<usize>,
}

/// How a thing differs from the common start.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DifferenceKind {
    /// It is new, with everything in it.
    Added,
    /// It is gone, with everything in it.
    Deleted,
    /// Something about it changed.
    Changed(Vec<Change>),
}

/// A thing that one of the two changed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Difference {
    /// The thing in the open scene. Nothing when only the file has it.
    pub thing: Option<ThingId>,
    /// What it is called there.
    pub name: Option<Foreign<String>>,
    /// What tells it from others with that name.
    pub apart: ToldApart,
    /// What is different.
    pub kind: DifferenceKind,
    /// The thing that it is in, or itself, when the other one deleted that. The [`Clash`] about that thing decides about
    /// this change too.
    pub goes_with: Option<ThingId>,
}

/// Something that both changed in another way, so a person has to choose.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Clash {
    /// The thing. It can be gone from the open scene.
    pub thing: ThingId,
    /// What it is called.
    pub name: Option<Foreign<String>>,
    /// What tells it from others with that name.
    pub apart: ToldApart,
    /// What both changed.
    pub topic: Topic,
    /// What it was.
    pub was: Option<Foreign<String>>,
    /// What it is in the open scene. Nothing when it is gone.
    pub yours: Option<Foreign<String>>,
    /// What it is in the file. Nothing when it is gone.
    pub file: Option<Foreign<String>>,
    /// What the thing may be called in the file, when it is gone there and a new one like it came. When the scene counts,
    /// both are there.
    pub renamed_to: Option<Foreign<String>>,
    /// The side with a name that no value can find, because another thing has it, while a new value of the other side
    /// points to this one.
    pub not_found_with: Option<Side>,
    /// What the person chose.
    pub chosen: Option<Side>,
    /// What tells these contents from others, for [`Choice::seen`].
    pub seen: u64,
}

/// What a person chose for a [`Clash`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Choice {
    /// Which of the two counts.
    pub side: Side,
    /// [`Clash::seen`]. With other contents, the choice no longer counts.
    pub seen: u64,
}

/// The choice for each [`Clash`]. One that fits no clash changes nothing.
pub type Choices = BTreeMap<(ThingId, Topic), Choice>;

/// What is different between an open scene and its file.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Comparison {
    /// What the open scene changed.
    pub yours: Vec<Difference>,
    /// What the file changed.
    pub file: Vec<Difference>,
    /// What both changed in another way. A choice can bring another one, as when things go into each other.
    pub clashes: Vec<Clash>,
    /// The file still has changes that somebody undid here. Keeping both brings them back.
    pub brings_back: bool,
}

impl Comparison {
    /// Returns how many choices are still missing.
    #[must_use]
    pub fn left_to_choose(&self) -> usize {
        let open = self.clashes.iter().filter(|clash| clash.chosen.is_none());
        open.count()
    }
}

/// A reason why a scene and its file cannot be joined. Nothing changed.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum JoinError {
    /// The file is no scene now.
    #[error("the file on the disk is no scene")]
    NoScene(#[from] Mistake),
    /// Both changed the same thing, and nobody chose yet.
    #[error("{0} choices are missing")]
    NotChosen(usize),
    /// The joined scene would be too large, or it is a mistake in Wrensmith.
    #[error("the scene and its file cannot be joined")]
    Refused(#[from] EditError),
}

/// A scene with the changes of both.
pub(crate) struct Joined {
    pub(crate) document: Document,
    /// Its things that are in the open scene too, each with the one there.
    pub(crate) same: BTreeMap<ThingId, ThingId>,
    /// For each thing of the file, which one of the joined scene it is, and which one of the open scene it was.
    in_file: Vec<(Option<usize>, Option<ThingId>)>,
}

impl Joined {
    /// Returns the next common start: the file, with the things of the open scene after it followed this one.
    pub(crate) fn start(&self, text: &str, followed: &Document) -> Start {
        let all = followed.all_things();
        let things = self.in_file.iter().zip(0..).map(|((place, was), at)| {
            let now = place.and_then(|place| all.get(place).copied());
            now.or(*was).unwrap_or(nobody(at))
        });
        Start {
            text: text.to_owned(),
            things: things.collect(),
        }
    }
}

/// The three versions and what happens with each thing.
pub(crate) struct Join<'a> {
    versions: Three<Version<'a>>,
    plan: Plan,
    /// The things of the open scene by their numbers, also those that are gone from it.
    things: BTreeMap<Row, ThingId>,
}

impl<'a> Join<'a> {
    /// Compares the three. The things of `start` stand for those of `yours` in the same order.
    pub(crate) fn new(
        start: &'a Document,
        things: &[ThingId],
        yours: &'a Document,
        file: &'a Document,
        choices: &Choices,
    ) -> Self {
        let [in_start, in_yours, in_file] = number(start, things, yours, file);
        let start = Version::new(&start.tree, in_start, None);
        let yours = Version::new(&yours.tree, in_yours, Some(&start));
        let file = Version::new(&file.tree, in_file, Some(&start));
        let versions = [start, yours, file];
        let things: BTreeMap<Row, ThingId> = things.iter().copied().enumerate().collect();
        let plan = Plan::new(&versions, &things, choices);
        Self {
            versions,
            plan,
            things,
        }
    }

    pub(crate) fn comparison(&self) -> Comparison {
        list::compare(&self.versions, &self.plan, &self.things)
    }

    /// Returns how many choices are missing.
    pub(crate) fn missing(&self) -> usize {
        let open = self.plan.clashes.values();
        open.filter(|open| open.chosen.is_none()).count()
    }

    /// Writes the joined scene.
    pub(crate) fn write(&self) -> Result<Joined, JoinError> {
        let (document, rows) = write::write(&self.versions, &self.plan)?;
        let [_, yours, file] = &self.versions;
        let same = rows.iter();
        let same = same.filter_map(|(thing, row)| Some((*thing, yours.thing(*row)?)));
        let same = same.collect();
        let places = document.all_things().into_iter().zip(0_usize..);
        let places = places.filter_map(|(thing, place)| Some((*rows.get(&thing)?, place)));
        let places: BTreeMap<Row, usize> = places.collect();
        let in_file = file.tree.all_of(file.tree.top).into_iter();
        let in_file = in_file.map(|thing| {
            let row = file.row(thing);
            let place = row.and_then(|row| places.get(&row).copied());
            (place, row.and_then(|row| self.things.get(&row).copied()))
        });
        Ok(Joined {
            in_file: in_file.collect(),
            document,
            same,
        })
    }
}

/// Gives every thing a number that is the same in the three versions. Those of the start come first.
fn number(
    start: &Document,
    things: &[ThingId],
    yours: &Document,
    file: &Document,
) -> Three<HashMap<ThingId, Row>> {
    let in_start: HashMap<ThingId, Row> = start.all_things().into_iter().zip(0..).collect();
    let all = yours.all_things();
    let known: HashMap<ThingId, Row> = things.iter().copied().zip(0..).collect();
    let mut in_yours: HashMap<ThingId, Row> = HashMap::new();
    let mut next = in_start.len().max(things.len());
    for thing in &all {
        let row = known.get(thing).copied().unwrap_or_else(|| {
            next = next.saturating_add(1);
            next
        });
        in_yours.insert(*thing, row);
    }
    let pairs = reload::same_things(&start.tree, &file.tree);
    let mut in_file: HashMap<ThingId, Row> = HashMap::new();
    for (thing, same) in pairs {
        if let Some(row) = in_start.get(&same) {
            in_file.insert(thing, *row);
        }
    }
    pair_new(&known, yours, &in_yours, file, &mut in_file);
    for thing in file.all_things() {
        in_file.entry(thing).or_insert_with(|| {
            next = next.saturating_add(1);
            next
        });
    }
    [in_start, in_yours, in_file]
}

/// Gives a new thing that both added in the same way one number.
fn pair_new(
    known: &HashMap<ThingId, Row>,
    yours: &Document,
    in_yours: &HashMap<ThingId, Row>,
    file: &Document,
    in_file: &mut HashMap<ThingId, Row>,
) {
    let holder = |tree: &Tree, rows: &HashMap<ThingId, Row>, thing: ThingId| {
        let Some(owner) = tree.owner(thing) else {
            return Some(None);
        };
        rows.get(&owner).map(|row| Some(*row))
    };
    let mut waiting: HashMap<(Option<Row>, String), VecDeque<ThingId>> = HashMap::new();
    for thing in yours.all_things() {
        if known.contains_key(&thing) {
            continue;
        }
        if let Some(owner) = holder(&yours.tree, in_yours, thing)
            && yours
                .tree
                .owner(thing)
                .is_none_or(|owner| known.contains_key(&owner))
        {
            let text = plain(&yours.tree.copy(thing));
            waiting.entry((owner, text)).or_default().push_back(thing);
        }
    }
    if waiting.is_empty() {
        return;
    }
    let (names, other_names) = (by_name(&yours.tree), by_name(&file.tree));
    for thing in file.all_things() {
        if in_file.contains_key(&thing) {
            continue;
        }
        let Some(owner) = holder(&file.tree, in_file, thing) else {
            continue;
        };
        let text = plain(&file.tree.copy(thing));
        let same = waiting
            .get_mut(&(owner, text))
            .and_then(VecDeque::pop_front);
        let Some(same) = same else {
            continue;
        };
        let (own, other) = (
            yours.tree.with_all_in_it(same),
            file.tree.with_all_in_it(thing),
        );
        // The same text means something else when a value in it points to another thing.
        let points_to_the_same = |name: &String| {
            let (one, two) = (names.get(name), other_names.get(name));
            let place = |all: &[ThingId], thing: Option<&ThingId>| {
                all.iter().position(|other| Some(other) == thing)
            };
            let row = one.and_then(|thing| in_yours.get(thing));
            row == two.and_then(|thing| in_file.get(thing))
                || place(&own, one).is_some_and(|at| place(&other, two) == Some(at))
        };
        // What was there before and went into it has to be the same thing in both.
        let mut pairs = own.iter().zip(&other);
        let fits = pairs.all(|(own, other)| known.get(own) == in_file.get(other));
        if !fits
            || !pointers_of(&yours.tree, &own)
                .iter()
                .all(points_to_the_same)
        {
            continue;
        }
        for (own, other) in own.into_iter().zip(other) {
            if let Some(row) = in_yours.get(&own) {
                in_file.insert(other, *row);
            }
        }
    }
}

/// Returns the first thing with each name, which is the one that a value means.
fn by_name(tree: &Tree) -> HashMap<String, ThingId> {
    let mut names = HashMap::new();
    for thing in tree.all_of(tree.top) {
        let parts = tree.things.get(&thing).into_iter();
        let parts = parts.flat_map(|thing| thing.parts.iter());
        for part in parts.filter(|part| matches!(part.kind, Kind::Name)) {
            if let Some(name) = name_in(part) {
                names.entry(name).or_insert(thing);
            }
        }
    }
    names
}

/// Returns the names that values of these things point to.
fn pointers_of(tree: &Tree, things: &[ThingId]) -> Vec<String> {
    let things = things.iter().filter_map(|thing| tree.things.get(thing));
    let parts = things.flat_map(|thing| thing.parts.iter());
    let names = parts.flat_map(pointers_in);
    names.map(|(name, _)| name).collect()
}
