// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the inspector shows of a thing, without a window: its parts, with a field for each value.

mod coming;

use std::collections::{BTreeMap, BTreeSet};

use gpui_kit::SharedString;
use wrensmith_bsn::{Fields, Limits, PartKind, Value, ValueKind as Written, read_part};
use wrensmith_link::message::{
    FieldInfo, PartFrom, PartInfo, PartNow, SceneText, ThingContent, ThingNumber, ThingValues,
    TypeInfo, ValueKind, ValueLimits, ValueNow, WhyLeftOut, WhyLocked,
};
use wrensmith_project::scenes::FileKind;
use wrensmith_scene::misplaced;

use super::light::Light;
use super::texts::{self, Number};
pub(super) use crate::bevy_names::MATERIAL;
use crate::bevy_names::{self as names, MESH, PartName};
use crate::language::Text;
use crate::pieces::Summary;
pub(super) use coming::coming;

mod rows;
mod starts;

use rows::{Place, Rows, What};

const COLOUR: &str = "bevy_color::color::Color";
const TURN: &str = "glam::Quat";
const AIR: &str = "bevy_asset::handle::Handle<bevy_light::atmosphere::ScatteringMedium>";

/// Deeper values show as one that cannot be changed.
const DEEPEST: usize = 6;

/// The types that the engine described, by their whole names.
pub(super) type Types = BTreeMap<String, TypeInfo>;

/// Everything about a thing.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Content {
    pub(super) name: String,
    pub(super) parts: Vec<Part>,
    /// The values in the file that do not fit, in the words of the engine.
    pub(super) misfits: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Part {
    /// The whole name of its type, or what the file has.
    pub(super) kind: String,
    pub(super) title: String,
    pub(super) help: Option<Summary>,
    pub(super) is_in_file: bool,
    /// What a command calls it in the file. The material below its mesh has its own.
    pub(super) keys: Vec<SceneText>,
    /// Why nobody can take it off the thing.
    pub(super) stays: Option<Stays>,
    pub(super) note: Option<Note>,
    /// What it belongs on, such as "a lamp", when it does nothing on this thing.
    pub(super) belongs_on: Option<&'static str>,
    pub(super) rows: Vec<Row>,
    /// The values that a person seldom needs.
    pub(super) more: Vec<Row>,
}

/// Why a part is there, whatever its file says.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Stays {
    /// The title of another part, which Bevy brings it along for.
    NeededBy(String),
    /// Another scene brings it, with the name of its file when the thing itself starts from that.
    FromScene(Option<String>),
    /// Bevy or the game adds it.
    NotInFile,
    /// The view did not say it yet, or there is none.
    NotKnown,
}

/// What a part says instead of values.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Note {
    NoValues,
    /// The 3D view did not say yet what its values are.
    Coming,
    UnknownType,
    /// A part of Bevy that the 3D view is built without.
    OnlyInGame,
    NoPart,
    Template,
    Unknown,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Row {
    /// The part that has the value. It can stand in the group of another one.
    pub(super) part: String,
    /// The way to the value inside its part, such as `translation`. It is empty for the part itself.
    pub(super) way: String,
    /// The same way as our list has it, with the name of each choice, such as `Perspective.0.fov`.
    known: String,
    pub(super) label: String,
    pub(super) unit: Option<String>,
    pub(super) help: Option<Summary>,
    /// How many others it stands in.
    pub(super) depth: usize,
    pub(super) field: Field,
    /// The file with the colour of a simple shape.
    pub(super) file: Option<String>,
    /// The file that the value names, whatever Bevy makes of it.
    pub(super) asset: Option<String>,
    /// The switch of a value that can be missing.
    pub(super) optional: Option<Optional>,
    /// What it starts with, as a scene file writes it. Only where a file cannot leave the value out: one without a
    /// name in a choice, or one of several without a name.
    pub(super) start: Option<String>,
    /// Whether the file has another value than the one that it starts with.
    pub(super) is_changed: bool,
}

