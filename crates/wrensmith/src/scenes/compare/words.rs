// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What changed in a scene and in its file, in the words of a person.

use std::collections::BTreeMap;
use std::ops::Range;
use std::time::SystemTime;

use gpui_kit::{App, SharedString};
use wrensmith_link::message::{
    ChangedBy, ChangedTopic, ComparedScene, FoundChange, FoundClash, FoundDifference, SceneText,
    UnixMillis, WhatChanged,
};
use wrensmith_project::Foreign;

use crate::bevy_names as names;
use crate::inspector;
use crate::language::Text;
use crate::moments::{self, Words};

/// The most letters of a value. A longer one is cut off.
const LONGEST: usize = 80;

/// How many changes of one thing a line names.
const MOST_NAMES: usize = 3;

/// What happened to a thing, in the order of the list.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum Kind {
    Moved,
    Renamed,
    Changed,
    Added,
    Deleted,
}

impl Kind {
    /// Returns what happened when these are the changes.
    fn of(changes: &[&ChangedTopic]) -> Self {
        if changes.iter().all(|topic| is_about_the_place(topic)) {
            Self::Moved
        } else if changes.iter().all(|topic| **topic == ChangedTopic::Name) {
            Self::Renamed
        } else {
            Self::Changed
        }
    }

    const fn sentence(self) -> Text {
        match self {
            Self::Moved => Text::new("scene.compare.moved"),
            Self::Renamed => Text::new("scene.compare.renamed"),
            Self::Changed => Text::new("scene.compare.changed"),
            Self::Added => Text::new("scene.compare.added"),
            Self::Deleted => Text::new("scene.compare.deleted"),
        }
    }
}

fn is_about_the_place(topic: &ChangedTopic) -> bool {
    match topic {
        ChangedTopic::Place | ChangedTopic::Order => true,
        ChangedTopic::Value { field, .. } => field.as_str() == "translation",
        _ => false,
    }
}

/// A change that no question is about.
pub(super) struct Other {
    name: SharedString,
    kind: Kind,
    /// What is different about the thing, where that is short enough to say.
    about: Option<String>,
}

/// Returns what one of the two changed that no question is about.
pub(super) fn others(found: &ComparedScene, by: ChangedBy) -> Vec<Other> {
    let all = match by {
        ChangedBy::Yours => &found.yours,
        ChangedBy::File => &found.file,
    };
    all.iter().filter_map(|it| other(found, it)).collect()
}

fn other(found: &ComparedScene, it: &FoundDifference) -> Option<Other> {
    let is_asked = |topic: &ChangedTopic| {
        found.clashes.iter().any(|clash| {
            let is_order = clash.topic == ChangedTopic::Order && *topic == ChangedTopic::Place;
            let is_it = clash.topic == *topic || clash.topic == ChangedTopic::Exists || is_order;
            is_it && Some(clash.thing) == it.thing
        })
    };
    let (kind, about) = match &it.what {
        WhatChanged::Changed { changes } => {
            let topics = changes.iter().map(|change| &change.topic);
            let topics: Vec<_> = topics.filter(|topic| !is_asked(topic)).collect();
            if topics.is_empty() {
                return None;
            }
            let kind = Kind::of(&topics);
            let says = kind == Kind::Changed && topics.len() <= MOST_NAMES;
            let about = says.then(|| topics.into_iter().filter_map(topic).collect::<Vec<_>>());
            let about = about.filter(|about| !about.is_empty());
            (kind, about.map(|about| about.join(", ")))
        }
        _ if is_asked(&ChangedTopic::Exists) => return None,
        WhatChanged::Added => (Kind::Added, None),
        WhatChanged::Deleted => (Kind::Deleted, None),
        _ => (Kind::Changed, None),
    };
    let name = name(it.name.as_ref());
    Some(Other { name, kind, about })
}

/// Says these changes, with those that are alike in one line, because nobody reads a thousand names.
pub(super) fn lines(changes: &[Other]) -> Vec<(Kind, SharedString)> {
    let mut alike: BTreeMap<_, Vec<&SharedString>> = BTreeMap::new();
    for change in changes {
        let names = alike.entry((change.kind, &change.about)).or_default();
        names.push(&change.name);
    }
    let lines = alike.into_iter().map(|((kind, about), names)| {
        let count = u64::try_from(names.len()).unwrap_or(u64::MAX);
        let all = all_of(&names);
        let words = match about {
            Some(about) => {
                let about = SharedString::from(about.clone());
                let words = Text::new("scene.compare.changed_about");
                words.count(count, &[("names", &all), ("what", &about)])
            }
            None => kind.sentence().count(count, &[("names", &all)]),
        };
        (kind, words)
    });
    lines.collect()
}

