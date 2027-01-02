// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Changing the rows of a list of values (ADR 0062). The other rows keep their text.

use wrensmith_bsn::trivia::ends_in_line_comment;
use wrensmith_bsn::{
    Fields, Limits, ListedValue, NamedValue, Value, ValueKind, read_part, read_value,
};

use super::error::{EditError, Step};
use super::fields::{Place, Style, behind_comment, behind_last, end_of, find, fit, set};
use crate::command::RowChange;
use crate::text::{glue, has_comment, line_indent, split};

/// A row as it stands in the text. The comments above it and behind it belong to it.
struct Row<'t> {
    /// What stands before its comments, also a comment with an empty line behind it. It belongs to the place in the
    /// list, and not to the row.
    space: String,
    /// The comments above it and the value, up to the comma.
    own: String,
    has_comma: bool,
    /// The comments behind it on the same line.
    comment: &'t str,
}

/// Changes the rows of the list at the end of a way.
pub(crate) fn change(
    text: &str,
    steps: &[Step],
    change: &RowChange,

    style: Style<'_>,
) -> Result<String, EditError> {
    let part = read_part(text, Limits::default())?;
    let Place::Value(list) = find(&part, steps)? else {
        return Err(EditError::ValueNotWritten(steps.len().saturating_sub(1)));
    };
    let (
        Some(values),
        ValueKind::Type {
            fields: Fields::Listed { inside, .. },
            ..
        },
    ) = (list.rows(), &list.kind)
    else {
        return Err(EditError::NotAList);
    };
    let count = values.len();
    let is_meant = |at: usize, row: &str| {
        let now = values.get(at).ok_or(EditError::NoRow(at))?;
        let meant = read_value(row, Limits::default())?;
        let is_it = is_same(&now.value, &meant);
        is_it.then_some(()).ok_or(EditError::OtherRow(at))
    };
    let (start, mut rows, end) = parse(text, *inside, values).ok_or(EditError::NotAList)?;
    let mut stays = String::new();
    match change {
        RowChange::Add { at, value } if count == 0 && *at == 0 => {
            let first = [steps, &[Step::Number(0)]].concat();
            return set(text, &first, value, style);
        }
        RowChange::Add { at, value } => {
            let value = read_value(value, Limits::default())?.text;
            let beside = values
                .get(*at)
                .or_else(|| values.last().filter(|_| *at == count));
            let beside = beside.ok_or(EditError::NoRow(*at))?.value.start;
            add(&mut rows, *at, fit(value, text, beside, style), style);
        }
        RowChange::Remove { at, row } => {
            is_meant(*at, row)?;
            stays = remove(&mut rows, *at);
        }
        RowChange::Move { from, to, row } => {
            is_meant(*from, row)?;
            if *to >= count {
                return Err(EditError::NoRow(*to));
            }
            move_row(&mut rows, *from, *to);
        }
    }
    let mut new = text.get(..start).unwrap_or_default().to_owned();
    let mut rows = rows.into_iter().peekable();
    while let Some(row) = rows.next() {
        let own = if row.has_comma {
            &row.own
        } else {
            row.own.trim_end()
        };
        new = glue(&new, &format!("{}{own}", row.space), style.newline);
        // Behind the comma it would belong to the next row, when that one stands on the same line.
        let goes_on = rows.peek().is_some_and(|next| !next.space.contains('\n'));
        let (before, after) = if goes_on && !ends_in_line_comment(row.comment) {
            (row.comment, "")
        } else {
            ("", row.comment)
        };
        new.push_str(before);
        if row.has_comma {
            new = glue(&new, ",", style.newline);
        }
        new.push_str(after);
    }
    let rest = text.get(end..).unwrap_or_default();
    let rest = glue(&stays, rest, style.newline);
    let new = glue(&new, &rest, style.newline);
    read_part(&new, Limits::default())?;
    Ok(new)
}

