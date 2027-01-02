// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! One of the three versions of a scene, with the same number for the same thing in all of them.

use std::collections::{BTreeMap, HashMap};

use wrensmith_bsn::trivia::{Piece, next_piece};

use crate::document::{Kind, ListId, Part, ThingId, Tree, is_name_part, name_in, pointers_in};
use crate::edit::{is_same_list, replace_all};

/// The number of a thing in all versions.
pub(super) type Row = usize;

/// A list: the thing that has it, or none for the scene itself, and the relationship.
pub(super) type Spot = (Option<Row>, String);

/// The group of the parts that give a thing its name.
pub(super) const NAME: &str = "#";

/// Stands for a name in a value that points to a thing, with the number of that thing behind it. So a value means the
/// same in all versions, also when the thing has another name in one of them.
const MARK: &str = "wrensmith_joins_";

pub(super) struct Version<'a> {
    pub(super) tree: &'a Tree,
    rows: HashMap<ThingId, Row>,
    things: BTreeMap<Row, ThingId>,
    /// The first thing with each name, which is the one that a value means.
    names: HashMap<String, Row>,
    /// The same for the common start. A value can still have the name of a thing that is gone.
    old_names: HashMap<String, Row>,
    /// Where each list stands among the others.
    places: HashMap<Spot, usize>,
    /// The things of each list, in their order.
    pub(super) lists: BTreeMap<Spot, Vec<Row>>,
    /// Where each thing is, and the relationship as it is written there.
    seats: BTreeMap<Row, (Spot, String)>,
}

impl<'a> Version<'a> {
    pub(super) fn new(tree: &'a Tree, rows: HashMap<ThingId, Row>, start: Option<&Self>) -> Self {
        let mut version = Self {
            tree,
            things: rows.iter().map(|(thing, row)| (*row, *thing)).collect(),
            rows,
            names: HashMap::new(),
            places: HashMap::new(),
            old_names: start.map(|start| start.names.clone()).unwrap_or_default(),
            lists: BTreeMap::new(),
            seats: BTreeMap::new(),
        };
        version.seat_all(tree.top, None, "");
        for thing in tree.all_of(tree.top) {
            let Some(row) = version.row(thing) else {
                continue;
            };
            if let Some(name) = version.short_name(row) {
                version.names.entry(name).or_insert(row);
            }
            for part in version.parts(row) {
                if let Some(list) = part.list() {
                    version.seat_all(list, Some(row), &part.key());
                }
            }
        }
        version
    }

    fn seat_all(&mut self, list: ListId, owner: Option<Row>, written: &str) {
        let is_children = is_same_list(written, "Children");
        let relationship = if is_children { "Children" } else { written };
        let spot = (owner, relationship.to_owned());
        for thing in self.tree.children(list) {
            if let Some(row) = self.row(thing) {
                let count = self.lists.len();
                self.places.entry(spot.clone()).or_insert(count);
                self.lists.entry(spot.clone()).or_default().push(row);
                self.seats.insert(row, (spot.clone(), written.to_owned()));
            }
        }
    }

    pub(super) fn has(&self, row: Row) -> bool {
        self.things.contains_key(&row)
    }

    pub(super) fn thing(&self, row: Row) -> Option<ThingId> {
        self.things.get(&row).copied()
    }

    pub(super) fn row(&self, thing: ThingId) -> Option<Row> {
        self.rows.get(&thing).copied()
    }