/// Names the first three, and says how many more there are.
fn all_of(names: &[&SharedString]) -> SharedString {
    match names {
        [] => SharedString::default(),
        [one] => (*one).clone(),
        [one, two] => Text::new("scene.compare.names.two").with(&[("one", one), ("two", two)]),
        [one, two, three] => {
            let words = Text::new("scene.compare.names.three");
            words.with(&[("one", one), ("two", two), ("three", three)])
        }
        [one, two, three, more @ ..] => {
            let more = more.len().to_string();
            let words = Text::new("scene.compare.names.more");
            words.with(&[
                ("one", one),
                ("two", two),
                ("three", three),
                ("more", &more),
            ])
        }
    }
}

pub(super) fn name(name: Option<&SceneText>) -> SharedString {
    match name.filter(|name| !name.as_str().is_empty()) {
        Some(name) => foreign(name.as_str()),
        None => Text::new("scene.compare.no_name").into(),
    }
}

fn foreign(text: &str) -> SharedString {
    Foreign::<String>::from(text).to_string().into()
}

/// Returns what a question is about, such as "Position" or "House, Size". Nothing when it is about the whole thing.
pub(super) fn topic(topic: &ChangedTopic) -> Option<SharedString> {
    let part = |kind: &str| {
        let known = names::part(kind).map(|part| part.name.clone());
        known.unwrap_or_else(|| names::in_words(names::short(kind)))
    };
    Some(match topic {
        ChangedTopic::Place => Text::new("scene.compare.place").into(),
        ChangedTopic::Order => Text::new("scene.compare.order").into(),
        ChangedTopic::Name => Text::new("scene.compare.name").into(),
        ChangedTopic::Part { part: kind } => foreign(&part(kind.as_str())),
        ChangedTopic::Value { part: kind, field } => {
            let (kind, way) = (kind.as_str(), field.as_str());
            let known = names::part(kind).and_then(|part| part.value(way));
            if let Some((_, value)) = known {
                return Some(foreign(value.name));
            }
            // The one value of a component such as `Size(2)` has no name.
            if way == "0" {
                return Some(foreign(&part(kind)));
            }
            let field = way.split('.').map(names::in_words).collect::<Vec<_>>();
            foreign(&format!("{}, {}", part(kind), field.join(", ")))
        }
        _ => return None,
    })
}

/// Returns what stands in one of the two, for a question.
pub(super) fn side(found: &ComparedScene, clash: &FoundClash, by: ChangedBy) -> SharedString {
    let (text, changes) = match by {
        ChangedBy::Yours => (&clash.yours, &found.yours),
        ChangedBy::File => (&clash.file, &found.file),
    };
    if clash.topic != ChangedTopic::Exists {
        return shown(&clash.topic, text.as_ref());
    }
    let change = changes.iter().find(|it| it.thing == Some(clash.thing));
    let changes = match change.map(|it| &it.what) {
        Some(WhatChanged::Deleted) => return Text::new("scene.compare.is_deleted").into(),
        Some(WhatChanged::Changed { changes }) => &changes[..],
        // Something in it changed, or only a comment.
        _ => &[],
    };
    match changes {
        [
            FoundChange {
                topic: what, now, ..
            },
        ] => match topic(what) {
            Some(about) => {
                let now = shown(what, now.as_ref());
                Text::new("scene.compare.is_now").with(&[("what", &about), ("value", &now)])
            }
            None => Text::new("scene.compare.is_changed").into(),
        },
        _ => Text::new("scene.compare.is_changed").into(),
    }
}

/// Returns where the numbers stand that are not what they were. Nothing when they are no numbers, or not as many.
pub(super) fn differs(clash: &FoundClash, by: ChangedBy) -> Vec<Range<usize>> {
    let now = match by {
        ChangedBy::Yours => &clash.yours,
        ChangedBy::File => &clash.file,
    };
    let says = |text: &Option<SceneText>| {
        let text = text.as_ref()?;
        numbers(text.as_str().trim())?;
        Some(shown(&clash.topic, Some(text)))
    };
    let (Some(was), Some(now)) = (says(&clash.was), says(now)) else {
        return Vec::new();
    };
    let (was, now) = (was.split(", "), now.split(", "));
    if was.clone().count() != now.clone().count() {
        return Vec::new();
    }
    let mut at = 0_usize;
    let places = was.zip(now).filter_map(|(was, now)| {
        let range = at..at.saturating_add(now.len());
        at = range.end.saturating_add(2);
        (was != now).then_some(range)
    });
    places.collect()
}

