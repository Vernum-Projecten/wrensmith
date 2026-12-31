// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Takes a setting out of a file. The comments around it belong to the person, so they stay in their place.

use std::ops::Range;

use toml_edit::{Document, DocumentMut, Item, Value};

/// Takes out what stands at this path, or does nothing when nothing is there.
///
/// # Errors
///
/// Returns the name of a part that holds no other settings.
pub(super) fn take_out(document: &mut DocumentMut, path: &[&str]) -> Result<(), String> {
    let text = document.to_string();
    // `toml_edit` keeps a comment with the setting below it, and `remove` takes both away.
    let kept = Document::parse(text.as_str())
        .ok()
        .and_then(|read| {
            let (start, value) = find(read.as_item(), path)?;
            let mut comments = Vec::new();
            comments_in(value, &text, &mut comments);
            without(&text, start..value.span()?.end, &comments)
        })
        .and_then(|kept| kept.parse().ok());
    match kept {
        Some(kept) => *document = kept,
        None => remove(document.as_item_mut(), path)?,
    }
    Ok(())
}

/// Returns where a setting begins that has lines of its own, and its value.
fn find<'a>(item: &'a Item, path: &[&str]) -> Option<(usize, &'a Value)> {
    let (first, rest) = path.split_first()?;
    let (key, item) = item.as_table()?.get_key_value(first)?;
    if rest.is_empty() {
        Some((key.span()?.start, item.as_value()?))
    } else {
        find(item, rest)
    }
}

/// Collects the comments between the parts of a list that has several lines.
fn comments_in(value: &Value, text: &str, found: &mut Vec<String>) {
    let (Some(list), Some(place)) = (value.as_array(), value.span()) else {
        return;
    };
    let mut from = place.start;
    let ends = list.iter().filter_map(|part| Some((part, part.span()?)));
    let ends = ends.map(|(part, place)| (Some(part), place));
    for (part, place) in ends.chain([(None, place.end..place.end)]) {
        let between = text.get(from..place.start).unwrap_or_default();
        let comments = between
            .lines()
            .filter_map(|line| line.find('#').and_then(|at| line.get(at..)));
        found.extend(comments.map(ToOwned::to_owned));
        if let Some(part) = part {
            comments_in(part, text, found);
        }
        from = place.end;
    }
}

/// Returns the text without a setting, and with these comments in its place. What stands behind it in its last line gets the line for itself.
fn without(text: &str, place: Range<usize>, comments: &[String]) -> Option<String> {
    let (before, after) = (text.get(..place.start)?, text.get(place.end..)?);
    let before = before.get(..before.rfind('\n').map_or(0, |end| end + 1))?;
    let after = after.trim_start_matches([' ', '\t']);
    let after = after
        .strip_prefix("\r\n")
        .or_else(|| after.strip_prefix('\n'))
        .unwrap_or(after);
    let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let comments = comments.iter().flat_map(|comment| [comment, end]);
    let comments: String = comments.collect();
    Some(format!("{before}{comments}{after}"))
}

fn remove(item: &mut Item, path: &[&str]) -> Result<(), String> {
    let Some((first, rest)) = path.split_first() else {
        return Ok(());
    };
    let Some(table) = item.as_table_like_mut() else {
        return Err((*first).to_owned());
    };
    if rest.is_empty() {
        table.remove(first);
        return Ok(());
    }
    match table.get_mut(first) {
        None => Ok(()),
        Some(inner) if inner.is_table_like() => remove(inner, rest),
        Some(_) => Err((*first).to_owned()),
    }
}
