// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What changed in a scene and in its file, in the words of a person.

use std::collections::BTreeMap;
use std::ops::Range;
use std::time::SystemTime;

use gpui_kit::component::Colorize;
use gpui_kit::{App, Hsla, SharedString};
use wrensmith_link::message::{
    ChangedBy, ChangedTopic, ComparedScene, FoundClash, FoundDifference, SceneText, ToldApart,
    UnixMillis, WhatChanged,
};
use wrensmith_project::Foreign;

use crate::bevy_names as names;
use crate::inspector;
use crate::language::{Text, all_of};
use crate::moments::{self, Words};

/// The most letters of a value. A longer one is cut off.
const LONGEST: usize = 80;

/// How many letters stand before the first one that differs.
const BEFORE: usize = 20;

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
    let all = changed_by(found, by).iter();
    let all = all.filter(|it| it.goes_with.is_none());
    all.filter_map(|it| other(found, it)).collect()
}

/// Says what else one of the two changed that goes when the other one counts, for a thing that the other one deleted.
pub(super) fn also(found: &ComparedScene, clash: &FoundClash, by: ChangedBy) -> Vec<SharedString> {
    if clash.topic != ChangedTopic::Exists {
        return Vec::new();
    }
    let all = changed_by(found, by).iter();
    let all = all.filter(|it| it.goes_with == Some(clash.thing) && it.thing != it.goes_with);
    let all: Vec<Other> = all.filter_map(|it| other(found, it)).collect();
    let also = Text::new("scene.compare.also");
    let all = lines(&all).into_iter();
    all.map(|(_, what)| also.with(&[("what", &what)])).collect()
}

fn changed_by(found: &ComparedScene, by: ChangedBy) -> &[FoundDifference] {
    match by {
        ChangedBy::Yours => &found.yours,
        ChangedBy::File => &found.file,
    }
}