/// Returns the rows, with the place where the first one begins and the place behind the last one.
fn parse<'t>(
    text: &'t str,
    inside: usize,
    values: &[ListedValue<'_>],
) -> Option<(usize, Vec<Row<'t>>, usize)> {
    let start = behind_comment(text, inside);
    let (mut rows, mut at) = (Vec::new(), start);
    let last = values.len().checked_sub(1);
    for (number, row) in values.iter().enumerate() {
        let before = text.get(at..row.value.start)?;
        let (_, comments) = split(before, false, true);
        let free = before.get(comments..)?;
        let space = comments.checked_add(free.len().checked_sub(free.trim_start().len())?)?;
        let own = at.checked_add(space)?;
        let end = row.comma.unwrap_or_else(|| end_of(&row.value));
        let behind = row.comma.map_or(end, |comma| comma.saturating_add(1));
        let after = if Some(number) == last {
            behind_last(text, behind)
        } else {
            behind_comment(text, behind)
        };
        rows.push(Row {
            space: text.get(at..own)?.to_owned(),
            own: text.get(own..end)?.to_owned(),
            has_comma: row.comma.is_some(),
            comment: text.get(behind..after)?,
        });
        at = after;
    }
    Some((start, rows, at))
}

/// Adds a row to a list that has some.
fn add(rows: &mut Vec<Row<'_>>, at: usize, own: String, style: Style<'_>) {
    let beside = rows.get(at.max(1)).or_else(|| rows.last());
    let between = beside.and_then(|row| line_indent(&row.space)).map_or_else(
        || " ".to_owned(),
        |indent| format!("{}{indent}", style.newline),
    );
    let mut row = Row {
        space: between,
        own,
        has_comma: true,
        comment: "",
    };
    if let Some(next) = rows.get_mut(at) {
        if at == 0 {
            std::mem::swap(&mut row.space, &mut next.space);
        }
    } else if let Some(last) = rows.last_mut() {
        row.has_comma = std::mem::replace(&mut last.has_comma, true);
    }
    rows.insert(at, row);
}

/// Returns the comments that belong to no row and have none behind them any more.
fn remove(rows: &mut Vec<Row<'_>>, at: usize) -> String {
    let mut gone = rows.remove(at);
    let has_free_comment = has_comment(&gone.space);
    if let Some(next) = rows.get_mut(at) {
        if has_comment(&next.space) {
            gone.space.truncate(gone.space.trim_end().len());
            next.space.insert_str(0, &gone.space);
        } else if at == 0 || has_free_comment {
            next.space = gone.space;
        }
        return String::new();
    }
    if let Some(last) = rows.last_mut() {
        last.has_comma = gone.has_comma;
    }
    if has_free_comment {
        gone.space.trim_end().to_owned()
    } else {
        String::new()
    }
}

/// Whether two values mean the same. `1` is `1.0`, and space, comments and the order of names mean nothing.
fn is_same(one: &Value<'_>, other: &Value<'_>) -> bool {
    let all = |one: &[ListedValue<'_>], other: &[ListedValue<'_>]| {
        let mut both = one.iter().zip(other);
        one.len() == other.len() && both.all(|(one, other)| is_same(&one.value, &other.value))
    };
    match (&one.kind, &other.kind) {
        (ValueKind::Int(whole), ValueKind::Float(number))
        | (ValueKind::Float(number), ValueKind::Int(whole)) => {
            whole.to_string().parse() == Ok(*number)
        }
        (
            ValueKind::Type { path, fields },
            ValueKind::Type {
                path: other_path,
                fields: other_fields,
            },
        ) => {
            path.type_path() == other_path.type_path()
                && match (fields, other_fields) {
                    (Fields::None, Fields::None) => true,
                    (Fields::Listed { values, .. }, Fields::Listed { values: other, .. }) => {
                        all(values, other)
                    }
                    (Fields::Named { values, .. }, Fields::Named { values: other, .. }) => {
                        let is_there = |one: &NamedValue<'_>| {
                            let mut same = other.iter();
                            same.any(|it| {
                                it.name == one.name
                                    && it.is_property == one.is_property
                                    && is_same(&one.value, &it.value)
                            })
                        };
                        values.len() == other.len() && values.iter().all(is_there)
                    }
                    _ => false,
                }
        }
        (ValueKind::Tuple { values, .. }, ValueKind::Tuple { values: other, .. }) => {
            all(values, other)
        }
        (
            ValueKind::Range { from, to, with_end },
            ValueKind::Range {
                from: other_from,
                to: other_to,
                with_end: other_end,
            },
        ) => with_end == other_end && is_same(from, other_from) && is_same(to, other_to),
        (one, other) => one == other,
    }
}

