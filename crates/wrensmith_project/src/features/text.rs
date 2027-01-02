// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Puts features into the text of a `Cargo.toml`.
//!
//! TOML says where each value stands, and only the letters of the change are written there. So every other byte stays:
//! comments, spaces and the ends of lines.

use std::ops::Range;

use semver::Version;
use toml_edit::{Array, Document, Item, TableLike, Value};

use crate::loader::dependency::{LoaderLine, key_of, loader_line, problem_of};
use crate::loader::{CRATE, LoaderSource};
use crate::look::read::FileProblemKind;

/// The features of a crate in a text, or why the app does not change them.
#[derive(Debug, PartialEq)]
pub(super) enum Put {
    Text(String),
    /// Every feature is there already.
    IsThere,
    /// The crate does not stand under `[dependencies]`.
    NoCrate,
    /// The person wrote the line in a way that only they can change.
    OwnLine,
    /// The library of the game is this older one, and does not have the feature.
    OlderLibrary(Version),
}

/// The features of Bevy 0.20.1 for files that come with others, and what brings them. Nearly every game has `default`.
pub(super) const BROUGHT: [(&str, &[&str]); 9] = [
    ("bevy_gltf", &["3d", "3d_bevy_render", "default"]),
    ("bevy_text", &WITH_EVERYTHING),
    ("flac", &["audio-all-formats"]),
    ("hdr", &WITH_EVERYTHING),
    ("ktx2", &["3d", "3d_api", "3d_bevy_render", "default"]),
    ("mp3", &["audio-all-formats"]),
    ("png", &WITH_EVERYTHING),
    ("vorbis", &["audio", "audio-all-formats", "default"]),
    ("wav", &["audio-all-formats"]),
];

const WITH_EVERYTHING: [&str; 11] = [
    "2d",
    "2d_api",
    "2d_bevy_render",
    "3d",
    "3d_api",
    "3d_bevy_render",
    "common_api",
    "default",
    "ui",
    "ui_api",
    "ui_bevy_render",
];

/// Whether a game has a feature. With `workspace = true`, the line of the workspace counts too.
fn has(text: &str, workspace: &str, of: &str, feature: &str) -> Result<bool, FileProblemKind> {
    let (document, workspace) = (parse(text)?, parse(workspace)?);
    let Some((key, entry)) = entry_of(&document, of) else {
        return Ok(false);
    };
    let value = |entry: &Item, name: &str| entry.as_table_like()?.get(name)?.as_bool();
    let shared = workspace.get("workspace");
    let shared = shared.and_then(|it| it.as_table_like()?.get("dependencies"));
    let shared = shared.and_then(|it| it.as_table_like()?.get(&key));
    let shared = shared.filter(|_| value(entry, "workspace") == Some(true));
    let brought = BROUGHT.iter();
    let mut brought = brought.filter(|(known, _)| of == "bevy" && *known == feature);
    let brought = brought.next().map_or(&[][..], |(_, by)| by);
    let is_it = |known: &str| known == feature || brought.contains(&known);
    let named = [Some(entry), shared].into_iter().flatten();
    let mut named = named.filter_map(features_of).flatten();
    let is_named = named.any(|known| known.as_str().is_some_and(is_it));
    let has_default = value(shared.unwrap_or(entry), "default-features") != Some(false);
    Ok(is_named || (has_default && is_it("default")))
}

/// Puts features behind the others.
pub(super) fn put_in(
    text: &str,
    workspace: &str,
    of: &str,
    features: &[&str],
    source: &LoaderSource,
) -> Result<Put, FileProblemKind> {
    let mut missing = Vec::new();
    for feature in features {
        if !has(text, workspace, of, feature)? && !missing.contains(feature) {
            missing.push(feature);
        }
    }
    let document = parse(text)?;
    let Some((key, entry)) = entry_of(&document, of) else {
        return Ok(Put::NoCrate);
    };
    if missing.is_empty() {
        return Ok(Put::IsThere);
    }
    let mut now = text.to_owned();
    if of == CRATE {
        match loader_line(&key, entry, source) {
            LoaderLine::OfThis => {}
            LoaderLine::Older(version) => return Ok(Put::OlderLibrary(version)),
            LoaderLine::Own => return Ok(Put::OwnLine),
        }
    }
    for feature in missing {
        match put_one(&now, of, feature)? {
            Some(text) => now = text,
            None => return Ok(Put::OwnLine),
        }
    }
    Ok(Put::Text(now))
}

/// Returns the text with one more feature, or nothing for an entry that Cargo does not take either.
fn put_one(text: &str, of: &str, feature: &str) -> Result<Option<String>, FileProblemKind> {
    let document = parse(text)?;
    let edits = entry_of(&document, of).and_then(|(_, entry)| edits_for(text, entry, feature));
    Ok(edits.map(|edits| apply(text, edits)))
}

/// A piece of the text, and what comes in its place.
type Edit = (Range<usize>, String);