/// A value that can be missing.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Optional {
    /// The way to it. The value inside has one step more.
    pub(super) way: String,
    /// What it becomes when a person switches it on, or nothing while it is there.
    pub(super) begins: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Field {
    /// A name above the values inside it.
    Heading,
    /// An optional value that is missing.
    NotSet,
    Number(OneNumber),
    Range(Ends),
    /// Numbers beside each other, such as X, Y and Z.
    Numbers(Vec<(String, OneNumber)>),
    /// x, y, z and w of a rotation, as the file writes them.
    Turn([String; 4]),
    Switch(bool),
    Text(String),
    Choice {
        /// The type in the code.
        of: String,
        /// The name of each choice, and how the file writes it.
        choices: Vec<(String, String)>,
        now: String,
        /// The choice that the part starts with.
        start: Option<String>,
    },
    Colour(Light),
    File {
        /// The files that fit.
        kind: FileKind,
        /// What the value names in such a file, such as `#Scene0` of a model.
        inside: &'static str,
        /// As the file of the scene has it, and empty for none.
        now: String,
        is_optional: bool,
    },
    Thing {
        /// Nothing also when it is in another scene, which gives it no number here.
        now: Option<ThingNumber>,
        is_optional: bool,
    },
    Locked {
        shown: Shown,
        why: Why,
    },
}

impl Part {
    /// Returns the types whose values stand here.
    pub(super) fn kinds(&self) -> BTreeSet<String> {
        let rows = self.rows.iter().chain(&self.more);
        let kinds = rows.map(|row| row.part.clone());
        kinds.chain([self.kind.clone()]).collect()
    }
}

impl Row {
    /// Returns the way to the whole value, which can be missing.
    pub(super) fn whole_way(&self) -> &str {
        self.optional.as_ref().map_or(&self.way, |it| &it.way)
    }

    /// Whether the part itself is a choice, and this is the field for it.
    fn is_kind(&self) -> bool {
        self.way.is_empty() && matches!(self.field, Field::Choice { .. })
    }
}

/// From one number to another.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Ends {
    pub(super) numbers: [OneNumber; 2],
    /// Whether the last one belongs to it.
    pub(super) with_end: bool,
    /// Whether Bevy stops when it goes down or leaves 0 to 1.
    pub(super) is_share: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct OneNumber {
    pub(super) number: Number,
    /// As the file writes it.
    pub(super) text: String,
    pub(super) limits: ValueLimits,
}

/// A value that a person can only read.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Shown {
    Words(String),
    Many(u64),
    Thing,
    Nothing,
    /// Bevy does not tell what it is.
    OnlyInCode,
}

/// Why a person can only read a value.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Why {
    /// The inspector has no field for this kind.
    NoField,
    /// What the air of a sky is made of. Bevy loads no file with another one.
    Air,
    List,
    /// Of a kind that the field does not have.
    Colour,
    /// The material of a model or of the game.
    Material,
    NoText,
    NoNumber,
    ByGame,
    TooMuch,
    /// No engine runs that can say what it is.
    NoEngine,
}

/// Works out what to show. Without values from the engine, it is what the file says.
pub(super) fn content(
    thing: &ThingContent,
    values: Option<&ThingValues>,
    types: &Types,
) -> Content {
    let name = thing.thing.name.as_ref();
    let name = name.map_or_else(String::new, |name| name.as_str().to_owned());
    let Some(values) = values else {
        return Content {
            name,
            parts: parts_of_file(thing),
            misfits: Vec::new(),
        };
    };
    let shown = values.parts.iter();
    let shown = shown.filter(|part| !names::is_hidden(part.name.as_str()));
    // The file has other scenes that did not load, and what the view leaves out can still be in the game.
    let has = values.parts.iter().map(|it| &it.name);
    let has = has.chain(values.left_out.iter().map(|it| &it.name));
    let has = has.chain(thing.parts.iter().map(|it| &it.key));
    let has: Vec<_> = has.map(SceneText::as_str).collect();
    let shown = shown.map(|now| Part {
        belongs_on: misplaced(now.name.as_str(), &has).map(|it| it.on),
        ..part(now, thing, types)
    });
    let mut parts: Vec<Part> = shown.collect();
    join_mesh_and_material(&mut parts);
    place_first(&mut parts);
    parts.extend(values.left_out.iter().map(|left| {
        let note = match left.why {
            WhyLeftOut::UnknownType if needs_more(left.name.as_str()) => Note::OnlyInGame,
            WhyLeftOut::UnknownType => Note::UnknownType,
            WhyLeftOut::NoPart => Note::NoPart,
            WhyLeftOut::Template => Note::Template,
            _ => Note::Unknown,
        };
        Part {
            note: Some(note),
            ..without_values(left.name.as_str())
        }
    }));
    say_what_stays(&mut parts, thing, values);
    Content {
        name,
        parts,
        misfits: values
            .misfits
            .iter()
            .map(|text| text.as_str().to_owned())
            .collect(),
    }
}

