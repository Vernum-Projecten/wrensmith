// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The rows of one part, from what its type is and what its values are now.

use gpui_kit::SharedString;
use wrensmith_bsn::Fields;
use wrensmith_link::message::{ChoiceInfo, FieldInfo, SceneText, ValueKind, ValueLimits, ValueNow};

use super::{
    AIR, COLOUR, DEEPEST, Ends, Field, OneNumber, Optional, Row, Shown, TURN, Types, Why, Written,
    beside_each_other, colour, is_written, locked, names, one_number, starts, turn, written,
};
use crate::inspector::texts::{self, Number};
use crate::language::Text;
use crate::pieces::Summary;

/// Where a value stands.
pub(super) struct Place {
    pub(super) way: String,
    /// The same with the name of each choice, as our list has it.
    pub(super) known: String,
    pub(super) label: String,
    pub(super) depth: usize,
}

/// What is known about a value.
pub(super) struct What<'t> {
    pub(super) kind: &'t str,
    pub(super) limits: &'t ValueLimits,
    pub(super) help: Option<&'t SceneText>,
}

/// Makes the rows of one part.
pub(super) struct Rows<'t> {
    pub(super) part: &'t str,
    pub(super) types: &'t Types,
    /// The values of the part in the file.
    pub(super) written: Option<&'t Fields<'t>>,
    pub(super) is_by_game: bool,
    pub(super) all: Vec<Row>,
}