fn edits_for(text: &str, entry: &Item, feature: &str) -> Option<Vec<Edit>> {
    if let Some(Value::String(version)) = entry.as_value() {
        let at = version.span()?;
        let old = text.get(at.clone())?;
        let new = format!("{{ version = {old}, features = [\"{feature}\"] }}");
        return Some(vec![(at, new)]);
    }
    let table = entry.as_table_like()?;
    if let Some(known) = table.get("features") {
        return behind_others(text, known.as_array()?, feature);
    }
    let last = last_value(table)?;
    let new = format!("features = [\"{feature}\"]");
    if let Some(Value::InlineTable(table)) = entry.as_value() {
        return (!table.is_dotted()).then(|| vec![(last.end..last.end, format!(", {new}"))]);
    }
    let (at, ending) = line_end(text, last.end);
    // `bevy.version = "0.20.1"` has the name of the crate in each line.
    let line = text.get(line_start(text, last.start)..last.start)?;
    let name = if entry.as_table()?.is_dotted() {
        format!("{}.", line.rsplit_once('.')?.0)
    } else {
        indent_of(line).to_owned()
    };
    Some(vec![(at..at, format!("{ending}{name}{new}"))])
}

/// Puts a feature behind the last one, in a line of its own when that has one.
fn behind_others(text: &str, all: &Array, feature: &str) -> Option<Vec<Edit>> {
    let whole = all.span()?;
    let new = format!("\"{feature}\"");
    let Some(last) = all.iter().last().and_then(Value::span) else {
        let at = whole.start.saturating_add(1);
        return Some(vec![(at..at, new)]);
    };
    let comma = comma_behind(text, last.end..whole.end);
    let behind = comma.map_or(last.end, |comma| comma.saturating_add(1));
    let mut edits = Vec::new();
    if comma.is_none() {
        edits.push((last.end..last.end, ",".to_owned()));
    }
    let end = if comma.is_some() { "," } else { "" };
    let before = text.get(line_start(text, last.start)..last.start)?;
    if before.trim().is_empty() {
        // A comment in that line belongs to the last one, so it stays there.
        let (line, ending) = line_end(text, behind);
        let at = if line < whole.end { line } else { behind };
        edits.push((at..at, format!("{ending}{before}{new}{end}")));
    } else {
        edits.push((behind..behind, format!(" {new}{end}")));
    }
    Some(edits)
}

fn parse(text: &str) -> Result<Document<&str>, FileProblemKind> {
    Document::parse(text).map_err(|error| problem_of(text, &error))
}

fn entry_of<'d>(document: &'d Document<&str>, of: &str) -> Option<(String, &'d Item)> {
    let dependencies = document.get("dependencies")?.as_table_like()?;
    let key = key_of(dependencies, of)?;
    let entry = dependencies.get(&key)?;
    Some((key, entry))
}

fn features_of(entry: &Item) -> Option<&Array> {
    entry.as_table_like()?.get("features")?.as_array()
}

/// Returns where the last value of an entry stands.
fn last_value(table: &dyn TableLike) -> Option<Range<usize>> {
    let values = table.iter().filter_map(|(_, item)| item.as_value()?.span());
    values.max_by_key(|at| at.end)
}

/// Finds a comma, and passes over the comments before it.
fn comma_behind(text: &str, within: Range<usize>) -> Option<usize> {
    let mut is_comment = false;
    for (at, letter) in text.get(within.clone())?.char_indices() {
        match letter {
            '\n' => is_comment = false,
            '#' => is_comment = true,
            ',' if !is_comment => return Some(within.start.saturating_add(at)),
            _ => {}
        }
    }
    None
}

fn line_start(text: &str, at: usize) -> usize {
    let before = text.get(..at).unwrap_or_default();
    before.rfind('\n').map_or(0, |end| end.saturating_add(1))
}

/// Returns where the line ends that this is in, and how it ends. The last line ends as the first one does.
fn line_end(text: &str, at: usize) -> (usize, &'static str) {
    let rest = text.get(at..).unwrap_or_default();
    let (end, line) = match rest.find('\n') {
        Some(end) => (at.saturating_add(end), rest.get(..end)),
        None => (text.len(), text.split('\n').next()),
    };
    if line.is_some_and(|line| line.ends_with('\r')) {
        let end = if rest.contains('\n') {
            end.saturating_sub(1)
        } else {
            end
        };
        (end, "\r\n")
    } else {
        (end, "\n")
    }
}

fn indent_of(line: &str) -> &str {
    let length = line.len().saturating_sub(line.trim_start().len());
    line.get(..length).unwrap_or_default()
}

fn apply(text: &str, mut edits: Vec<Edit>) -> String {
    edits.sort_by_key(|(at, _)| at.start);
    let (mut new, mut from) = (String::with_capacity(text.len()), 0);
    for (at, piece) in edits {
        new.push_str(text.get(from..at.start).unwrap_or_default());
        new.push_str(&piece);
        from = at.end.max(from);
    }
    new.push_str(text.get(from..).unwrap_or_default());
    new
}