/// The space and the commas stay where they are.
fn move_row(rows: &mut Vec<Row<'_>>, from: usize, to: usize) {
    let places: Vec<_> = rows
        .iter()
        .map(|row| (row.space.clone(), row.has_comma))
        .collect();
    let row = rows.remove(from);
    rows.insert(to, row);
    for (row, (space, has_comma)) in rows.iter_mut().zip(places) {
        (row.space, row.has_comma) = (space, has_comma);
    }
}

#[cfg(test)]
mod tests {
    use wrensmith_bsn::LIST;

    use super::*;

    const STYLE: Style<'_> = Style {
        newline: "\n",
        indent: "    ",
        unit: "    ",
    };

    /// Changes the rows of `a`, with `List` in the place of its long name.
    fn changed(text: &str, what: &RowChange) -> Result<String, EditError> {
        let text = text.replace("List", LIST);
        let new = change(&text, &[Step::Name("a".to_owned())], what, STYLE)?;
        Ok(new.replace(LIST, "List"))
    }

    fn add(at: usize) -> RowChange {
        RowChange::Add {
            at,
            value: "9".to_owned(),
        }
    }

    fn remove(at: usize, row: &str) -> RowChange {
        RowChange::Remove {
            at,
            row: row.to_owned(),
        }
    }

    fn moves(from: usize, to: usize, row: &str) -> RowChange {
        RowChange::Move {
            from,
            to,
            row: row.to_owned(),
        }
    }

    const LINES: &str =
        "W {\n  a: List( // all\n    // one\n    1, // first\n    2,\n    3 // last\n  ),\n}";

    #[test]
    fn a_row_is_added_in_the_style_of_the_others() {
        for (at, new) in [
            (0, "W { a: List(9, 1, 2) }"),
            (1, "W { a: List(1, 9, 2) }"),
            (2, "W { a: List(1, 2, 9) }"),
        ] {
            assert_eq!(changed("W { a: List(1, 2) }", &add(at)).unwrap(), new);
        }
        let first = changed("W { a: List() }", &add(0)).unwrap();
        assert_eq!(first, "W { a: List(9) }");
        for (at, before, after) in [
            (0, "// all\n", "// all\n    9,\n"),
            (1, "// first\n", "// first\n    9,\n"),
            (2, "    2,\n", "    2,\n    9,\n"),
            (3, "    3 // last\n", "    3, // last\n    9\n"),
        ] {
            let new = changed(LINES, &add(at)).unwrap();
            assert_eq!(new, LINES.replace(before, after));
        }
    }

    #[test]
    fn a_row_goes_with_its_comments() {
        for (at, row, new) in [
            (0, "1", "List(2, 3)"),
            (1, "2", "List(1, 3)"),
            (2, "3", "List(1, 2)"),
        ] {
            let new = format!("W {{ a: {new} }}");
            assert_eq!(
                changed("W { a: List(1, 2, 3) }", &remove(at, row)).unwrap(),
                new
            );
        }
        for (at, row, before, after) in [
            (0, "1", "    // one\n    1, // first\n", ""),
            (1, "2", "    2,\n", ""),
            (2, "3", "    2,\n    3 // last\n", "    2\n"),
        ] {
            let new = changed(LINES, &remove(at, row)).unwrap();
            assert_eq!(new, LINES.replace(before, after));
        }
        let new = changed("W { a: List(1) }", &remove(0, "1")).unwrap();
        assert_eq!(new, "W { a: List() }");
    }

    #[test]
    fn a_row_moves_with_its_comments() {
        for (from, to, row, new) in [
            (0, 2, "1", "List(2, 3, 1)"),
            (2, 0, "3", "List(3, 1, 2)"),
            (1, 1, "2", "List(1, 2, 3)"),
        ] {
            let new = format!("W {{ a: {new} }}");
            let what = moves(from, to, row);
            assert_eq!(changed("W { a: List(1, 2, 3) }", &what).unwrap(), new);
        }
        let new = changed(LINES, &moves(0, 2, "1")).unwrap();
        assert_eq!(
            new,
            "W {\n  a: List( // all\n    2,\n    3, // last\n    // one\n    1 // first\n  ),\n}"
        );
        assert_eq!(changed(&new, &moves(2, 0, "1")).unwrap(), LINES);
        // A line comment swallows no bracket.
        let new = changed("W { a: List(1, // one\n 2) }", &moves(0, 1, "1")).unwrap();
        assert_eq!(new, "W { a: List(2,\n 1 // one\n) }");
    }

    #[test]
    fn a_comment_on_the_same_line_belongs_to_its_row() {
        let text = "W { a: List(/* a */ 1, 2 /* b */, /* c */ 3 /* d */) }";
        for (what, rows) in [
            (remove(0, "1"), "2 /* b */, /* c */ 3 /* d */"),
            (remove(1, "2"), "/* a */ 1, /* c */ 3 /* d */"),
            (remove(2, "3"), "/* a */ 1, 2 /* b */"),
            (moves(2, 0, "3"), "/* c */ 3 /* d */, /* a */ 1, 2 /* b */"),
            (add(3), "/* a */ 1, 2 /* b */, /* c */ 3 /* d */, 9"),
        ] {
            let new = changed(text, &what).unwrap();
            assert_eq!(new, format!("W {{ a: List({rows}) }}"));
        }
    }

    /// It is a heading, or a row that somebody took out for now.
    #[test]
    fn a_comment_with_an_empty_line_behind_it_stays() {
        let text = "W { a: List(\n  // head\n\n  // one\n  1,\n\n  // old\n\n  2,\n  3,\n) }";
        for (what, before, after) in [
            (remove(0, "1"), "  // one\n  1,\n", ""),
            (remove(1, "2"), "  2,\n", ""),
            (moves(1, 2, "2"), "  2,\n  3,\n", "  3,\n  2,\n"),
            (
                moves(0, 2, "1"),
                "  // one\n  1,\n\n  // old\n\n  2,\n  3,\n",
                "  2,\n\n  // old\n\n  3,\n  // one\n  1,\n",
            ),
        ] {
            let new = changed(text, &what).unwrap();
            let expected = text.replace(before, after);
            let lines = |text: &str| text.replace("\n\n\n", "\n\n");
            assert_eq!(lines(&new), lines(&expected));
        }
        let text = "W { a: List(\n  1,\n\n  // old\n\n  2\n) }";
        let new = changed(text, &remove(1, "2")).unwrap();
        assert_eq!(new, "W { a: List(\n  1\n\n  // old\n) }");
    }

    #[test]
    fn what_is_no_list_or_has_no_such_row_is_refused() {
        for (text, what, error) in [
            ("W { a: B(1, 2) }", add(0), EditError::NotAList),
            ("W { a: (1, 2) }", add(0), EditError::NotAList),
            ("W { a: 1 }", add(0), EditError::NotAList),
            ("W { b: 1 }", add(0), EditError::ValueNotWritten(0)),
            ("W { a: List(1) }", add(2), EditError::NoRow(2)),
            ("W { a: List(1) }", remove(1, "1"), EditError::NoRow(1)),
            ("W { a: List(1) }", moves(0, 1, "1"), EditError::NoRow(1)),
            (
                "W { a: List(1, 2) }",
                remove(1, "1"),
                EditError::OtherRow(1),
            ),
            (
                "W { a: List(1, 2) }",
                moves(0, 1, "2"),
                EditError::OtherRow(0),
            ),
        ] {
            assert_eq!(changed(text, &what), Err(error), "{text}");
        }
        for (row, meant) in [
            ("B( 1, 2, )", "B(1.0,2)"),
            ("B { x: 1, y: \"a\" /* b */ }", "B { y: \"a\", x: 1.0 }"),
            ("1.5..2", "1.5..2.0"),
        ] {
            let text = format!("W {{ a: List({row}) }}");
            assert_eq!(
                changed(&text, &remove(0, meant)).unwrap(),
                "W { a: List() }"
            );
        }
        for (row, other) in [
            ("1", "1.5"),
            ("B(1)", "C(1)"),
            ("B(1)", "B(1, 2)"),
            ("B { x: 1 }", "B { y: 1 }"),
        ] {
            let text = format!("W {{ a: List({row}) }}");
            assert_eq!(
                changed(&text, &remove(0, other)),
                Err(EditError::OtherRow(0))
            );
        }
        // Of two equal rows the number says which one.
        let text = "W { a: List(1, // one\n 1, // two\n 2) }";
        let new = changed(text, &remove(1, "1")).unwrap();
        assert_eq!(new, "W { a: List(1, // one\n 2) }");
        let two = RowChange::Add {
            at: 0,
            value: "1, 2".to_owned(),
        };
        let refused = changed("W { a: List(1) }", &two);
        assert!(matches!(refused, Err(EditError::Text(_))));
    }
}