/// Notes for each part whether the thing would have it without its file too.
fn say_what_stays(parts: &mut [Part], thing: &ThingContent, values: &ThingValues) {
    let titles = parts.iter();
    let titles = titles.map(|part| (part.title.clone(), part.kinds()));
    let titles: Vec<_> = titles.collect();
    for part in parts {
        let kinds = part.kinds();
        let keys = kinds.iter().filter_map(|kind| {
            // The last one counts for the game.
            let mut all = thing.parts.iter().rev();
            let is_it = |it: &&PartInfo| {
                let key = it.key.as_str();
                of_type(it.text.as_str(), kind).is_some()
                    || key.strip_prefix(['@', '~']).unwrap_or(key) == kind
            };
            Some(all.find(is_it)?.key.clone())
        });
        part.keys = keys.collect();
        let now = values.parts.iter();
        let now = now.filter(|it| kinds.contains(it.name.as_str()));
        let why = now.filter_map(|it| match &it.from {
            PartFrom::File => it.without_file.as_ref(),
            other => Some(other),
        });
        let why = why.filter_map(|why| match why {
            PartFrom::Parts(names) => {
                let mut names = names.iter().map(SceneText::as_str);
                let name = names.find(|name| !kinds.contains(*name))?;
                let known = titles.iter().find(|(_, kinds)| kinds.contains(name));
                let known = known.map(|(title, _)| title.clone());
                Some(Stays::NeededBy(
                    known.unwrap_or_else(|| title(name, names::part(name))),
                ))
            }
            PartFrom::OtherScene => Some(Stays::FromScene(scene_of(thing))),
            _ => Some(Stays::NotInFile),
        });
        let why = why.into_iter().next();
        part.stays = why.or_else(|| part.keys.is_empty().then_some(Stays::NotInFile));
    }
}

/// Returns the name of the file with the scene that a thing starts from.
fn scene_of(thing: &ThingContent) -> Option<String> {
    thing.parts.iter().rev().find_map(|part| {
        let PartKind::Scene { file, .. } =
            read_part(part.text.as_str(), Limits::default()).ok()?.kind
        else {
            return None;
        };
        let name = file.rsplit('/').next().unwrap_or(&file);
        Some(name.to_owned())
    })
}

/// What a person looks for first. The angle of a camera stands in its lens.
fn place_first(parts: &mut [Part]) {
    const FIRST: [&str; 3] = [
        "bevy_transform::components::transform::Transform",
        "bevy_camera::projection::Projection",
        "bevy_camera::camera::Camera",
    ];
    parts.sort_by_key(|part| {
        let at = FIRST.iter().position(|kind| part.kind == *kind);
        at.unwrap_or(FIRST.len())
    });
}

/// Whether a part is one of Bevy that only some games have, so the name is no mistake.
fn needs_more(kind: &str) -> bool {
    names::part(kind).is_some_and(names::PartName::needs_more)
}

/// Puts the material below the mesh that it is for, and gives the one of a simple shape a colour.
fn join_mesh_and_material(parts: &mut Vec<Part>) {
    let Some(at) = parts.iter().position(|part| part.kind == MATERIAL) else {
        return;
    };
    let mut material = parts.remove(at);
    for row in &mut material.rows {
        let Field::Locked {
            shown: Shown::Words(path),
            why: why @ Why::NoField,
        } = &mut row.field
        else {
            continue;
        };
        if let Some(colour) = texts::colour_of_material(path) {
            row.label = SharedString::from(Text::new("inspector.colour")).into();
            row.file = path.split('#').next().map(ToOwned::to_owned);
            row.field = Field::Colour(colour.into());
            row.is_changed = false;
        } else {
            *why = Why::Material;
        }
    }
    if let Some(mesh) = parts.iter_mut().find(|part| part.kind == MESH) {
        mesh.title = SharedString::from(Text::new("inspector.mesh_and_material")).into();
        mesh.rows.append(&mut material.rows);
        mesh.more.append(&mut material.more);
    } else {
        parts.insert(at, material);
    }
}

