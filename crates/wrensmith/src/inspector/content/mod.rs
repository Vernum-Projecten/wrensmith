// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the inspector shows of a thing, without a window: its parts, with a field for each value.

mod coming;

use std::collections::BTreeMap;

use gpui_kit::{Hsla, SharedString};
use wrensmith_bsn::{Fields, Limits, PartKind, Value, ValueKind as Written, read_part};
use wrensmith_link::message::{
    FieldInfo, PartFrom, PartNow, SceneText, ThingContent, ThingValues, TypeInfo, ValueKind,
    ValueLimits, ValueNow, WhyLeftOut, WhyLocked,
};
use wrensmith_scene::misplaced;

use super::texts::{self, Number};
pub(super) use crate::bevy_names::MATERIAL;
use crate::bevy_names::{self as names, MESH, PartName};
use crate::language::Text;
pub(super) use coming::coming;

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
    pub(super) help: Option<String>,
    pub(super) is_in_file: bool,
    pub(super) note: Option<Note>,
    /// What it belongs on, such as "a lamp", when it does nothing on this thing.
    pub(super) belongs_on: Option<&'static str>,
    pub(super) rows: Vec<Row>,
    /// The values that a person seldom needs.
    pub(super) more: Vec<Row>,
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
    pub(super) label: String,
    pub(super) unit: Option<String>,
    pub(super) help: Option<String>,
    /// How many others it stands in.
    pub(super) depth: usize,
    pub(super) field: Field,
    /// The file with the colour of a simple shape.
    pub(super) file: Option<String>,
    /// Whether the file has another value than the one that it starts with.
    pub(super) is_changed: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Field {
    /// A name above the values inside it.
    Heading,
    Number(OneNumber),
    /// Numbers beside each other, such as X, Y and Z.
    Numbers(Vec<(String, OneNumber)>),
    /// x, y, z and w of a rotation, as the file writes them.
    Turn([String; 4]),
    Switch(bool),
    Text(String),
    Choice {
        kind: String,
        choices: Vec<String>,
        now: String,
    },
    Colour(Hsla),
    Locked {
        shown: Shown,
        why: Why,
    },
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
}

/// Why a person can only read a value.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Why {
    /// The inspector has no field for this kind.
    NoField,
    /// What the air of a sky is made of. Bevy loads no file with another one.
    Air,
    List,
    /// Brighter than white, or of a kind that the picker does not have.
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
    Content {
        name,
        parts,
        misfits: values.misfits.iter().map(raw).collect(),
    }
}

