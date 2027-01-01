// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Reading values.
//!
//! A value can hold values. The open ones wait in a list and not on the stack, because a thread
//! of a game may have little of it.

use super::Reader;
use super::lex::Sign;
use crate::mistake::{Mistake, MistakeKind};
use crate::not_yet::NotYet;
use crate::quotes::unquote;
use crate::tree::{Fields, ListedValue, NamedValue, Path, Value, ValueKind};

/// A type or a tuple whose last bracket is still to come.
struct Open<'t> {
    start: usize,
    /// Nothing for a tuple.
    path: Option<Path<'t>>,
    inside: usize,
    values: Values<'t>,
    /// The start of a range that this value ends, and whether the end belongs to it.
    range: Option<(Value<'t>, bool)>,
}

enum Values<'t> {
    Named(Vec<NamedValue<'t>>, Option<Field<'t>>),
    Listed(Vec<ListedValue<'t>>),
}

/// The name of the value that is read now.
struct Field<'t> {
    name: &'t str,
    is_property: bool,
    start: usize,
}

/// What stands at the start of a value.
enum Begun<'t> {
    Whole(Value<'t>),
    Open(Open<'t>),
}

impl<'t> Reader<'t> {
    /// Reads a type with its values.
    pub(super) fn kind_with_fields(&mut self) -> Result<(Path<'t>, Fields<'t>), Mistake> {
        if self.sees('{') {
            return Err(self.refuse(MistakeKind::Code));
        }
        let path = self.path()?;
        let fields = self.fields_of(path)?;
        Ok((path, fields))
    }

    /// Reads the values of a type whose name was read, when it has any.
    pub(super) fn fields_of(&mut self, path: Path<'t>) -> Result<Fields<'t>, Mistake> {
        let whole = match self.begin_type(path)? {
            Begun::Whole(value) => value,
            Begun::Open(open) => self.finish(open)?,
        };
        Ok(match whole.kind {
            ValueKind::Type { fields, .. } => fields,
            _ => Fields::None,
        })
    }

    pub(super) fn value(&mut self) -> Result<Value<'t>, Mistake> {
        let first = self.whole_value()?;
        let Some(with_end) = self.range()? else {
            return Ok(first);
        };
        let last = self.whole_value()?;
        Ok(self.join_range(first, last, with_end))
    }

    fn whole_value(&mut self) -> Result<Value<'t>, Mistake> {
        match self.begin()? {
            Begun::Whole(value) => Ok(value),
            Begun::Open(open) => self.finish(open),
        }
    }

    /// Reads on until an open value is whole.
    fn finish(&mut self, first: Open<'t>) -> Result<Value<'t>, Mistake> {
        let (mut open, mut whole) = (vec![first], None);
        // The start of a range, for the value that comes next.
        let mut range: Option<(Value<'t>, bool)> = None;
        while let Some(last) = open.last_mut() {
            if let Some(value) = whole.take() {
                let value = if let Some((from, with_end)) = range.take() {
                    self.join_range(from, value, with_end)
                } else if let Some(with_end) = self.range()? {
                    range = Some((value, with_end));
                    match self.begin()? {
                        Begun::Whole(value) => whole = Some(value),
                        Begun::Open(mut next) => {
                            next.range = range.take();
                            open.push(next);
                        }
                    }
                    continue;
                } else {
                    value
                };
                let comma = self.sees(',').then_some(self.next.start);
                last.add(value, comma);
                if comma.is_some() {
                    self.take()?;
                } else if !self.sees(last.bracket()) {
                    return Err(self.refuse(MistakeKind::WrongSign));
                }
            }
            if self.sees(last.bracket()) {
                let end = self.close(last.bracket())?;
                let Some(closed) = open.pop() else {
                    break;
                };
                let (value, from) = self.close_value(closed, end.start)?;
                range = from;
                if open.is_empty() {
                    return Ok(value);
                }
                whole = Some(value);
                continue;
            }
            if let Values::Named(_, field) = &mut last.values {
                *field = Some(self.field()?);
            }
            match self.begin()? {
                Begun::Whole(value) => whole = Some(value),
                Begun::Open(next) => open.push(next),
            }
        }
        Err(self.refuse(MistakeKind::WrongSign))
    }

    /// Makes a value of what stood between two brackets. Returns the start of its range too.
    fn close_value(
        &self,
        open: Open<'t>,
        end: usize,
    ) -> Result<(Value<'t>, Option<(Value<'t>, bool)>), Mistake> {
        let inside = open.inside;
        let kind = match (open.path, open.values) {
            (Some(path), Values::Named(values, _)) => ValueKind::Type {
                path,
                fields: Fields::Named {
                    inside,
                    values,
                    end,
                },
            },
            (Some(path), Values::Listed(values)) => ValueKind::Type {
                path,
                fields: Fields::Listed {
                    inside,
                    values,
                    end,
                },
            },
            (None, Values::Listed(values)) => ValueKind::Tuple {
                inside,
                values,
                end,
            },
            (None, Values::Named(..)) => return Err(self.refuse(MistakeKind::Code)),
        };
        self.refuse_code()?;
        Ok((self.value_from(open.start, kind), open.range))
    }

    /// Reads a value up to its first bracket, or all of it when it has none.
    fn begin(&mut self) -> Result<Begun<'t>, Mistake> {
        self.count_value()?;
        let start = self.next.start;
        let kind = match self.next.sign {
            Sign::Int(number) => ValueKind::Int(number),
            Sign::Float(number) => ValueKind::Float(number),
            Sign::Bool(answer) => ValueKind::Bool(answer),
            Sign::Letter(letter) => ValueKind::Letter(letter),
            Sign::Quoted => {
                let inside = self.next.start.saturating_add(1)..self.next.end.saturating_sub(1);
                ValueKind::Text(unquote(self.slice(inside.start, inside.end)))
            }
            Sign::Mark('#') => {
                self.note(NotYet::Reference, start);
                self.take()?;
                if self.next.sign != Sign::Name {
                    return Err(self.refuse(MistakeKind::WrongSign));
                }
                ValueKind::Reference(self.slice(self.next.start, self.next.end))
            }
            Sign::Mark('(') => {
                self.note(NotYet::Tuple, start);
                self.open('(')?;
                return Ok(Begun::Open(Open {
                    start,
                    path: None,
                    inside: self.behind,
                    values: Values::Listed(Vec::new()),
                    range: None,
                }));
            }
            Sign::Name | Sign::TwoColons => {
                if self.next.sign == Sign::TwoColons {
                    self.note(NotYet::ValueFromRoot, start);
                }
                let path = self.path()?;
                return self.begin_type(path);
            }
            Sign::Mark('[') => return Err(self.refuse(MistakeKind::ListOfValues)),
            Sign::Mark('{' | '|' | '&' | '*' | '!') => {
                return Err(self.refuse(MistakeKind::Code));
            }
            _ => return Err(self.refuse(MistakeKind::WrongSign)),
        };
        self.take()?;
        Ok(Begun::Whole(self.value_from(start, kind)))
    }

    fn begin_type(&mut self, path: Path<'t>) -> Result<Begun<'t>, Mistake> {
        let start = path.start;
        let values = if self.sees('{') {
            self.open('{')?;
            Values::Named(Vec::new(), None)
        } else if self.sees('(') {
            self.open('(')?;
            Values::Listed(Vec::new())
        } else {
            self.refuse_code()?;
            let fields = Fields::None;
            let whole = self.value_from(start, ValueKind::Type { path, fields });
            return Ok(Begun::Whole(whole));
        };
        Ok(Begun::Open(Open {
            start,
            path: Some(path),
            inside: self.behind,
            values,
            range: None,
        }))
    }

    /// Reads the name before a value.
    fn field(&mut self) -> Result<Field<'t>, Mistake> {
        let start = self.next.start;
        let is_property = self.sees('@');
        if is_property {
            self.note(NotYet::Property, start);
            self.take()?;
        }
        if self.next.sign == Sign::Range {
            return Err(self.refuse(MistakeKind::Code));
        }
        let name = self.expect(Sign::Name)?;
        let has_colon = self.take_if(Sign::Mark(':'))?;
        if self.sees(',') || self.sees('}') {
            let kind = MistakeKind::FieldWithoutValue;
            return Err(self.lexer.mistake(kind, name.start, name.end));
        }
        if !has_colon {
            return Err(self.refuse(MistakeKind::WrongSign));
        }
        Ok(Field {
            name: self.slice(name.start, name.end),
            is_property,
            start,
        })
    }

    /// Takes the points of a range, and returns whether its end belongs to it.
    fn range(&mut self) -> Result<Option<bool>, Mistake> {
        let with_end = match self.next.sign {
            Sign::Range => false,
            Sign::RangeWithEnd => true,
            _ => return Ok(None),
        };
        self.note(NotYet::Range, self.next.start);
        self.take()?;
        Ok(Some(with_end))
    }

    fn join_range(&self, from: Value<'t>, to: Value<'t>, with_end: bool) -> Value<'t> {
        let start = from.start;
        let kind = ValueKind::Range {
            from: Box::new(from),
            to: Box::new(to),
            with_end,
        };
        self.value_from(start, kind)
    }

    fn value_from(&self, start: usize, kind: ValueKind<'t>) -> Value<'t> {
        Value {
            kind,
            text: self.slice(start, self.behind),
            start,
        }
    }
}

impl<'t> Open<'t> {
    const fn bracket(&self) -> char {
        match self.values {
            Values::Named(..) => '}',
            Values::Listed(_) => ')',
        }
    }

    fn add(&mut self, value: Value<'t>, comma: Option<usize>) {
        match &mut self.values {
            Values::Named(values, field) => values.extend(field.take().map(|field| NamedValue {
                name: field.name,
                is_property: field.is_property,
                start: field.start,
                value,
                comma,
            })),
            Values::Listed(values) => values.push(ListedValue { value, comma }),
        }
    }
}
