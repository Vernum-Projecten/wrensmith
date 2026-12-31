// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The line in the `Cargo.toml` of a game.

use toml_edit::{InlineTable, Item, Table, TableLike, Value};

use super::{CRATE, LoaderSource, REPOSITORY};
use crate::document::text::{self, Text};
use crate::look::read::FileProblemKind;

/// What stands above the line, so that a person knows what it is.
const COMMENT: &str = "# Reads the scenes in `assets/`, until Bevy can do that itself.\n";

impl LoaderSource {
    /// Returns what stands behind the name of the crate.
    pub(crate) fn value(&self) -> Value {
        let mut table = InlineTable::new();
        match self {
            Self::Release(version) => {
                table.insert("git", REPOSITORY.into());
                table.insert("tag", format!("v{version}").into());
            }
            Self::Newest => drop(table.insert("git", REPOSITORY.into())),
            Self::Folder(folder) => {
                let folder = crate::readable(folder).to_string_lossy().into_owned();
                table.insert("path", folder.into());
            }
        }
        table.fmt();
        Value::InlineTable(table)
    }
}

/// Returns the new text, or nothing when the crate is there already.
///
/// One from our repository gets the version of this Wrensmith. Any other is the choice of the person.
pub(super) fn add(old: &str, source: &LoaderSource) -> Result<Option<String>, FileProblemKind> {
    let (mut document, style) = parse(old)?;
    let dependencies = document.entry("dependencies");
    let dependencies = dependencies.or_insert_with(|| Item::Table(Table::new()));
    let Some(dependencies) = dependencies.as_table_like_mut() else {
        return Err(no_table());
    };
    let key = key_in(dependencies).unwrap_or_else(|| CRATE.to_owned());
    if let Some(known) = dependencies.get_mut(&key) {
        let table = known.as_table_like();
        let git = table.and_then(|table| table.get("git")?.as_str());
        let is_ours = git == Some(REPOSITORY);
        let is_same = table.is_some_and(|table| is_from(table, source));
        // One with another name in the code is the choice of the person too.
        if !is_ours || is_same || key != CRATE {
            return Ok(None);
        }
        *known = Item::Value(source.value());
    } else {
        dependencies.insert(CRATE, Item::Value(source.value()));
        if let Some(mut key) = dependencies.key_mut(CRATE)
            // A table within one line has no place for a comment.
            && document_takes_comments(old)
        {
            key.leaf_decor_mut().set_prefix(COMMENT);
        }
    }
    Ok(Some(write(style, &document, old)))
}

/// Returns the new text, or nothing when the crate is not there.
pub(super) fn remove(old: &str) -> Result<Option<String>, FileProblemKind> {
    let (mut document, style) = parse(old)?;
    let dependencies = document.get_mut("dependencies");
    let dependencies = dependencies.and_then(Item::as_table_like_mut);
    let Some(dependencies) = dependencies else {
        return Ok(None);
    };
    let key = key_in(dependencies);
    if key.and_then(|key| dependencies.remove(&key)).is_none() {
        return Ok(None);
    }
    let is_empty = dependencies.is_empty();
    if is_empty {
        document.remove("dependencies");
    } else if let Some(table) = document
        .get_mut("dependencies")
        .and_then(Item::as_table_mut)
        && table.iter().all(|(_, entry)| entry.is_table())
    {
        // Tables such as `[dependencies.bevy]` need no line for the one around them.
        table.set_implicit(true);
    }
    Ok(Some(write(style, &document, old)))
}

/// Returns the name of the library in the code of a game.
pub(super) fn name_in_code(text: &str) -> String {
    let document = parse(text).ok().map(|(document, _)| document);
    let dependencies = document.as_ref().and_then(|document| {
        let dependencies = document.get("dependencies")?;
        key_in(dependencies.as_table_like()?)
    });
    dependencies.map_or_else(|| CRATE.to_owned(), |key| key.replace('-', "_"))
}

/// Finds the entry of the library, which can have another name with `package`.
fn key_in(dependencies: &dyn TableLike) -> Option<String> {
    let mut entries = dependencies.iter();
    let found = entries.find(|(key, entry)| {
        let package = entry.as_table_like().and_then(|table| table.get("package"));
        package.and_then(Item::as_str).unwrap_or(*key) == CRATE
    });
    found.map(|(key, _)| key.to_owned())
}

/// Whether an entry is from the same place, with the same version.
fn is_from(table: &dyn TableLike, source: &LoaderSource) -> bool {
    let tag = table.get("tag").and_then(Item::as_str);
    match source {
        LoaderSource::Release(version) => tag == Some(&format!("v{version}")),
        LoaderSource::Newest => ["tag", "rev", "branch"]
            .iter()
            .all(|key| !table.contains_key(key)),
        LoaderSource::Folder(_) => false,
    }
}

fn document_takes_comments(text: &str) -> bool {
    !text.lines().any(|line| {
        let line = line.trim_start();
        line.strip_prefix("dependencies")
            .is_some_and(|rest| rest.trim_start().starts_with('='))
    })
}

fn parse(old: &str) -> Result<(toml_edit::DocumentMut, Text), FileProblemKind> {
    text::parse(old.as_bytes()).map_err(|reason| match reason {
        crate::BrokenReason::Syntax { line, message } => FileProblemKind::Syntax {
            line,
            message: message.into(),
        },
        _ => FileProblemKind::NotText,
    })
}

fn no_table() -> FileProblemKind {
    FileProblemKind::Syntax {
        line: 1,
        message: "`dependencies` is no table".to_owned().into(),
    }
}

fn write(style: Text, document: &toml_edit::DocumentMut, old: &str) -> String {
    let mut new = String::from_utf8(style.write(document)).unwrap_or_default();
    // The writer ends the last line, also when the person did not.
    if !old.ends_with('\n') {
        new.truncate(new.trim_end_matches(['\r', '\n']).len());
    }
    new
}