/// Says what was there before, where that helps to choose.
pub(super) fn before(clash: &FoundClash) -> Option<SharedString> {
    if clash.topic == ChangedTopic::Exists {
        return None;
    }
    let was = shown(&clash.topic, clash.was.as_ref());
    Some(Text::new("scene.compare.was").with(&[("value", &was)]))
}

fn shown(topic: &ChangedTopic, text: Option<&SceneText>) -> SharedString {
    match (topic, text) {
        (ChangedTopic::Place, None) => Text::new("scene.compare.at_the_top").into(),
        (ChangedTopic::Place, Some(text)) => {
            Text::new("scene.compare.inside").with(&[("name", &name(Some(text)))])
        }
        (ChangedTopic::Order, None) => Text::new("scene.compare.first").into(),
        (ChangedTopic::Order, Some(text)) => {
            Text::new("scene.compare.behind").with(&[("name", &name(Some(text)))])
        }
        (_, None) => Text::new("scene.compare.left_out").into(),
        (ChangedTopic::Value { field, .. }, Some(text)) if field.as_str() == "scale" => {
            let scale = value(text.as_str());
            let mut sides = scale.split(", ");
            let first = sides.next().unwrap_or_default().to_owned();
            // The same size in every direction is one number for a person.
            foreign(if sides.all(|side| side == first) {
                &first
            } else {
                &scale
            })
        }
        (_, Some(text)) => foreign(&value(text.as_str())),
    }
}

/// Writes a value of a file as a person reads it: `Vec3 { x: 1.5, y: 2, z: 0 }` is "1.5, 2, 0".
fn value(text: &str) -> String {
    let plain = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some((kind, numbers)) = numbers(&plain) {
        if let ("Quat", &[x, y, z, w]) = (kind, &numbers[..]) {
            let degrees = inspector::degrees_for_person([x, y, z, w]);
            return degrees.map(|angle| format!("{angle}°")).join(", ");
        }
        let numbers = numbers.iter().map(|number| {
            // No more digits than somebody compares.
            let rounded = format!("{number:.4}");
            rounded
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_owned()
        });
        return numbers.collect::<Vec<_>>().join(", ");
    }
    if plain.chars().count() <= LONGEST {
        return plain;
    }
    plain.chars().take(LONGEST).chain(['…']).collect()
}

/// Reads the numbers of a value that has nothing else, such as the ones of a place or of a size.
fn numbers(text: &str) -> Option<(&str, Vec<f64>)> {
    let (kind, inside) = text.split_once(['{', '('])?;
    let inside = inside.strip_suffix(['}', ')'])?;
    let fields = inside
        .split(',')
        .map(str::trim)
        .filter(|field| !field.is_empty());
    let numbers = fields.map(|field| {
        let number = match field.split_once(':') {
            Some((letter, number)) if letter.trim().len() == 1 => number,
            Some(_) => return None,
            None => field,
        };
        number.trim().parse::<f64>().ok()
    });
    let numbers = numbers.collect::<Option<Vec<f64>>>()?;
    (!numbers.is_empty()).then(|| (names::short(kind.trim()), numbers))
}

/// Names the file, with the time when it changed.
pub(super) fn file(saved_at: Option<UnixMillis>, cx: &App) -> SharedString {
    let Some(saved) = saved_at.and_then(UnixMillis::to_system) else {
        return Text::new("scene.compare.file").into();
    };
    match moments::when_by_the_system(saved, SystemTime::now(), cx).words {
        Words::JustNow => Text::new("scene.compare.file_at.now").into(),
        Words::MinutesAgo(count) => Text::new("scene.compare.file_at.minutes").count(count, &[]),
        Words::Today(time) => Text::new("scene.compare.file_at.today").with(&[("time", &time)]),
        Words::Yesterday(time) => {
            Text::new("scene.compare.file_at.yesterday").with(&[("time", &time)])
        }
        Words::Day(day) => Text::new("scene.compare.file_at.on").with(&[("day", &day)]),
    }
}