    pub(super) fn rows(&self) -> impl Iterator<Item = Row> + '_ {
        self.things.keys().copied()
    }

    pub(super) fn parts(&self, row: Row) -> &'a [Part] {
        let thing = self.things.get(&row);
        let thing = thing.and_then(|thing| self.tree.things.get(thing));
        thing.map_or(&[], |thing| &thing.parts)
    }

    pub(super) fn spot(&self, row: Row) -> Option<&Spot> {
        self.seats.get(&row).map(|(spot, _)| spot)
    }

    /// Returns where a list stands among the others.
    pub(super) fn place(&self, spot: &Spot) -> Option<usize> {
        self.places.get(spot).copied()
    }

    /// Returns the relationship of a thing to the one that has it, as it is written.
    pub(super) fn relationship(&self, row: Row) -> Option<&str> {
        self.seats.get(&row).map(|(_, written)| &**written)
    }

    pub(super) fn owner(&self, row: Row) -> Option<Row> {
        self.spot(row)?.0
    }

    /// Returns the name behind `#`. The last one counts.
    pub(super) fn short_name(&self, row: Row) -> Option<String> {
        let mut parts = self.parts(row).iter().rev();
        name_in(parts.find(|part| matches!(part.kind, Kind::Name))?)
    }

    /// Whether a value can point to the thing, because it is the first one with its name.
    pub(super) fn can_be_found(&self, row: Row) -> bool {
        let name = self.short_name(row);
        name.is_some_and(|name| self.names.get(&name) == Some(&row))
    }

    /// Returns what a person calls the thing.
    pub(super) fn name(&self, row: Row) -> Option<String> {
        self.parts(row).iter().rev().find_map(name_in)
    }

    /// Returns the text of a part with the number of a thing in every value that points to one.
    pub(super) fn marked(&self, part: &Part) -> String {
        let places = pointers_in(part).into_iter().filter_map(|(name, place)| {
            let gone = || self.old_names.get(&name).filter(|row| !self.has(**row));
            let row = self.names.get(&name).or_else(gone)?;
            Some((place, format!("{MARK}{row}_")))
        });
        replace_all(part.core(), places.collect())
    }

    /// Returns the parts of a thing that are no lists. Those that go over each other are one group.
    pub(super) fn groups(&self, row: Row) -> BTreeMap<String, Vec<Written>> {
        let mut groups: BTreeMap<String, Vec<Written>> = BTreeMap::new();
        for part in self.parts(row).iter().filter(|part| part.list().is_none()) {
            let group = groups.entry(group_of(part)).or_default();
            group.push(Written {
                core: self.marked(part),
                beside: format!("{}{}", comments_in(part.lead()), comments_in(part.trail())),
            });
        }
        groups
    }

    /// Whether the parts of a thing have the same text in both, without its lists.
    pub(super) fn is_written_as(&self, other: &Self, row: Row) -> bool {
        let texts = |parts: &'a [Part]| {
            let parts = parts.iter().filter(|part| part.list().is_none());
            parts.map(|part| part.text.as_str())
        };
        self.has(row) && other.has(row) && texts(self.parts(row)).eq(texts(other.parts(row)))
    }
}

/// A part as it is written, with numbers in the place of names.
#[derive(Clone, Debug, Default)]
pub(super) struct Written {
    pub(super) core: String,
    /// The comments above it and behind it.
    pub(super) beside: String,
}

/// Returns the comments in a text.
pub(super) fn comments_in(text: &str) -> String {
    let (mut comments, mut at) = (String::new(), 0);
    while let Some(found) = next_piece(text, at) {
        if matches!(found.piece, Piece::LineComment | Piece::BlockComment) {
            comments.push_str(text.get(at..found.end).unwrap_or_default());
            comments.push('\n');
        }
        at = found.end;
    }
    comments
}

/// Returns what a part is about. A thing has one name and starts from one scene, and a choice such as `Shape::Round`
/// stands in the place of `Shape::Flat`.
pub(super) fn group_of(part: &Part) -> String {
    if matches!(part.kind, Kind::Name) || is_name_part(part) {
        return NAME.to_owned();
    }
    if matches!(part.kind, Kind::Scene { .. }) {
        return ":".to_owned();
    }
    let key = part.key();
    let Some((kind, _)) = key.rsplit_once("::").filter(|_| !key.contains('<')) else {
        return key;
    };
    let name = kind.rsplit("::").next().unwrap_or(kind);
    let is_type = name
        .trim_start_matches(['@', '~'])
        .starts_with(char::is_uppercase);
    if is_type { kind.to_owned() } else { key }
}

/// Returns the things that a text with numbers points to.
pub(super) fn rows_in(text: &str) -> impl Iterator<Item = Row> {
    let pieces = text.split(MARK).skip(1);
    pieces.filter_map(|piece| piece.split_once('_')?.0.parse().ok())
}

/// Writes names again in the place of the numbers.
pub(super) fn unmarked(text: &str, name: impl Fn(Row) -> Option<String>) -> String {
    let mut pieces = text.split(MARK);
    let mut new = pieces.next().unwrap_or_default().to_owned();
    for piece in pieces {
        let found = piece.split_once('_');
        let found = found.and_then(|(row, rest)| Some((name(row.parse().ok()?)?, rest)));
        if let Some((name, rest)) = found {
            new.push_str(&name);
            new.push_str(rest);
        } else {
            new.push_str(MARK);
            new.push_str(piece);
        }
    }
    new
}