/// Returns the types that have to be known for these values.
pub(super) fn wanted<'v>(values: &'v ThingValues, types: &Types) -> Vec<&'v SceneText> {
    let all = values.parts.iter().map(|part| &part.name);
    all.filter(|name| !names::is_hidden(name.as_str()) && !types.contains_key(name.as_str()))
        .collect()
}

fn without_values(kind: &str) -> Part {
    let name = names::part(kind);
    Part {
        title: title(kind, name),
        kind: kind.to_owned(),
        help: None,
        is_in_file: true,
        keys: Vec::new(),
        stays: Some(Stays::NotKnown),
        note: None,
        belongs_on: None,
        rows: Vec::new(),
        more: Vec::new(),
    }
}

fn title(kind: &str, name: Option<&PartName>) -> String {
    let known = name.map(|name| name.name.clone());
    known.unwrap_or_else(|| names::in_words(names::short(kind)))
}

fn parts_of_file(thing: &ThingContent) -> Vec<Part> {
    let mut parts = Vec::new();
    for part in &thing.parts {
        let Ok(read) = read_part(part.text.as_str(), Limits::default()) else {
            continue;
        };
        let kind = match &read.kind {
            PartKind::Scene { file, .. } => file.to_string(),
            PartKind::Component { path, .. }
            | PartKind::Template { path, .. }
            | PartKind::TemplateValue { path, .. } => path.type_path().into_owned(),
            // The field above has the name.
            _ => continue,
        };
        if names::is_hidden(&kind) {
            continue;
        }
        let text = part.text.as_str().to_owned();
        let row = Row {
            part: kind.clone(),
            way: String::new(),
            known: String::new(),
            label: String::new(),
            unit: None,
            help: None,
            depth: 0,
            file: None,
            asset: None,
            optional: None,
            start: None,
            field: Field::Locked {
                shown: Shown::Words(text),
                why: Why::NoEngine,
            },
            is_changed: false,
        };
        parts.push(Part {
            rows: vec![row],
            ..without_values(&kind)
        });
    }
    parts
}

fn part(now: &PartNow, thing: &ThingContent, types: &Types) -> Part {
    let kind = now.name.as_str();
    let name = names::part(kind);
    let info = types.get(kind);
    let written = written_part(thing, kind);
    let mut rows = Rows {
        part: kind,
        types,
        written: written.as_ref(),
        is_by_game: now.from == PartFrom::Program,
        all: Vec::new(),
    };
    let start = info.and_then(|info| info.start.as_ref());
    rows.add(
        &Place {
            way: String::new(),
            known: String::new(),
            label: String::new(),
            depth: 0,
        },
        &What {
            kind,
            limits: &ValueLimits::default(),
            help: None,
        },
        &now.value,
        start,
    );
    let (first, more) = in_order(rows.all, name);
    let is_empty = first.is_empty() && more.is_empty();
    Part {
        // Our own words come before those of Bevy.
        help: name
            .and_then(|name| name.says.as_deref())
            .or_else(|| info?.help.as_ref().map(SceneText::as_str))
            .and_then(Summary::of),
        is_in_file: written.is_some(),
        note: is_empty.then_some(Note::NoValues),
        rows: first,
        more,
        ..without_values(kind)
    }
}

