// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The differences for a person, with names in the place of numbers.

use std::collections::{BTreeMap, BTreeSet};

use wrensmith_place::Foreign;

use super::apart::Apart;
use super::changes::PartChange;
use super::plan::{Plan, version};
use super::values::Three;
use super::version::{Row, Version, unmarked};
use super::{Change, Clash, Comparison, Difference, DifferenceKind, Side, ToldApart, Topic};
use crate::document::ThingId;
use crate::reload::longest_rise;

pub(super) fn compare(
    versions: &Three<Version<'_>>,
    plan: &Plan,
    things: &BTreeMap<Row, ThingId>,
) -> Comparison {
    let [_, open_scene, _] = versions;
    let all = versions.each_ref().map(Apart::new);
    let number = |row: Row| things.get(&row).copied().or_else(|| open_scene.thing(row));
    let clashes = plan.clashes.iter().filter_map(|((row, topic), open)| {
        let [was, yours, file] = texts_of(versions, &all, plan, *row, topic);
        Some(Clash {
            thing: number(*row)?,
            name: name_of(versions, Side::Yours, *row),
            apart: told_apart(&all, Side::Yours, *row),
            topic: topic.clone(),
            was,
            yours,
            file,
            renamed_to: renamed_to(versions, *row, topic).map(Foreign::from),
            not_found_with: open.not_found_with,
            chosen: open.chosen,
            seen: open.seen,
        })
    });
    let clashes = clashes.collect();
    let [yours, file] = [Side::Yours, Side::File].map(|side| {
        let found = differences(versions, &all, plan, side).into_iter();
        let found = found.map(|found| Difference {
            thing: number(found.row),
            name: name_of(versions, side, found.row),
            apart: told_apart(&all, side, found.row),
            kind: found.kind,
            goes_with: found.goes_with.and_then(number),
        });
        found.collect()
    });
    Comparison {
        clashes,
        yours,
        file,
        brings_back: false,
    }
}

/// Returns what tells a thing from others with its name, in the version of which [`name_of`] has the name.
fn told_apart(all: &Three<Apart<'_, '_>>, side: Side, row: Row) -> ToldApart {
    let [start, yours, file] = all;
    let own = match side {
        Side::Yours => yours,
        Side::File => file,
    };
    let mut all = [own, yours, file, start].into_iter();
    let found = all.find(|version| version.has(row));
    found
        .map(|version| ToldApart {
            inside: version.inside(row).map(Foreign::from),
            number: version.number(row),
        })
        .unwrap_or_default()
}

/// Finds the one new thing of the file in the list of a thing that is gone there, with the same kinds of parts.
fn renamed_to(versions: &Three<Version<'_>>, row: Row, topic: &Topic) -> Option<String> {
    let [start, _, file] = versions;
    if *topic != Topic::Exists || file.has(row) {
        return None;
    }
    let kinds = |version: &Version<'_>, row| -> BTreeSet<String> {
        version.groups(row).into_keys().collect()
    };
    let was = kinds(start, row);
    let list = file.lists.get(start.spot(row)?)?;
    let mut like = list
        .iter()
        .filter(|new| !start.has(**new) && kinds(file, **new) == was);
    let found = like.next().filter(|_| like.next().is_none())?;
    file.name(*found)
}

/// Returns the name of a thing on one side. Where it has none, that of another version.
fn name_of(versions: &Three<Version<'_>>, side: Side, row: Row) -> Option<Foreign<String>> {
    let [start, yours, file] = versions;
    let all = [version(versions, side), yours, file, start];
    let name = all.into_iter().find_map(|version| version.name(row));
    name.map(Foreign::from)
}

/// Returns what a topic is in the three versions.
fn texts_of(
    versions: &Three<Version<'_>>,
    all: &Three<Apart<'_, '_>>,
    plan: &Plan,
    row: Row,
    topic: &Topic,
) -> Three<Option<Foreign<String>>> {
    match topic {
        // One without a name is there too.
        Topic::Exists => versions.each_ref().map(|version| {
            let name = || Foreign::from(version.name(row).unwrap_or_default());
            version.has(row).then(name)
        }),
        Topic::Name => versions
            .each_ref()
            .map(|version| version.name(row).map(Foreign::from)),
        Topic::Place => names_of(all, versions.each_ref().map(|version| version.owner(row))),
        Topic::Order => {
            let before = versions.each_ref().map(|version| {
                let list = version.lists.get(version.spot(row)?)?;
                let at = list.iter().position(|other| *other == row)?;
                list.get(at.checked_sub(1)?).copied()
            });
            names_of(all, before)
        }
        Topic::Part(_) | Topic::Value { .. } => {
            let changes = plan.changes.get(&row);
            let mut changes = changes.into_iter().flatten();
            let change = changes.find(|change| change.topic == *topic);
            let texts = change.map(PartChange::texts).unwrap_or_default();
            let mut all = versions.iter();
            texts.map(|text| {
                let own = all.next();
                let name = |row| {
                    let mut all = own.into_iter().chain(versions);
                    all.find_map(|version| version.short_name(row))
                };
                text.map(|text| Foreign::from(unmarked(&text, name)))
            })
        }
    }
}

