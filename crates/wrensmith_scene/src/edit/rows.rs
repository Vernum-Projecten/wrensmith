// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Changing the rows of a list of values (ADR 0062). The other rows keep their text.

use wrensmith_bsn::{Fields, Limits, ListedValue, ValueKind, read_part, read_value};

use super::error::{EditError, Step};
use super::fields::{Place, Span, Style, behind_comment, cut, end_of, find, fit, set};
use crate::command::RowChange;
use crate::text::{glue, line_indent};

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
        Some(rows),
        ValueKind::Type {
            fields: Fields::Listed { inside, .. },
            ..
        },
    ) = (list.rows(), &list.kind)
    else {
        return Err(EditError::NotAList);
    };
    let inside = *inside;
    let count = rows.len();
    let is_there = |row: usize| (row < count).then_some(()).ok_or(EditError::NoRow(row));
    let new = match change {
        RowChange::Add { at, value } if *at == count => {
            let end = [steps, &[Step::Number(count)]].concat();
            return set(text, &end, value, style);
        }
        RowChange::Add { at, value } => {
            is_there(*at)?;
            add_before(text, inside, rows, *at, value, style)?
        }
        RowChange::Remove { at } => {
            is_there(*at)?;
            let spans = rows.iter().map(|row| Span {
                start: row.value.start,
                end: end_of(&row.value),
                comma: row.comma,
            });
            let spans: Vec<Span> = spans.collect();
            let cut = cut(text, &spans, *at, style.newline).ok_or(EditError::NoRow(*at))?;
            // The space behind the first comma would stay behind the bracket.
            let is_first = rows
                .first()
                .is_some_and(|row| *at == 0 && row.value.start == inside);
            match cut.split_at_checked(inside) {
                Some((head, tail)) if is_first => format!("{head}{}", tail.trim_start_matches(' ')),
                _ => cut,
            }
        }
        RowChange::Move { from, to } => {
            is_there(*from)?;
            is_there(*to)?;
            let moved = move_row(text, inside, rows, (*from, *to), style.newline);
            moved.ok_or(EditError::NoRow(*from))?
        }
    };
    read_part(&new, Limits::default())?;
    Ok(new)
}

/// Adds a row before another one. The comments above that one stay with it.
fn add_before(
    text: &str,
    inside: usize,
    rows: &[ListedValue<'_>],
    at: usize,
    value: &str,
    style: Style<'_>,
) -> Result<String, EditError> {
    let value = read_value(value, Limits::default())?.text;
    let next = rows.get(at).ok_or(EditError::NoRow(at))?.value.start;
    let comma = at.checked_sub(1).and_then(|at| rows.get(at)?.comma);
    let place = behind_comment(text, comma.map_or(inside, |comma| comma.saturating_add(1)));
    let value = fit(value, text, next, style);
    let between = text.get(place..next).unwrap_or_default();
    let new = if between.contains('\n') {
        let line = text.get(..next).and_then(line_indent);
        format!("{}{}{value},", style.newline, line.unwrap_or(style.indent))
    } else if at == 0 {
        format!("{value}, ")
    } else {
        format!(" {value},")
    };
    let (head, tail) = text.split_at_checked(place).ok_or(EditError::NoRow(at))?;
    Ok(glue(head, &new, style.newline) + tail)
}

/// Puts a row at another place, with the comments above it and behind it. The space and the commas stay where they are.
fn move_row(
    text: &str,
    inside: usize,
    rows: &[ListedValue<'_>],
    (from, to): (usize, usize),
    newline: &str,
) -> Option<String> {
    let start = behind_comment(text, inside);
    let (mut places, mut moving, mut at) = (Vec::new(), Vec::new(), start);
    for row in rows {
        let before = text.get(at..row.value.start)?;
        let space = before.len().checked_sub(before.trim_start().len())?;
        let (space, _) = before.split_at_checked(space)?;
        let end = row.comma.unwrap_or_else(|| end_of(&row.value));
        let own = text.get(at.checked_add(space.len())?..end)?.trim_end();
        let behind = row.comma.map_or(end, |comma| comma.saturating_add(1));
        at = behind_comment(text, behind);
        places.push((space, row.comma.map_or("", |_| ",")));
        moving.push((own, text.get(behind..at)?));
    }
    let row = moving.remove(from);
    moving.insert(to, row);
    let mut new = text.get(..start)?.to_owned();
    for ((space, comma), (own, comment)) in places.into_iter().zip(moving) {
        new = glue(&new, &format!("{space}{own}"), newline);
        new = glue(&new, comma, newline) + comment;
    }
    Some(glue(&new, text.get(at..)?, newline))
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
    fn a_row_goes_with_its_comment() {
        for (at, new) in [(0, "List(2, 3)"), (1, "List(1, 3)"), (2, "List(1, 2)")] {
            let new = format!("W {{ a: {new} }}");
            let what = RowChange::Remove { at };
            assert_eq!(changed("W { a: List(1, 2, 3) }", &what).unwrap(), new);
        }
        let new = changed(LINES, &RowChange::Remove { at: 1 }).unwrap();
        assert_eq!(new, LINES.replace("    2,\n", ""));
        let new = changed("W { a: List(1) }", &RowChange::Remove { at: 0 }).unwrap();
        assert_eq!(new, "W { a: List() }");
    }

    #[test]
    fn a_row_moves_with_its_comments() {
        for (from, to, new) in [
            (0, 2, "List(2, 3, 1)"),
            (2, 0, "List(3, 1, 2)"),
            (1, 1, "List(1, 2, 3)"),
        ] {
            let new = format!("W {{ a: {new} }}");
            let what = RowChange::Move { from, to };
            assert_eq!(changed("W { a: List(1, 2, 3) }", &what).unwrap(), new);
        }
        let new = changed(LINES, &RowChange::Move { from: 0, to: 2 }).unwrap();
        assert_eq!(
            new,
            "W {\n  a: List( // all\n    2,\n    3, // last\n    // one\n    1 // first\n  ),\n}"
        );
        let back = changed(&new, &RowChange::Move { from: 2, to: 0 }).unwrap();
        assert_eq!(back, LINES);
        // A line comment swallows no bracket.
        let what = RowChange::Move { from: 0, to: 1 };
        let new = changed("W { a: List(1, // one\n 2) }", &what).unwrap();
        assert_eq!(new, "W { a: List(2,\n 1 // one\n) }");
    }

    #[test]
    fn what_is_no_list_or_has_no_such_row_is_refused() {
        let gone = RowChange::Remove { at: 1 };
        let moved = RowChange::Move { from: 0, to: 1 };
        for (text, what, error) in [
            ("W { a: B(1, 2) }", add(0), EditError::NotAList),
            ("W { a: (1, 2) }", add(0), EditError::NotAList),
            ("W { a: 1 }", add(0), EditError::NotAList),
            ("W { b: 1 }", add(0), EditError::ValueNotWritten(0)),
            ("W { a: List(1) }", add(2), EditError::NoRow(2)),
            ("W { a: List(1) }", gone, EditError::NoRow(1)),
            ("W { a: List(1) }", moved, EditError::NoRow(1)),
        ] {
            assert_eq!(changed(text, &what), Err(error), "{text}");
        }
        let two = RowChange::Add {
            at: 0,
            value: "1, 2".to_owned(),
        };
        let refused = changed("W { a: List(1) }", &two);
        assert!(matches!(refused, Err(EditError::Text(_))));
    }
}