/// Puts the values with a name of ours first, in our order. The others follow in the order of the code.
fn in_order(all: Vec<Row>, name: Option<&PartName>) -> (Vec<Row>, Vec<Row>) {
    let Some(name) = name else {
        return (all, Vec::new());
    };
    let mut first: Vec<(usize, Row)> = Vec::new();
    let (mut more, mut around) = (Vec::new(), None::<(String, usize, usize)>);
    let mut has_seldom = false;
    // The values of a part that is a choice stand below it.
    let least = usize::from(all.first().is_some_and(Row::is_kind));
    for mut row in all {
        if let Field::Range(ends) = &mut row.field {
            ends.is_share = name.is_share(&row.known);
        }
        if let Some(known) = name.below(&row.known) {
            known.name.clone_into(&mut row.label);
            row.unit = known.unit.map(ToOwned::to_owned);
        }
        if row.is_kind() {
            first.push((0, row));
        } else if let Some((at, known)) = name.value(&row.known) {
            around = Some((format!("{}.", row.known), at, row.depth));
            known.name.clone_into(&mut row.label);
            row.unit = known.unit.map(ToOwned::to_owned);
            row.depth = least;
            first.push((at, row));
        } else if let Some((way, at, depth)) = &around
            && row.known.starts_with(way)
        {
            row.depth = row.depth.saturating_sub(*depth).saturating_add(least);
            first.push((*at, row));
        } else {
            if let Some((ours, says)) = name.seldom(&row.known) {
                ours.clone_into(&mut row.label);
                row.help = Summary::of(says);
                has_seldom = true;
            }
            more.push(row);
        }
    }
    // A name above values that all went to the first ones says nothing.
    let ways: Vec<String> = more.iter().map(|row| row.way.clone()).collect();
    more.retain(|row| {
        let inside = format!("{}.", row.way);
        row.field != Field::Heading
            || row.optional.is_some()
            || ways.iter().any(|way| way.starts_with(&inside))
    });
    first.sort_by_key(|(at, _)| *at);
    let mut first: Vec<Row> = first.into_iter().map(|(_, row)| row).collect();
    if first.iter().all(Row::is_kind) && !has_seldom {
        first.append(&mut more);
    }
    (first, more)
}

fn one_number(what: &What<'_>, kind: &ValueKind, text: &SceneText) -> OneNumber {
    let mut limits = what.limits.clone();
    if let ValueKind::Whole(of_type) = kind {
        limits.least = narrower(limits.least, of_type.least.as_ref(), |one, other| {
            one > other
        });
        limits.most = narrower(limits.most, of_type.most.as_ref(), |one, other| one < other);
    }
    OneNumber {
        number: Number::of(what.kind),
        text: text.as_str().to_owned(),
        limits,
    }
}

/// Returns the limit of a game when it lies inside the one of the type.
fn narrower(
    of_game: Option<SceneText>,
    of_type: Option<&SceneText>,
    is_inside: fn(i128, i128) -> bool,
) -> Option<SceneText> {
    let number = |text: &SceneText| text.as_str().parse::<i128>().ok();
    let inside = of_game.filter(|limit| {
        number(limit).is_some_and(|limit| {
            of_type
                .and_then(number)
                .is_none_or(|of_type| is_inside(limit, of_type))
        })
    });
    inside.or_else(|| of_type.cloned())
}

/// Returns numbers that stand in one row, because their names are single letters such as `x` and `y`.
fn beside_each_other(
    fields: &[FieldInfo],
    values: &[ValueNow],
    types: &Types,
) -> Option<Vec<(String, OneNumber)>> {
    if !(2..=4).contains(&fields.len()) {
        return None;
    }
    let all = fields.iter().zip(values).map(|(field, value)| {
        let name = field.name.as_ref()?.as_str();
        let (true, ValueNow::One(text)) = (name.chars().count() == 1, value) else {
            return None;
        };
        let kind = &types.get(field.of.as_str())?.kind;
        let (ValueKind::Whole(_) | ValueKind::Fraction) = kind else {
            return None;
        };
        let what = What {
            kind: field.of.as_str(),
            limits: &field.limits,
            help: None,
        };
        Some((name.to_owned(), one_number(&what, kind, text)))
    });
    all.collect()
}

fn turn(values: &[ValueNow]) -> Option<[String; 4]> {
    let all: Option<Vec<String>> = values
        .iter()
        .map(|value| match value {
            ValueNow::One(text) => Some(text.as_str().to_owned()),
            _ => None,
        })
        .collect();
    all?.try_into().ok()
}