impl Rows<'_> {
    pub(super) fn add(
        &mut self,
        place: &Place,
        what: &What<'_>,
        now: &ValueNow,
        start: Option<&ValueNow>,
    ) {
        let kind = self.types.get(what.kind).map(|info| &info.kind);
        match (kind, now) {
            (Some(ValueKind::Optional { of }), ValueNow::Choice { values, .. })
                if self.add_optional(place, what, (of.as_str(), values), start) =>
            {
                return;
            }
            (Some(ValueKind::Choices { choices }), ValueNow::Choice { name, values })
                if what.kind != COLOUR
                    && place.depth < DEEPEST
                    && choices.iter().any(|choice| !choice.fields.is_empty()) =>
            {
                let chosen = choices.iter().find(|choice| choice.name == *name);
                self.add_choice(place, what, now, start);
                if let Some(chosen) = chosen {
                    self.add_chosen(place, what.kind, chosen, (values, start));
                }
                return;
            }
            // Its values would be missing without a word.
            (Some(ValueKind::Choices { choices }), ValueNow::Choice { values, .. })
                if what.kind != COLOUR
                    && !values.is_empty()
                    && choices.iter().any(|choice| !choice.fields.is_empty()) =>
            {
                let row = self.row(place, what, locked(now, what.kind, Why::NoField));
                self.all.push(row);
                return;
            }
            _ => {}
        }
        if let (Some(ValueKind::Fields { fields }), ValueNow::Fields(values)) = (kind, now)
            && place.depth < DEEPEST
            && what.kind != TURN
            && beside_each_other(fields, values, self.types).is_none()
        {
            self.add_inside(place, what, (fields, values), start);
            return;
        }
        let mut field = self.field(what, now, start);
        if self.is_by_game && !matches!(field, Field::Locked { .. }) {
            field = locked(now, what.kind, Why::ByGame);
        }
        let is_changed = start.is_some_and(|start| start != now) && self.is_written(&place.way);
        self.all.push(Row {
            is_changed,
            asset: self.asset(what.kind, now),
            ..self.row(place, what, field)
        });
    }

    /// Returns the file that a value names.
    fn asset(&self, kind: &str, now: &ValueNow) -> Option<String> {
        let is_file = |kind: &str| {
            let kind = self.types.get(kind).map(|info| &info.kind);
            matches!(kind, Some(ValueKind::File { .. }))
        };
        let text = match (self.types.get(kind).map(|info| &info.kind)?, now) {
            (ValueKind::File { .. }, ValueNow::One(text)) => text,
            (ValueKind::Optional { of }, ValueNow::Choice { values, .. })
                if is_file(of.as_str()) =>
            {
                match &values[..] {
                    [ValueNow::One(text)] => text,
                    _ => return None,
                }
            }
            _ => return None,
        };
        texts::text_for_person(text.as_str()).filter(|file| !file.is_empty())
    }

    /// Returns the field for a value that names a file of a kind that we list.
    fn file(&self, kind: &str, now: &ValueNow) -> Option<Field> {
        let (of, is_optional) = match &self.types.get(kind)?.kind {
            ValueKind::File { of } => (of.as_ref()?, false),
            ValueKind::Optional { of } => match &self.types.get(of.as_str())?.kind {
                ValueKind::File { of } => (of.as_ref()?, true),
                _ => return None,
            },
            _ => return None,
        };
        let (kind_of, inside) = names::file(of.as_str())?;
        // One that the game made has no name that a file can hold.
        let can_change = match now {
            ValueNow::One(_) => true,
            ValueNow::Choice { values, .. } => {
                matches!(&values[..], [] | [ValueNow::One(_)])
            }
            _ => false,
        };
        can_change.then(|| Field::File {
            kind: kind_of,
            inside,
            now: self.asset(kind, now).unwrap_or_default(),
            is_optional,
        })
    }

    /// Returns the field of a value that is another thing.
    fn thing(&self, kind: &str, now: &ValueNow) -> Option<Field> {
        let is_thing = |kind: &ValueKind| matches!(kind, ValueKind::Thing);
        let is_optional = match &self.types.get(kind)?.kind {
            ValueKind::Optional { of } => is_thing(&self.types.get(of.as_str())?.kind),
            kind if is_thing(kind) => false,
            _ => return None,
        };
        let now = match now {
            ValueNow::Thing(thing) => *thing,
            ValueNow::Choice { values, .. } => match &values[..] {
                [] => None,
                [ValueNow::Thing(thing)] => *thing,
                _ => return None,
            },
            _ => return None,
        };
        Some(Field::Thing { now, is_optional })
    }

    fn is_written(&self, way: &str) -> bool {
        self.written
            .is_some_and(|fields| way.is_empty() || is_written(fields, way))
    }

    /// Adds a value that can be missing. Returns false when nobody knows what it would begin with.
    fn add_optional(
        &mut self,
        place: &Place,
        what: &What<'_>,
        (of, values): (&str, &[ValueNow]),
        start: Option<&ValueNow>,
    ) -> bool {
        let kind = self.types.get(of).map(|info| &info.kind);
        let has_list = matches!(kind, Some(ValueKind::File { .. } | ValueKind::Thing));
        let Some(begins) =
            starts::of_type(self.types, of).filter(|_| !has_list && !self.is_by_game)
        else {
            return false;
        };
        // A file can also have the value without `Some` around it.
        let written = self.written.and_then(|fields| written(fields, &place.way));
        let has_some = written.is_none_or(|value| match &value.kind {
            Written::Type { path, .. } => path.type_path().rsplit("::").next() == Some("Some"),
            _ => false,
        });
        let way = if has_some {
            inside(&place.way, "0")
        } else {
            place.way.clone()
        };
        let at = self.all.len();
        let only = match start {
            Some(ValueNow::Choice { values, .. }) => values.first(),
            _ => None,
        };
        let of = What { kind: of, ..*what };
        match values {
            [value] => self.add(
                &Place {
                    way,
                    known: place.known.clone(),
                    label: place.label.clone(),
                    depth: place.depth,
                },
                &of,
                value,
                only,
            ),
            _ => self.all.push(self.row(place, what, Field::NotSet)),
        }
        if self.all.len() == at {
            self.all.push(self.row(place, what, Field::Heading));
        }
        let is_changed = start.is_some_and(|start| is_set(start) == values.is_empty())
            && self.is_written(&place.way);
        if let Some(row) = self.all.get_mut(at) {
            row.is_changed |= is_changed;
            row.optional = Some(Optional {
                way: place.way.clone(),
                begins: values.is_empty().then(|| format!("Some({begins})")),
            });
        }
        true
    }

    /// Adds the field of a choice whose values stand below it.
    fn add_choice(
        &mut self,
        place: &Place,
        what: &What<'_>,
        now: &ValueNow,
        start: Option<&ValueNow>,
    ) {
        let label = if place.label.is_empty() {
            SharedString::from(Text::new("inspector.kind")).into()
        } else {
            place.label.clone()
        };
        let field = match self.field(what, now, start) {
            field @ Field::Locked { .. } => field,
            _ if self.is_by_game => locked(now, what.kind, Why::ByGame),
            field => field,
        };
        let is_changed = match (now, start) {
            (ValueNow::Choice { name, .. }, Some(ValueNow::Choice { name: start, .. })) => {
                name != start && self.is_written(&place.way)
            }
            _ => false,
        };
        self.all.push(Row {
            label,
            is_changed,
            ..self.row(place, what, field)
        });
    }

    /// Adds the values of the choice that is there now.
    fn add_chosen(
        &mut self,
        place: &Place,
        kind: &str,
        chosen: &ChoiceInfo,
        (values, start): (&[ValueNow], Option<&ValueNow>),
    ) {
        let name = chosen.name.as_str();
        let starts = match start {
            Some(ValueNow::Choice {
                name: start,
                values,
            }) if start.as_str() == name => &values[..],
            _ => &[],
        };
        let is_alone = chosen.fields.len() == 1;
        for (at, (field, value)) in chosen.fields.iter().zip(values).enumerate() {
            let step = step(field, at);
            let label = match &field.name {
                Some(name) => names::in_words(name.as_str()),
                // The name of the choice says it already.
                None if is_alone && self.opens(field, value) => String::new(),
                None if is_alone => names::choice(kind, name).0,
                None => value_at(at),
            };
            let below = Place {
                way: inside(&place.way, &step),
                known: inside(&place.known, &format!("{name}.{step}")),
                label,
                depth: place.depth.saturating_add(1),
            };
            let of = What {
                kind: field.of.as_str(),
                limits: &field.limits,
                help: field.help.as_ref(),
            };
            let row = self.all.len();
            self.add(&below, &of, value, starts.get(at));
            if field.name.is_none() {
                self.cannot_be_left_out(row, &below.way, of.kind, starts.get(at));
            }
        }
    }

    /// Whether the values inside get rows of their own.
    fn opens(&self, field: &FieldInfo, value: &ValueNow) -> bool {
        let kind = field.of.as_str();
        let Some(ValueKind::Fields { fields }) = self.types.get(kind).map(|info| &info.kind) else {
            return false;
        };
        let ValueNow::Fields(values) = value else {
            return false;
        };
        kind != TURN && beside_each_other(fields, values, self.types).is_none()
    }

    fn row(&self, place: &Place, what: &What<'_>, mut field: Field) -> Row {
        // Bevy only writes these down in words.
        if let Field::Number(one) = &mut field
            && let Some((least, most)) = names::limits(self.part, &place.known)
        {
            let limits = &mut one.limits;
            limits.least = limits.least.take().or_else(|| Some(least.into()));
            limits.most = limits.most.take().or_else(|| most.map(Into::into));
        }
        Row {
            part: self.part.to_owned(),
            way: place.way.clone(),
            known: place.known.clone(),
            label: place.label.clone(),
            unit: match &field {
                Field::Number(one) if one.number == Number::Time => Some("s".to_owned()),
                _ => None,
            },
            help: what.help.and_then(|help| Summary::of(help.as_str())),
            depth: place.depth,
            file: None,
            asset: None,
            optional: None,
            start: None,
            field,
            is_changed: false,
        }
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
            self.all.push(self.row(place, what, Field::Heading));
        }
        for (at, (field, value)) in fields.iter().zip(values).enumerate() {
            let step = step(field, at);
            let label = match &field.name {
                Some(name) => names::in_words(name.as_str()),
                None if is_wrapper => place.label.clone(),
                None => value_at(at),
            };
            let inside = Place {
                way: inside(&place.way, &step),
                known: inside(&place.known, &step),
                label,
                depth: place.depth.saturating_add(usize::from(has_heading)),
            };
            let of = What {
                kind: field.of.as_str(),
                limits: &field.limits,
                help: field.help.as_ref().or(what.help.filter(|_| is_wrapper)),
            };
            let row = self.all.len();
            self.add(&inside, &of, value, starts.get(at));
            if field.name.is_none() && fields.len() > 1 {
                self.cannot_be_left_out(row, &inside.way, of.kind, starts.get(at));
            }
        }
    }

    /// Notes what a value starts with that the file cannot leave out, when it got a field of its own.
    fn cannot_be_left_out(&mut self, row: usize, way: &str, kind: &str, start: Option<&ValueNow>) {
        if let Some(row) = self.all.get_mut(row).filter(|row| row.whole_way() == way) {
            row.start = start.and_then(|start| starts::as_written(self.types, kind, start));
        }
    }

    fn field(&self, what: &What<'_>, now: &ValueNow, start: Option<&ValueNow>) -> Field {
        let Some(info) = self.types.get(what.kind) else {
            return locked(now, what.kind, Why::NoField);
        };
        if what.kind == COLOUR {
            return colour(now).map_or_else(|| locked(now, what.kind, Why::Colour), Field::Colour);
        }
        // Without a file, the loader of scenes gives a sky the air of the earth.
        if what.kind == AIR && matches!(now, ValueNow::One(text) if text.as_str() == "\"\"") {
            return Field::Locked {
                shown: Shown::Words(SharedString::from(Text::new("inspector.air_of_earth")).into()),
                why: Why::Air,
            };
        }
        if let Some(file) = self.file(what.kind, now) {
            return file;
        }
        if let Some(thing) = self.thing(what.kind, now) {
            return thing;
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
            (ValueKind::Time, ValueNow::One(text)) if texts::read_time(text.as_str()).is_some() => {
                Some(Field::Number(OneNumber {
                    number: Number::Time,
                    text: text.as_str().to_owned(),
                    limits: what.limits.clone(),
                }))
            }
            (ValueKind::Range { of, with_end }, ValueNow::One(text)) => {
                let of = What {
                    kind: of.as_str(),
                    ..*what
                };
                let kind = self
                    .types
                    .get(of.kind)
                    .map_or(&ValueKind::Fraction, |it| &it.kind);
                let ends = texts::ends_of(text.as_str());
                let ends = ends.map(|ends| ends.map(|text| one_number(&of, kind, &text.into())));
                ends.map(|numbers| {
                    Field::Range(Ends {
                        numbers,
                        with_end: *with_end,
                        is_share: false,
                    })
                })
            }
            (ValueKind::Choices { choices }, ValueNow::Choice { name, .. }) => {
                let name = name.as_str();
                let all = choices.iter().filter_map(|choice| {
                    let text = starts::of_choice(self.types, what.kind, choice);
                    // What is there now can have values that nobody can write anew.
                    let text = text.or_else(|| (choice.name.as_str() == name).then(String::new));
                    Some((choice.name.as_str().to_owned(), text?))
                });
                let start = match start {
                    Some(ValueNow::Choice { name, .. }) => Some(name.as_str().to_owned()),
                    _ => None,
                };
                Some(Field::Choice {
                    of: what.kind.to_owned(),
                    choices: all.collect(),
                    now: name.to_owned(),
                    start,
                })
            }
            _ => None,
        };
        known.unwrap_or_else(|| {
            let is_list = matches!(info.kind, ValueKind::List { .. } | ValueKind::Pairs { .. });
            locked(
                now,
                what.kind,
                if is_list { Why::List } else { Why::NoField },
            )
        })
    }
}

fn inside(way: &str, step: &str) -> String {
    if way.is_empty() {
        return step.to_owned();
    }
    format!("{way}.{step}")
}

/// Names a value that has only a place in the code.
fn value_at(at: usize) -> String {
    let number = at.saturating_add(1).to_string();
    Text::new("inspector.value_at")
        .with(&[("number", &number)])
        .into()
}

fn step(field: &FieldInfo, at: usize) -> String {
    let name = field.name.as_ref();
    name.map_or_else(|| at.to_string(), |name| name.as_str().to_owned())
}

fn is_set(value: &ValueNow) -> bool {
    matches!(value, ValueNow::Choice { values, .. } if !values.is_empty())
}
