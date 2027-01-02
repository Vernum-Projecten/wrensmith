// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Changing one value in the text of a component. Everything else in it stays.

use std::ops::Range;

use wrensmith_bsn::trivia::{Piece, ends_in_line_comment, next_piece};
use wrensmith_bsn::{
    Fields, Limits, ListedValue, NamedValue, Part, PartKind, Value, ValueKind, read_part,
    read_value,
};

use super::error::{EditError, Step};
use crate::text::{common_indent, glue, line_indent, reindent};

/// How new lines in a component are written.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Style<'a> {
    pub(crate) newline: &'a str,
    /// The space at the start of the line on which the component begins.
    pub(crate) indent: &'a str,
    /// One step to the right.
    pub(crate) unit: &'a str,
}

/// The values between two brackets, or the place where they can come.
pub(super) enum Inside<'v, 't> {
    None { end: usize },
    Named(Range<usize>, &'v [NamedValue<'t>]),
    Listed(Range<usize>, &'v [ListedValue<'t>]),
}

/// A value that is there, or the place for one that is not.
pub(super) enum Place<'v, 't> {
    Value(&'v Value<'t>),
    Missing(Inside<'v, 't>, &'v Step),
}

/// Sets a value, and adds it when only the last step is missing.
///
/// The comments around the new value are left out.
pub(crate) fn set(
    text: &str,
    steps: &[Step],
    value: &str,
    style: Style<'_>,
) -> Result<String, EditError> {
    let value = read_value(value, Limits::default())?.text;
    let part = read_part(text, Limits::default())?;
    let new = match find(&part, steps)? {
        Place::Value(old) => {
            let mut new = text.to_owned();
            let value = fit(value, text, old.start, style);
            new.replace_range(old.start..end_of(old), &value);
            if value.starts_with(':')
                && new
                    .get(..old.start)
                    .is_some_and(|before| before.ends_with(':'))
            {
                new.insert(old.start, ' ');
            }
            new
        }
        Place::Missing(inside, step) => {
            let missing = EditError::ValueNotWritten(steps.len().saturating_sub(1));
            add(text, &inside, step, value, style).ok_or(missing)?
        }
    };
    read_part(&new, Limits::default())?;
    Ok(new)
}

/// Whether a component is only its name, without brackets.
pub(crate) fn is_bare(text: &str) -> bool {
    let part = read_part(text, Limits::default());
    part.is_ok_and(|part| {
        matches!(
            part.kind,
            PartKind::Component {
                fields: Fields::None,
                ..
            }
        )
    })
}

/// Whether the text has a value for all steps.
pub(crate) fn has(text: &str, steps: &[Step]) -> bool {
    let part = read_part(text, Limits::default());
    part.is_ok_and(|part| matches!(find(&part, steps), Ok(Place::Value(_))))
}

/// Returns how many steps of a way lead to values that the text has.
pub(crate) fn steps_there(text: &str, steps: &[Step]) -> usize {
    let ways = (1..=steps.len()).filter_map(|count| steps.get(..count));
    ways.take_while(|way| has(text, way)).count()
}

/// Leaves a value out, so that the type or an earlier part gives it.
pub(crate) fn clear(text: &str, steps: &[Step], newline: &str) -> Result<String, EditError> {
    let part = read_part(text, Limits::default())?;
    let depth = steps.len();
    let (last, outer) = steps.split_last().ok_or(EditError::Nothing)?;
    let inside = inside_of(&part, outer)?;
    let is_missing = || EditError::ValueNotWritten(depth.saturating_sub(1));
    let (at, spans) = match (&inside, last) {
        (Inside::Named(_, values), Step::Name(_) | Step::Property(_)) => {
            let at = values.iter().rposition(|value| is_at(value, last));
            let spans = values.iter().map(|value| Span {
                start: value.start,
                end: end_of(&value.value),
                comma: value.comma,
            });
            (at.ok_or_else(is_missing)?, spans.collect::<Vec<_>>())
        }
        (Inside::Listed(_, values), Step::Number(number)) => {
            if *number >= values.len() {
                return Err(is_missing());
            }
            if number.saturating_add(1) != values.len() {
                return Err(EditError::NotTheLast);
            }
            let spans = values.iter().map(|value| Span {
                start: value.value.start,
                end: end_of(&value.value),
                comma: value.comma,
            });
            (*number, spans.collect())
        }
        (Inside::None { .. }, _) => return Err(is_missing()),
        _ => return Err(EditError::WrongStep(depth.saturating_sub(1))),
    };
    let new = cut(text, &spans, at, newline).ok_or_else(is_missing)?;
    read_part(&new, Limits::default())?;
    Ok(new)
}

#[derive(Clone, Copy)]
struct Span {
    start: usize,
    end: usize,
    comma: Option<usize>,
}

impl Span {
    /// Returns the place behind it and its comma.
    fn end_with_comma(self) -> usize {
        self.comma.map_or(self.end, |comma| comma.saturating_add(1))
    }
}

/// Cuts a value out, with its comma and the comment behind it.
fn cut(text: &str, spans: &[Span], at: usize, newline: &str) -> Option<String> {
    let span = *spans.get(at)?;
    let mut end = behind_comment(text, span.end_with_comma());
    let mut start = span.start;
    let before = text.get(..start)?;
    let kept = before.trim_end_matches([' ', '\t', '\r', '\n']);
    let rest = text.get(end..)?;
    // The space before it goes too, unless a line comment needs its new line.
    if glue(kept, rest, newline).len() == kept.len().saturating_add(rest.len()) {
        start = kept.len();
    } else {
        let rest_of_line = rest.trim_start_matches([' ', '\t']);
        end = end.saturating_add(rest.len().saturating_sub(rest_of_line.len()));
    }
    let is_last = at.saturating_add(1) == spans.len();
    let mut head = text.get(..start)?.to_owned();
    if is_last
        && span.comma.is_none()
        && let Some(comma) = at.checked_sub(1).and_then(|at| spans.get(at)?.comma)
    {
        // The one before it is the last now, and had a comma only because of this one.
        head.remove(comma);
    }
    let tail = text.get(end..)?;
    Some(if ends_in_line_comment(&head) {
        glue(&head, tail, newline)
    } else {
        head + tail
    })
}

/// Goes behind the comments that end the line of a value.
pub(super) fn behind_comment(text: &str, from: usize) -> usize {
    // When the line goes on, the comments may belong to what follows.
    comments_behind(text, from).unwrap_or(from)
}

/// Goes behind the comments that end the line of the last value, or that stand before the bracket.
pub(super) fn behind_last(text: &str, from: usize) -> usize {
    comments_behind(text, from).unwrap_or_else(|end| end)
}

/// Returns the place behind the comments of this line. It is an error when something else follows on the line.
fn comments_behind(text: &str, from: usize) -> Result<usize, usize> {
    let (mut at, mut end) = (from, from);
    while let Some(found) = next_piece(text, at) {
        let piece = text.get(at..found.end).unwrap_or_default();
        match found.piece {
            Piece::Space if piece.contains('\n') => return Ok(end),
            Piece::Space => {}
            Piece::LineComment | Piece::BlockComment => end = found.end,
            Piece::Quoted | Piece::Other => return Err(end),
        }
        at = found.end;
    }
    Ok(end)
}

pub(super) const fn end_of(value: &Value<'_>) -> usize {
    value.start.saturating_add(value.text.len())
}

pub(super) fn find<'v, 't>(
    part: &'v Part<'t>,
    steps: &'v [Step],
) -> Result<Place<'v, 't>, EditError> {
    let (last, outer) = steps.split_last().ok_or(EditError::Nothing)?;
    let inside = inside_of(part, outer)?;
    step(inside, last, outer.len())
}

/// Goes all steps, and looks at the values that are there.
fn inside_of<'v, 't>(part: &'v Part<'t>, steps: &'v [Step]) -> Result<Inside<'v, 't>, EditError> {
    let (PartKind::Component { path, fields }
    | PartKind::Template { path, fields }
    | PartKind::TemplateValue { path, fields }) = &part.kind
    else {
        return Err(EditError::NoValues);
    };
    let mut inside = fields_of(fields, path.start.saturating_add(path.text.len()));
    for (count, next) in steps.iter().enumerate() {
        inside = match step(inside, next, count)? {
            Place::Missing(..) => return Err(EditError::ValueNotWritten(count)),
            Place::Value(value) => match &value.kind {
                ValueKind::Type { path, fields } => {
                    fields_of(fields, path.start.saturating_add(path.text.len()))
                }
                ValueKind::Tuple {
                    inside,
                    values,
                    end,
                } => Inside::Listed(*inside..*end, values),
                _ => return Err(EditError::WrongStep(count.saturating_add(1))),
            },
        };
    }
    Ok(inside)
}

fn fields_of<'v, 't>(fields: &'v Fields<'t>, end: usize) -> Inside<'v, 't> {
    match fields {
        Fields::None => Inside::None { end },
        Fields::Named {
            inside,
            values,
            end,
        } => Inside::Named(*inside..*end, values),
        Fields::Listed {
            inside,
            values,
            end,
        } => Inside::Listed(*inside..*end, values),
    }
}

/// Whether a step means this value. A template can have a `size` and a `@size`.
fn is_at(value: &NamedValue<'_>, step: &Step) -> bool {
    match step {
        Step::Name(name) => !value.is_property && value.name == name,
        Step::Property(name) => value.is_property && value.name == name,
        Step::Number(_) => false,
    }
}

fn step<'v, 't>(
    inside: Inside<'v, 't>,
    step: &'v Step,
    count: usize,
) -> Result<Place<'v, 't>, EditError> {
    let found = match (&inside, step) {
        // The last one counts for Bevy.
        (Inside::Named(_, values), Step::Name(_) | Step::Property(_)) => {
            let value = values.iter().rfind(|value| is_at(value, step));
            value.map(|value| &value.value)
        }
        (Inside::Listed(_, values), Step::Number(number)) => {
            values.get(*number).map(|value| &value.value)
        }
        (Inside::None { .. }, _) => None,
        _ => return Err(EditError::WrongStep(count)),
    };
    Ok(found.map_or(Place::Missing(inside, step), Place::Value))
}

/// Moves the lines of a new value to the line on which it will stand.
pub(super) fn fit(value: &str, text: &str, at: usize, style: Style<'_>) -> String {
    let before = text.get(..at).unwrap_or_default();
    let indent = line_indent(before).unwrap_or(style.indent);
    reindent(value, &common_indent(value), indent, style.newline)
}

/// Adds a value that is not there yet, or nothing when it has no place there.
fn add(
    text: &str,
    inside: &Inside<'_, '_>,
    step: &Step,
    value: &str,
    style: Style<'_>,
) -> Option<String> {
    let written = |value: &str| match step {
        Step::Name(name) => format!("{name}: {value}"),
        Step::Property(name) => format!("@{name}: {value}"),
        Step::Number(_) => value.to_owned(),
    };
    let (brackets, count, last) = match inside {
        Inside::None { end } => {
            let (head, tail) = text.split_at_checked(*end)?;
            let value = written(&fit(value, text, *end, style));
            return match step {
                Step::Name(_) | Step::Property(_) => Some(format!("{head} {{ {value} }}{tail}")),
                Step::Number(0) => Some(format!("{head}({value}){tail}")),
                Step::Number(_) => None,
            };
        }
        Inside::Named(brackets, values) => {
            let last = values.last();
            let last = last.map(|last| (last.start, end_of(&last.value), last.comma));
            (brackets, values.len(), last)
        }
        Inside::Listed(brackets, values) => {
            let last = values.last().map(|last| (&last.value, last.comma));
            let last = last.map(|(value, comma)| (value.start, end_of(value), comma));
            (brackets, values.len(), last)
        }
    };
    if matches!(step, Step::Number(number) if *number != count) {
        return None;
    }
    let Some(last) = last else {
        return add_first(text, brackets, step, &written, value, style);
    };
    let (start, end, comma) = last;
    let mut new = text.to_owned();
    let behind = comma.unwrap_or(end).saturating_add(1);
    if comma.is_none() {
        new.insert(end, ',');
    }
    let place = behind_comment(&new, behind);
    let is_first_in_line = text.get(brackets.start..start)?.contains('\n');
    let value = written(&fit(value, text, start, style));
    let comma = if comma.is_some() { "," } else { "" };
    let value = if is_first_in_line || place > behind {
        let line = text.get(..start).and_then(line_indent);
        let indent = line.unwrap_or(style.indent);
        format!("{}{indent}{value}{comma}", style.newline)
    } else {
        format!(" {value}{comma}")
    };
    new.insert_str(place, &value);
    Some(new)
}

/// Adds a value between two brackets that hold only space and comments.
fn add_first(
    text: &str,
    brackets: &Range<usize>,
    step: &Step,
    written: &impl Fn(&str) -> String,
    value: &str,
    style: Style<'_>,
) -> Option<String> {
    let (head, tail) = text.split_at_checked(brackets.end)?;
    let between = head.get(brackets.start..)?;
    if between.contains(['\n', '/']) {
        let newline = style.newline;
        let outer = line_indent(head).unwrap_or(style.indent);
        let indent = format!("{outer}{}", style.unit);
        let value = reindent(value, &common_indent(value), &indent, newline);
        let value = written(&value);
        let head = head.trim_end_matches([' ', '\t', '\r', '\n']);
        return Some(format!(
            "{head}{newline}{indent}{value},{newline}{outer}{tail}"
        ));
    }
    let head = head.trim_end_matches([' ', '\t']);
    let value = written(&fit(value, text, brackets.start, style));
    Some(match step {
        Step::Name(_) | Step::Property(_) => format!("{head} {value} {tail}"),
        Step::Number(_) => format!("{head}{value}{tail}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const STYLE: Style<'_> = Style {
        newline: "\n",
        indent: "    ",
        unit: "    ",
    };

    fn steps(path: &str) -> Vec<Step> {
        let path: super::super::FieldPath = path.parse().unwrap();
        path.steps().to_vec()
    }

    fn set_at(text: &str, path: &str, value: &str) -> Result<String, EditError> {
        set(text, &steps(path), value, STYLE)
    }

    #[test]
    fn only_the_value_changes() {
        for (text, path, value, new) in [
            ("A { x : 0x10 , y: 2 }", "x", "3", "A { x : 3 , y: 2 }"),
            ("A(1, B { c: 2 })", "1.c", "-1.5", "A(1, B { c: -1.5 })"),
            ("A { x: 1, x: 2 }", "x", "3", "A { x: 1, x: 3 }"),
            ("@v::A{@x:1}", "@x", "2", "@v::A{@x:2}"),
            ("A((1, 2))", "0.1", " 3 // three", "A((1, 3))"),
            ("A{x:1}", "x", "::b::C", "A{x: ::b::C}"),
        ] {
            assert_eq!(set_at(text, path, value).unwrap(), new, "{text}");
        }
    }

    #[test]
    fn a_missing_value_joins_the_others_in_their_style() {
        for (text, path, new) in [
            ("A", "x", "A { x: 1 }"),
            ("A", "0", "A(1)"),
            ("A {}", "x", "A { x: 1 }"),
            ("A()", "0", "A(1)"),
            ("A { y: 2 }", "x", "A { y: 2, x: 1 }"),
            ("A { y: 2, }", "x", "A { y: 2, x: 1, }"),
            ("A(2)", "1", "A(2, 1)"),
            (
                "A {\n  y: 2 // two\n}",
                "x",
                "A {\n  y: 2, // two\n  x: 1\n}",
            ),
            (
                "A {\n  y: 2, // two\n}",
                "x",
                "A {\n  y: 2, // two\n  x: 1,\n}",
            ),
            ("A {\n    }", "x", "A {\n        x: 1,\n    }"),
            ("A { b: B }", "b.x", "A { b: B { x: 1 } }"),
        ] {
            assert_eq!(set_at(text, path, "1").unwrap(), new, "{text}");
        }
    }

    #[test]
    fn a_value_with_lines_stands_where_its_field_does() {
        assert_eq!(
            set_at("A {\n        x: 1\n    }", "x", "B {\n    c: 1\n}").unwrap(),
            "A {\n        x: B {\n            c: 1\n        }\n    }"
        );
    }

    #[test]
    fn a_wrong_way_says_how_far_it_was_right() {
        use EditError::{NoValues, ValueNotWritten, WrongStep};
        for (text, path, error) in [
            ("A { b: B { c: 1 } }", "b.d.e", ValueNotWritten(1)),
            ("A { b: B { c: 1 } }", "b.c.e", WrongStep(2)),
            ("A { b: 1 }", "0", WrongStep(0)),
            ("A(1)", "3", ValueNotWritten(0)),
            ("A(1)", "x", WrongStep(0)),
            ("#A", "x", NoValues),
        ] {
            assert_eq!(set_at(text, path, "1"), Err(error), "{text} {path}");
        }
        assert!(matches!(
            set_at("A(1)", "0", "1, 2"),
            Err(EditError::Text(_))
        ));
        assert!(matches!(set_at("A(1)", "0", "}"), Err(EditError::Text(_))));
    }

    #[test]
    fn a_value_goes_with_its_comma_and_its_comment() {
        for (text, path, new) in [
            ("A { x: 1, y: 2 }", "x", "A { y: 2 }"),
            ("A { x: 1, y: 2 }", "y", "A { x: 1 }"),
            ("A { x: 1, y: 2, }", "y", "A { x: 1, }"),
            ("A { x: 1 }", "x", "A { }"),
            ("A(1, 2)", "1", "A(1)"),
            (
                "A {\n  x: 1, // one\n  // two\n  y: 2\n}",
                "x",
                "A {\n  // two\n  y: 2\n}",
            ),
            (
                "A {\n  x: 1, // one\n  y: 2 // two\n}",
                "y",
                "A {\n  x: 1 // one\n}",
            ),
            ("A { // a\n x: 1, y: 2 }", "x", "A { // a\n y: 2 }"),
            ("A { // a\n x: 1 }", "x", "A { // a\n }"),
        ] {
            assert_eq!(clear(text, &steps(path), "\n").unwrap(), new, "{text}");
        }
        assert_eq!(
            clear("A(1, 2)", &steps("0"), "\n"),
            Err(EditError::NotTheLast)
        );
        assert_eq!(
            clear("A { x: 1 }", &steps("y"), "\n"),
            Err(EditError::ValueNotWritten(0))
        );
    }
}