/// Names a thing of each version, so that two different ones have different names.
fn names_of(
    all: &Three<Apart<'_, '_>>,
    rows: Three<Option<Row>>,
) -> Three<Option<Foreign<String>>> {
    let [start, yours, file] = all;
    let [was, mine, its] = rows;
    let mut names = [
        was.map(|row| start.whole(row)),
        mine.map(|row| yours.whole(row)),
        its.map(|row| file.whole(row)),
    ];
    let [_, one, two] = &mut names;
    if mine != its && one == two {
        // Each version counts from 1, and another order gives another one the same number. The start has one for both.
        for (name, row) in [(one, mine), (two, its)] {
            if let Some(row) = row.filter(|row| start.has(*row)) {
                *name = Some(start.whole(row));
            }
        }
    }
    names.map(|name| name.map(Foreign::from))
}

/// A change of one side, before the names come.
struct Found {
    row: Row,
    kind: DifferenceKind,
    goes_with: Option<Row>,
}

fn differences(
    versions: &Three<Version<'_>>,
    all: &Three<Apart<'_, '_>>,
    plan: &Plan,
    side: Side,
) -> Vec<Found> {
    let [start, yours, file] = versions;
    let (own, rest) = match side {
        Side::Yours => (yours, file),
        Side::File => (file, yours),
    };
    let moved = moved(start, own);
    // The question about a thing that the other one deleted is also about what is in it.
    let asked_about = |row: Option<Row>| {
        let mut above = std::iter::successors(row, |row| own.owner(*row));
        above.find(|row| !rest.has(*row) && plan.clashes.contains_key(&(*row, Topic::Exists)))
    };
    let mut found = Vec::new();
    for row in own.tree.all_of(own.tree.top) {
        let Some(row) = own.row(row) else {
            continue;
        };
        if start.has(row) {
            let is_moved = moved.contains(&row);
            let mut changes = changes(versions, all, plan, side, (row, is_moved));
            if rest.has(row)
                && let Some(owner) = asked_about(own.owner(row))
            {
                // It only came into what is gone. The rest of its changes stays.
                let places = changes.extract_if(.., |change| change.topic == Topic::Place);
                let places: Vec<Change> = places.collect();
                if !places.is_empty() {
                    found.push(Found {
                        row,
                        kind: DifferenceKind::Changed(places),
                        goes_with: Some(owner),
                    });
                }
            }
            if !changes.is_empty() {
                let goes_with = (!rest.has(row)).then(|| asked_about(Some(row))).flatten();
                found.push(Found {
                    row,
                    kind: DifferenceKind::Changed(changes),
                    goes_with,
                });
            }
        } else if own.owner(row).is_none_or(|owner| start.has(owner)) && !rest.has(row) {
            // One in a new one comes with that, and one that both added the same is no difference.
            found.push(Found {
                row,
                kind: DifferenceKind::Added,
                goes_with: asked_about(own.owner(row)),
            });
        }
    }
    let gone = start.rows().filter(|row| !own.has(*row) && rest.has(*row));
    let outer = gone.filter(|row| start.owner(*row).is_none_or(|owner| own.has(owner)));
    found.extend(outer.map(|row| {
        Found {
            row,
            kind: DifferenceKind::Deleted,
            goes_with: plan
                .clashes
                .contains_key(&(row, Topic::Exists))
                .then_some(row),
        }
    }));
    found
}

fn changes(
    versions: &Three<Version<'_>>,
    all: &Three<Apart<'_, '_>>,
    plan: &Plan,
    side: Side,
    (row, is_moved): (Row, bool),
) -> Vec<Change> {
    let changes = plan.changes.get(&row).into_iter().flatten();
    let changes = changes.filter(|change| {
        change.is_by(side)
            && change.is_seen()
            && !(change.is_same && change.by_yours && change.by_file)
    });
    let topics = is_moved.then_some(Topic::Place).into_iter();
    let topics = topics.chain(changes.map(|change| change.topic.clone()));
    let changes = topics.map(|topic| {
        let [was, yours, file] = texts_of(versions, all, plan, row, &topic);
        let now = match side {
            Side::Yours => yours,
            Side::File => file,
        };
        Change { topic, was, now }
    });
    changes.collect()
}

/// Returns the things that are in another list than at the start, or at another place among the same ones.
fn moved(start: &Version<'_>, own: &Version<'_>) -> BTreeSet<Row> {
    let mut moved = BTreeSet::new();
    for (spot, rows) in &own.lists {
        let was: BTreeMap<Row, usize> = start
            .lists
            .get(spot)
            .into_iter()
            .flatten()
            .copied()
            .zip(0..)
            .collect();
        let stays = rows.iter().filter_map(|row| Some((*row, *was.get(row)?)));
        let stays: Vec<(Row, usize)> = stays.collect();
        let places: Vec<usize> = stays.iter().map(|(_, place)| *place).collect();
        let rise = longest_rise(&places).into_iter();
        let in_order: BTreeSet<Row> = rise
            .filter_map(|at| stays.get(at).map(|(row, _)| *row))
            .collect();
        let others = rows
            .iter()
            .filter(|row| start.has(**row) && !in_order.contains(row));
        moved.extend(others);
    }
    moved
}