fn colour(now: &ValueNow) -> Option<Light> {
    let ValueNow::Choice { name, values } = now else {
        return None;
    };
    let [ValueNow::Fields(numbers)] = &values[..] else {
        return None;
    };
    let numbers: Option<Vec<f64>> = numbers
        .iter()
        .map(|number| match number {
            ValueNow::One(text) => texts::read_number(text.as_str()),
            _ => None,
        })
        .collect();
    texts::colour_for_person(name.as_str(), &numbers?)
}

/// Shows a value that nobody can change here. `of` is its type.
fn locked(now: &ValueNow, of: &str, why: Why) -> Field {
    let (shown, why) = match now {
        ValueNow::Locked {
            why: WhyLocked::NoText,
            ..
        } => (Shown::OnlyInCode, Why::NoText),
        ValueNow::Locked { why: known, text } => {
            let why = match known {
                WhyLocked::NoNumber => Why::NoNumber,
                WhyLocked::MadeByGame => Why::ByGame,
                WhyLocked::TooMuch => Why::TooMuch,
                _ => why,
            };
            (Shown::Words(text.as_str().to_owned()), why)
        }
        other => (shown(other, of), why),
    };
    Field::Locked { shown, why }
}

fn shown(now: &ValueNow, of: &str) -> Shown {
    match now {
        ValueNow::One(text) => {
            let text = text.as_str();
            Shown::Words(texts::text_for_person(text).unwrap_or_else(|| text.to_owned()))
        }
        ValueNow::Choice { name, values } => match (name.as_str(), &values[..]) {
            ("None", []) => Shown::Nothing,
            ("Some", [only]) => shown(only, ""),
            (name, _) => Shown::Words(names::choice(of, name).0),
        },
        ValueNow::Many(count) => Shown::Many(*count),
        ValueNow::Thing(Some(_)) => Shown::Thing,
        ValueNow::Fields(values) => {
            let all: Option<Vec<String>> = values
                .iter()
                .map(|value| match shown(value, "") {
                    Shown::Words(words) => Some(words),
                    _ => None,
                })
                .collect();
            all.map_or(Shown::Nothing, |all| Shown::Words(all.join(", ")))
        }
        _ => Shown::Nothing,
    }
}

/// Returns the values of a part in the file when it is of this type. A choice has its name behind the type.
fn of_type<'t>(text: &'t str, kind: &str) -> Option<Fields<'t>> {
    let PartKind::Component { path, fields } = read_part(text, Limits::default()).ok()?.kind else {
        return None;
    };
    let found = path.type_path();
    let is_choice = found
        .strip_prefix(kind)
        .and_then(|rest| rest.strip_prefix("::"))
        .is_some_and(|choice| !choice.contains("::"));
    (found == kind || is_choice).then_some(fields)
}

fn written_part<'t>(thing: &'t ThingContent, kind: &str) -> Option<Fields<'t>> {
    let mut parts = thing.parts.iter().rev();
    parts.find_map(|part| of_type(part.text.as_str(), kind))
}

/// Returns the text of a value in the file, when it is there.
pub(crate) fn written_value(thing: &ThingContent, kind: &str, way: &str) -> Option<String> {
    written(&written_part(thing, kind)?, way).map(|value| value.text.to_owned())
}

/// Whether the file says this value, or one inside it.
fn is_written(fields: &Fields<'_>, way: &str) -> bool {
    written(fields, way).is_some()
}

fn written<'f, 't>(fields: &'f Fields<'t>, way: &str) -> Option<&'f Value<'t>> {
    let (step, rest) = way
        .split_once('.')
        .map_or((way, None), |(step, rest)| (step, Some(rest)));
    let value: Option<&Value<'_>> = match fields {
        Fields::None => None,
        Fields::Named { values, .. } => values
            .iter()
            .find(|value| value.name == step)
            .map(|value| &value.value),
        Fields::Listed { values, .. } => step
            .parse::<usize>()
            .ok()
            .and_then(|at| values.get(at))
            .map(|value| &value.value),
    };
    match (value?, rest) {
        (value, None) => Some(value),
        (value, Some(rest)) => match &value.kind {
            Written::Type { fields, .. } => written(fields, rest),
            _ => None,
        },
    }
}

#[cfg(test)]
mod tests;