fn other(found: &ComparedScene, it: &FoundDifference) -> Option<Other> {
    let is_asked = |topic: &ChangedTopic| {
        found.clashes.iter().any(|clash| {
            let is_order = clash.topic == ChangedTopic::Order && *topic == ChangedTopic::Place;
            (clash.topic == *topic || is_order) && Some(clash.thing) == it.thing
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
            let about = (kind == Kind::Changed)
                .then(|| all_topics(&topics))
                .flatten();
            (kind, about)
        }
        WhatChanged::Added => (Kind::Added, None),
        WhatChanged::Deleted => (Kind::Deleted, None),
        _ => (Kind::Changed, None),
    };
    let name = called(it.name.as_ref(), &it.apart);
    Some(Other { name, kind, about })
}

/// Names some topics, where they are few enough to read.
fn all_topics(topics: &[&ChangedTopic]) -> Option<String> {
    let names = topics.iter().filter_map(|it| topic(it));
    let names: Vec<SharedString> = names.collect();
    (1..=MOST_NAMES)
        .contains(&names.len())
        .then(|| names.join(", "))
}

/// Says these changes, with those that are alike in one line, because nobody reads a thousand names.
pub(super) fn lines(changes: &[Other]) -> Vec<(Kind, SharedString)> {
    let mut alike: BTreeMap<_, Vec<SharedString>> = BTreeMap::new();
    for change in changes {
        let names = alike.entry((change.kind, &change.about)).or_default();
        names.push(change.name.clone());
    }
    let lines = alike.into_iter().map(|((kind, about), names)| {
        let count = u64::try_from(names.len()).unwrap_or(u64::MAX);
        let all = first_of(names);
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
fn first_of(mut names: Vec<SharedString>) -> SharedString {
    let more = names.len().saturating_sub(MOST_NAMES);
    if more > 0 {
        names.truncate(MOST_NAMES);
        let more = more.to_string();
        names.push(Text::new("scene.compare.more").with(&[("more", &more)]));
    }
    all_of(&names)
}

pub(super) fn name(name: Option<&SceneText>) -> SharedString {
    match name.filter(|name| !name.as_str().is_empty()) {
        Some(name) => foreign(name.as_str()),
        None => Text::new("scene.compare.no_name").into(),
    }
}

/// Names a thing, with what tells it from others with that name.
pub(super) fn called(of: Option<&SceneText>, apart: &ToldApart) -> SharedString {
    let mut called = name(of);
    if let Some(inside) = &apart.inside {
        let inside = foreign(inside.as_str());
        let words = Text::new("scene.compare.in_what");
        called = words.with(&[("name", &called), ("inside", &inside)]);
    }
    if let Some(number) = apart.number {
        let number = number.to_string();
        let words = Text::new("scene.compare.numbered");
        called = words.with(&[("name", &called), ("number", &number)]);
    }
    called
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

/// Writes a value in one way, or nothing when it does not fit.
type Form<'a> = dyn Fn(&str) -> Option<String> + 'a;

/// What one of the two has, for a question.
#[derive(Debug, Default)]
pub(super) struct Side {
    pub(super) words: SharedString,
    pub(super) colour: Option<Hsla>,
    /// The numbers that are not what they were.
    pub(super) differs: Vec<Range<usize>>,
}

/// What a question is about, before and now.
#[derive(Debug)]
pub(super) struct Values {
    pub(super) was: Option<SharedString>,
    pub(super) yours: Side,
    pub(super) file: Side,
}

/// Returns what both have. Two different values never look the same.
pub(super) fn values(found: &ComparedScene, clash: &FoundClash) -> Values {
    let texts = [&clash.was, &clash.yours, &clash.file];
    let sides = |words: [SharedString; 2]| {
        words.map(|words| Side {
            words,
            ..Side::default()
        })
    };
    match &clash.topic {
        ChangedTopic::Exists => {
            let both = [ChangedBy::Yours, ChangedBy::File];
            let [yours, file] = sides(both.map(|by| of_the_thing(found, clash, by)));
            return Values {
                was: None,
                yours,
                file,
            };
        }
        ChangedTopic::Part { .. } | ChangedTopic::Value { .. } => {}
        topic => {
            let [was, yours, file] = texts.map(|text| in_the_scene(topic, text.as_ref()));
            let [yours, file] = sides([yours, file]);
            return Values {
                was: Some(was),
                yours,
                file,
            };
        }
    }
    let is_scale =
        matches!(&clash.topic, ChangedTopic::Value { field, .. } if field.as_str() == "scale");
    let plain = texts.map(|text| text.as_ref().map(|text| plain(text.as_str())));
    let forms: [&Form<'_>; 2] = [&|text| for_person(text, is_scale), &|text| {
        exactly(text).or_else(|| is_short(text).then(|| text.to_owned()))
    }];
    let shown = forms.iter().enumerate().find_map(|(at, form)| {
        let all = plain.each_ref().map(|text| match text {
            Some(text) => form(text).map(Some),
            None => Some(None),
        });
        let [Some(was), Some(yours), Some(file)] = all else {
            return None;
        };
        (yours != file).then_some((at == 0, [was, yours, file]))
    });
    let (is_for_person, shown) = shown.unwrap_or_else(|| (false, where_they_differ(&plain)));
    let is_known = is_for_person || plain.iter().flatten().all(|text| exactly(text).is_some());
    let was = shown.first().cloned().flatten();
    let mut all = shown.into_iter().zip(&plain).map(|(shown, plain)| {
        let plain = plain.as_deref().filter(|_| is_for_person);
        Side {
            differs: is_known
                .then(|| differs(was.as_deref()?, shown.as_deref()?))
                .flatten()
                .unwrap_or_default(),
            colour: plain.and_then(inspector::colour_in_file),
            words: shown.map_or_else(
                || Text::new("scene.compare.left_out").into(),
                |text| foreign(&text),
            ),
        }
    });
    Values {
        was: all.next().map(|was| was.words),
        yours: all.next().unwrap_or_default(),
        file: all.next().unwrap_or_default(),
    }
}

/// Returns what happened to a thing that one of the two deleted.
fn of_the_thing(found: &ComparedScene, clash: &FoundClash, by: ChangedBy) -> SharedString {
    let its = match by {
        ChangedBy::Yours => &clash.yours,
        ChangedBy::File => &clash.file,
    };
    if its.is_none() {
        return Text::new("scene.compare.is_deleted").into();
    }
    let mut all = changed_by(found, by).iter();
    // What only came into it is another change of the same thing.
    let change = all.find(|it| it.thing == Some(clash.thing));
    let changes = match change.map(|it| &it.what) {
        Some(WhatChanged::Changed { changes }) => &changes[..],
        // Something in it changed, or only a comment.
        _ => return Text::new("scene.compare.stays").into(),
    };
    if let [change] = changes
        && let Some(about) = topic(&change.topic)
    {
        let now = now(&change.topic, change.now.as_ref());
        let words = Text::new("scene.compare.is_now");
        return words.with(&[("what", &about), ("value", &now)]);
    }
    let topics: Vec<_> = changes.iter().map(|change| &change.topic).collect();
    match all_topics(&topics) {
        Some(what) => {
            let what = foreign(&what);
            Text::new("scene.compare.these_changed").with(&[("what", &what)])
        }
        None => Text::new("scene.compare.is_changed").into(),
    }
}

/// Returns where the numbers stand that are not what they were. Nothing when they are not as many.
fn differs(was: &str, now: &str) -> Option<Vec<Range<usize>>> {
    let is_number = |text: &str| text.starts_with(|it: char| it.is_ascii_digit() || it == '-');
    let (was, now) = (was.split(", "), now.split(", "));
    let is_same_count = was.clone().count() == now.clone().count();
    if !is_same_count || !now.clone().all(is_number) {
        return None;
    }
    let mut at = 0_usize;
    let places = was.zip(now).filter_map(|(was, now)| {
        let range = at..at.saturating_add(now.len());
        at = range.end.saturating_add(2);
        (was != now).then_some(range)
    });
    Some(places.collect())
}

/// Says what there is now of a change that is no question.
fn now(topic: &ChangedTopic, text: Option<&SceneText>) -> SharedString {
    let (ChangedTopic::Part { .. } | ChangedTopic::Value { .. }, Some(text)) = (topic, text) else {
        return in_the_scene(topic, text);
    };
    let is_scale = matches!(topic, ChangedTopic::Value { field, .. } if field.as_str() == "scale");
    let text = plain(text.as_str());
    foreign(&for_person(&text, is_scale).unwrap_or_else(|| cut(&text, 0)))
}

/// Says a place, an order or a name.
fn in_the_scene(topic: &ChangedTopic, text: Option<&SceneText>) -> SharedString {
    let with = |words: Text, text| words.with(&[("name", &name(Some(text)))]);
    match (topic, text) {
        (ChangedTopic::Place, None) => Text::new("scene.compare.at_the_top").into(),
        (ChangedTopic::Place, Some(text)) => with(Text::new("scene.compare.inside"), text),
        (ChangedTopic::Order, None) => Text::new("scene.compare.first").into(),
        (ChangedTopic::Order, Some(text)) => with(Text::new("scene.compare.behind"), text),
        (_, None) => Text::new("scene.compare.left_out").into(),
        (_, Some(text)) => foreign(text.as_str()),
    }
}

/// Returns a text with one space in the place of each gap.
fn plain(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_short(text: &str) -> bool {
    text.chars().count() <= LONGEST
}

/// Cuts out a piece that begins at this letter.
fn cut(text: &str, from: usize) -> String {
    let piece: String = text.chars().skip(from).take(LONGEST).collect();
    let before = if from > 0 { "…" } else { "" };
    let has_more = text.chars().count() > from.saturating_add(LONGEST);
    format!("{before}{piece}{}", if has_more { "…" } else { "" })
}

/// Cuts out the place where the two begin to differ.
fn where_they_differ(texts: &[Option<String>; 3]) -> [Option<String>; 3] {
    let [_, yours, file] = texts
        .each_ref()
        .map(|text| text.as_deref().unwrap_or_default());
    let same = yours
        .chars()
        .zip(file.chars())
        .take_while(|(one, two)| one == two);
    let from = match same.count() {
        few if few < LONGEST.saturating_sub(BEFORE) => 0,
        many => many.saturating_sub(BEFORE),
    };
    texts
        .each_ref()
        .map(|text| text.as_ref().map(|text| cut(text, from)))
}

/// Writes the numbers of a value with all their digits.
fn exactly(text: &str) -> Option<String> {
    let (_, numbers) = numbers(text)?;
    Some(
        numbers
            .iter()
            .map(f64::to_string)
            .collect::<Vec<_>>()
            .join(", "),
    )
}

/// Writes a value of a file as a person reads it: `Vec3 { x: 1.5, y: 2, z: 0 }` is "1.5, 2, 0", and a colour is its code.
/// Returns nothing for one that is too long to read.
fn for_person(text: &str, is_scale: bool) -> Option<String> {
    if let Some(colour) = inspector::colour_in_file(text) {
        return Some(colour.to_hex());
    }
    let Some((kind, numbers)) = numbers(text) else {
        return is_short(text).then(|| text.to_owned());
    };
    if let ("Quat", &[x, y, z, w]) = (kind, &numbers[..]) {
        let degrees = inspector::degrees_for_person([x, y, z, w]);
        return Some(degrees.map(|angle| format!("{angle}°")).join(", "));
    }
    let numbers = numbers.iter().map(|number| {
        // No more digits than somebody compares.
        let rounded = format!("{number:.4}");
        rounded
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    });
    let mut numbers: Vec<String> = numbers.collect();
    // The same size in every direction is one number for a person.
    if is_scale && numbers.windows(2).all(|two| two.first() == two.last()) {
        numbers.truncate(1);
    }
    Some(numbers.join(", "))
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

#[cfg(test)]
mod tests {
    use wrensmith_link::message::ThingNumber;

    use super::*;

    /// Returns what a person sees of two values.
    fn seen(was: &str, yours: &str, file: &str) -> Values {
        let (clash, found) = question(was, yours, file);
        values(&found, &clash)
    }

    fn question(was: &str, yours: &str, file: &str) -> (FoundClash, ComparedScene) {
        let clash = FoundClash {
            thing: ThingNumber(1),
            name: None,
            apart: ToldApart::default(),
            topic: ChangedTopic::Value {
                part: "Light".into(),
                field: "value".into(),
            },
            was: Some(was.into()),
            yours: Some(yours.into()),
            file: Some(file.into()),
            renamed_to: None,
            not_found_with: None,
            chosen: None,
            seen: 0,
        };
        let found = ComparedScene {
            moment: wrensmith_link::message::ComparedMoment {
                revision: 0,
                file: String::new(),
            },
            yours: Vec::new(),
            file: Vec::new(),
            clashes: Vec::new(),
            brings_back: false,
        };
        (clash, found)
    }

    fn colour(blue: f32) -> String {
        format!(
            "bevy_color::color::Color::Srgba(bevy_color::srgba::Srgba {{ red: 1.0, green: 0.5, blue: {blue:?}, \
             alpha: 1.0 }})"
        )
    }

    /// The list of changes has only the outermost thing that is gone, which can be another one.
    #[test]
    fn a_thing_that_one_side_lacks_is_deleted_there() {
        let (mut clash, found) = question("", "", "");
        clash.topic = ChangedTopic::Exists;
        clash.yours = None;
        let shown = values(&found, &clash);
        assert_eq!(
            (&*shown.yours.words, &*shown.file.words),
            ("Deleted", "Still there")
        );
        std::mem::swap(&mut clash.yours, &mut clash.file);
        let shown = values(&found, &clash);
        assert_eq!(
            (&*shown.yours.words, &*shown.file.words),
            ("Still there", "Deleted")
        );
    }

    #[test]
    fn a_colour_is_its_code_with_a_piece_of_it() {
        let values = seen(&colour(0.), &colour(0.2), &colour(0.4));
        assert_eq!(
            (&*values.yours.words, &*values.file.words),
            ("#FF8033", "#FF7F66")
        );
        assert!(values.yours.colour.is_some() && values.yours.colour != values.file.colour);
        // The codes are the same, and the colours are not.
        let values = seen(&colour(0.), &colour(0.2), &colour(0.20001));
        assert!(values.yours.words.contains("blue: 0.2,"), "{values:?}");
        assert!(values.file.words.contains("blue: 0.20001,"), "{values:?}");
    }

    #[test]
    fn two_values_never_look_the_same() {
        let long = |end: &str| format!("\"{}{end}\"", "a".repeat(200));
        let values = seen(&long(""), &long("b"), &long("c"));
        assert!(values.yours.words.starts_with('…') && values.yours.words.ends_with("ab\""));
        assert!(values.file.words.ends_with("ac\""), "{values:?}");

        let point = |x: &str| format!("Vec2 {{ x: {x}, y: 2.0 }}");
        let values = seen(&point("0.0"), &point("0.00001"), &point("0.00002"));
        assert_eq!(
            (&*values.yours.words, &*values.file.words),
            ("0.00001, 2", "0.00002, 2")
        );
        let values = seen(&point("1.0"), &point("1.5"), &point("3.0"));
        assert_eq!(&*values.yours.words, "1.5, 2");
        assert_eq!(
            values.yours.differs,
            std::iter::once(0..3).collect::<Vec<_>>()
        );
    }
}