/// The place is what a person looks for first.
fn place_first(parts: &mut [Part]) {
    parts.sort_by_key(|part| part.kind != "bevy_transform::components::transform::Transform");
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
            row.field = Field::Colour(colour);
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

fn raw(text: &SceneText) -> String {
    text.as_str().to_owned()
}

fn without_values(kind: &str) -> Part {
    let name = names::part(kind);
    Part {
        title: title(kind, name),
        kind: kind.to_owned(),
        help: None,
        is_in_file: true,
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
            label: String::new(),
            unit: None,
            help: None,
            depth: 0,
            file: None,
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
        Place {
            way: String::new(),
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
            .and_then(|name| name.says.clone())
            .or_else(|| info.and_then(|info| info.help.as_ref().map(raw))),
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
    for mut row in all {
        if let Some((at, known)) = name.value(&row.way) {
            around = Some((format!("{}.", row.way), at, row.depth));
            known.name.clone_into(&mut row.label);
            row.unit = known.unit.map(ToOwned::to_owned);
            row.depth = 0;
            first.push((at, row));
        } else if let Some((way, at, depth)) = &around
            && row.way.starts_with(way)
        {
            row.depth = row.depth.saturating_sub(*depth);
            first.push((*at, row));
        } else {
            more.push(row);
        }
    }
    // A name above values that all went to the first ones says nothing.
    let ways: Vec<String> = more.iter().map(|row| row.way.clone()).collect();
    more.retain(|row| {
        let inside = format!("{}.", row.way);
        row.field != Field::Heading || ways.iter().any(|way| way.starts_with(&inside))
    });
    first.sort_by_key(|(at, _)| *at);
    let first: Vec<Row> = first.into_iter().map(|(_, row)| row).collect();
    if first.is_empty() {
        return (more, first);
    }
    (first, more)
}

/// Where a value stands.
struct Place {
    way: String,
    label: String,
    depth: usize,
}

/// What is known about a value.
struct What<'t> {
    kind: &'t str,
    limits: &'t ValueLimits,
    help: Option<&'t SceneText>,
}

/// Makes the rows of one part.
struct Rows<'t> {
    part: &'t str,
    types: &'t Types,
    /// The values of the part in the file.
    written: Option<&'t Fields<'t>>,
    is_by_game: bool,
    all: Vec<Row>,
}

impl Rows<'_> {
    fn add(&mut self, place: Place, what: &What<'_>, now: &ValueNow, start: Option<&ValueNow>) {
        let kind = self.types.get(what.kind).map(|info| &info.kind);
        if let (Some(ValueKind::Fields { fields }), ValueNow::Fields(values)) = (kind, now)
            && place.depth < DEEPEST
            && what.kind != TURN
            && beside_each_other(fields, values, self.types).is_none()
        {
            self.add_inside(&place, what, (fields, values), start);
            return;
        }
        let mut field = self.field(what, now);
        if self.is_by_game && !matches!(field, Field::Locked { .. }) {
            field = locked(now, Why::ByGame);
        }
        let is_changed = start.is_some_and(|start| start != now)
            && self
                .written
                .is_some_and(|fields| is_written(fields, &place.way));
        self.all.push(Row {
            part: self.part.to_owned(),
            way: place.way,
            label: place.label,
            unit: None,
            help: what.help.map(raw),
            depth: place.depth,
            file: None,
            field,
            is_changed,
        });
    }

    fn add_inside(
        &mut self,
        place: &Place,
        what: &What<'_>,
        (fields, values): (&[FieldInfo], &[ValueNow]),
        start: Option<&ValueNow>,
    ) {
        let starts = match start {
            Some(ValueNow::Fields(starts)) => &starts[..],
            _ => &[],
        };
        let is_wrapper = matches!(fields, [only] if only.name.is_none());
        let has_heading = !place.label.is_empty() && !is_wrapper && !fields.is_empty();
        if has_heading {
            self.all.push(Row {
                part: self.part.to_owned(),
                way: place.way.clone(),
                label: place.label.clone(),
                unit: None,
                help: what.help.map(raw),
                depth: place.depth,
                file: None,
                field: Field::Heading,
                is_changed: false,
            });
        }
        for (at, (field, value)) in fields.iter().zip(values).enumerate() {
            let step = field
                .name
                .as_ref()
                .map_or_else(|| at.to_string(), |name| name.as_str().to_owned());
            let label = match &field.name {
                Some(name) => names::in_words(name.as_str()),
                None if is_wrapper => place.label.clone(),
                None => at.saturating_add(1).to_string(),
            };
            let way = if place.way.is_empty() {
                step
            } else {
                format!("{}.{step}", place.way)
            };
            let inside = Place {
                way,
                label,
                depth: place.depth.saturating_add(usize::from(has_heading)),
            };
            let of = What {
                kind: field.of.as_str(),
                limits: &field.limits,
                help: field.help.as_ref().or(what.help.filter(|_| is_wrapper)),
            };
            self.add(inside, &of, value, starts.get(at));
        }
    }

    fn field(&self, what: &What<'_>, now: &ValueNow) -> Field {
        let Some(info) = self.types.get(what.kind) else {
            return locked(now, Why::NoField);
        };
        if what.kind == COLOUR {
            return colour(now).map_or_else(|| locked(now, Why::Colour), Field::Colour);
        }
        // Without a file, the loader of scenes gives a sky the air of the earth.
        if what.kind == AIR && matches!(now, ValueNow::One(text) if text.as_str() == "\"\"") {
            return Field::Locked {
                shown: Shown::Words(SharedString::from(Text::new("inspector.air_of_earth")).into()),
                why: Why::Air,
            };
        }
        let known = match (&info.kind, now) {
            (ValueKind::YesNo, ValueNow::One(text)) => match text.as_str() {
                "true" => Some(Field::Switch(true)),
                "false" => Some(Field::Switch(false)),
                _ => None,
            },
            (ValueKind::Whole(_) | ValueKind::Fraction, ValueNow::One(text)) => {
                Some(Field::Number(one_number(what, &info.kind, text)))
            }
            (ValueKind::Text, ValueNow::One(text)) => {
                texts::text_for_person(text.as_str()).map(Field::Text)
            }
            (ValueKind::Fields { .. }, ValueNow::Fields(values)) if what.kind == TURN => {
                turn(values).map(Field::Turn)
            }
            (ValueKind::Fields { fields }, ValueNow::Fields(values)) => {
                beside_each_other(fields, values, self.types).map(Field::Numbers)
            }
            (ValueKind::Choices { choices }, ValueNow::Choice { name, .. })
                if !choices.is_empty() && choices.iter().all(|choice| choice.fields.is_empty()) =>
            {
                let all = choices.iter().map(|choice| choice.name.as_str().to_owned());
                Some(Field::Choice {
                    kind: what.kind.to_owned(),
                    choices: all.collect(),
                    now: name.as_str().to_owned(),
                })
            }
            _ => None,
        };
        known.unwrap_or_else(|| {
            let is_list = matches!(info.kind, ValueKind::List { .. } | ValueKind::Pairs { .. });
            locked(now, if is_list { Why::List } else { Why::NoField })
        })
    }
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

fn colour(now: &ValueNow) -> Option<Hsla> {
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

fn locked(now: &ValueNow, why: Why) -> Field {
    let (shown, why) = match now {
        ValueNow::Locked { why: known, text } => {
            let why = match known {
                WhyLocked::NoText => Why::NoText,
                WhyLocked::NoNumber => Why::NoNumber,
                WhyLocked::MadeByGame => Why::ByGame,
                WhyLocked::TooMuch => Why::TooMuch,
                _ => why,
            };
            (Shown::Words(text.as_str().to_owned()), why)
        }
        other => (shown(other), why),
    };
    Field::Locked { shown, why }
}

fn shown(now: &ValueNow) -> Shown {
    match now {
        ValueNow::One(text) => {
            let text = text.as_str();
            Shown::Words(texts::text_for_person(text).unwrap_or_else(|| text.to_owned()))
        }
        ValueNow::Choice { name, values } => match (name.as_str(), &values[..]) {
            ("None", []) => Shown::Nothing,
            ("Some", [only]) => shown(only),
            (name, _) => Shown::Words(names::in_words(name)),
        },
        ValueNow::Many(count) => Shown::Many(*count),
        ValueNow::Thing(Some(_)) => Shown::Thing,
        ValueNow::Fields(values) => {
            let all: Option<Vec<String>> = values
                .iter()
                .map(|value| match shown(value) {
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
