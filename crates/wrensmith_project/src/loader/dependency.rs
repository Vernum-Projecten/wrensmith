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
    if let Some(known) = dependencies.get_mut(CRATE) {
        let table = known.as_table_like();
        let git = table.and_then(|table| table.get("git")?.as_str());
        let is_ours = git == Some(REPOSITORY);
        let is_same = table.is_some_and(|table| is_from(table, source));
        if !is_ours || is_same {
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
    Ok(Some(write(style, &document)))
}

/// Returns the new text, or nothing when the crate is not there.
pub(super) fn remove(old: &str) -> Result<Option<String>, FileProblemKind> {
    let (mut document, style) = parse(old)?;
    let dependencies = document.get_mut("dependencies");
    let dependencies = dependencies.and_then(Item::as_table_like_mut);
    let removed = dependencies.and_then(|dependencies| dependencies.remove(CRATE));
    Ok(removed.map(|_| write(style, &document)))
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

fn write(style: Text, document: &toml_edit::DocumentMut) -> String {
    String::from_utf8(style.write(document)).unwrap_or_default()
}
