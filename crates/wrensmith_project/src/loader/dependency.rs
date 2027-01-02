// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The line in the `Cargo.toml` of a game.

use std::cmp::Ordering;

use semver::{Version, VersionReq};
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
/// One from our repository with the tag of an older version gets that of this Wrensmith, and the rest of the line
/// stays. Any other is the choice of the person.
pub(super) fn add(old: &str, source: &LoaderSource) -> Result<Option<String>, FileProblemKind> {
    let (mut document, style) = parse(old)?;
    let dependencies = document.entry("dependencies");
    let dependencies = dependencies.or_insert_with(|| Item::Table(Table::new()));
    let Some(dependencies) = dependencies.as_table_like_mut() else {
        return Err(no_table());
    };
    let key = key_of(dependencies, CRATE).unwrap_or_else(|| CRATE.to_owned());
    if let Some(known) = dependencies.get_mut(&key) {
        let old = tag_of(&key, known).and_then(version_of);
        let (LoaderSource::Release(new), Some(old)) = (source, old) else {
            return Ok(None);
        };
        let Some(table) = known.as_table_like_mut().filter(|_| old < *new) else {
            return Ok(None);
        };
        put(table, "tag", format!("v{new}"));
        // `cargo add --tag` writes it beside the tag, and Cargo then takes no other version.
        let wanted = table.get("version").and_then(Item::as_str);
        let wanted = wanted.and_then(|wanted| wanted.parse::<VersionReq>().ok());
        if wanted.is_some_and(|wanted| !wanted.matches(new)) {
            put(table, "version", new.to_string());
        }
    } else {
        dependencies.insert(CRATE, Item::Value(source.value()));
        if let Some(mut key) = dependencies.key_mut(CRATE)
            // A table within one line has no place for a comment.
            && document_takes_comments(old)
        {
            key.leaf_decor_mut().set_prefix(COMMENT);
        }
    }
    Ok(Some(write(&style, &document, old)))
}

/// Changes a value of an entry. The space and the comment around it stay.
fn put(table: &mut dyn TableLike, key: &str, new: String) {
    if let Some(Item::Value(known)) = table.get_mut(key) {
        let around = known.decor().clone();
        *known = new.into();
        *known.decor_mut() = around;
    }
}

/// Returns the new text, or nothing when the crate is not there.
pub(super) fn remove(old: &str) -> Result<Option<String>, FileProblemKind> {
    let (mut document, style) = parse(old)?;
    let dependencies = document.get_mut("dependencies");
    let dependencies = dependencies.and_then(Item::as_table_like_mut);
    let Some(dependencies) = dependencies else {
        return Ok(None);
    };
    let key = key_of(dependencies, CRATE);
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
    Ok(Some(write(&style, &document, old)))
}

/// Returns the name of the library in the code of a game.
pub(super) fn name_in_code(text: &str) -> String {
    let document = parse(text).ok().map(|(document, _)| document);
    let dependencies = document.as_ref().and_then(|document| {
        let dependencies = document.get("dependencies")?;
        key_of(dependencies.as_table_like()?, CRATE)
    });
    dependencies.map_or_else(|| CRATE.to_owned(), |key| key.replace('-', "_"))
}

/// Finds the entry of a crate, which can have another name with `package`.
pub(crate) fn key_of(dependencies: &dyn TableLike, name: &str) -> Option<String> {
    let mut entries = dependencies.iter();
    let found = entries.find(|(key, entry)| {
        let package = entry.as_table_like().and_then(|table| table.get("package"));
        package.and_then(Item::as_str).unwrap_or(*key) == name
    });
    found.map(|(key, _)| key.to_owned())
}

/// Returns the version of Wrensmith that the line names, when the person wrote it in no other way.
pub(super) fn version(text: &str) -> Result<Option<Version>, FileProblemKind> {
    let (document, _) = parse(text)?;
    let dependencies = document.get("dependencies").and_then(Item::as_table_like);
    let found = dependencies.and_then(|dependencies| {
        let key = key_of(dependencies, CRATE)?;
        version_of(tag_of(&key, dependencies.get(&key)?)?)
    });
    Ok(found)
}

/// Who decides about the line of the library.
#[derive(Debug, PartialEq)]
pub(crate) enum LoaderLine {
    /// It names the library of this Wrensmith.
    OfThis,
    /// It names this older version.
    Older(Version),
    /// A fork, a branch, a commit, a folder or a newer version is the choice of the person.
    Own,
}

pub(crate) fn loader_line(key: &str, entry: &Item, source: &LoaderSource) -> LoaderLine {
    if let (LoaderSource::Release(new), Some(old)) =
        (source, tag_of(key, entry).and_then(version_of))
    {
        return match old.cmp(new) {
            Ordering::Less => LoaderLine::Older(old),
            Ordering::Equal => LoaderLine::OfThis,
            Ordering::Greater => LoaderLine::Own,
        };
    }
    let whole = source.value();
    let words = ["git", "tag", "branch", "rev", "path"];
    let word =
        |table: &dyn TableLike, name| table.get(name).and_then(Item::as_str).map(str::to_owned);
    let is_same = entry.as_table_like().is_some_and(|entry| {
        let whole = whole.as_inline_table();
        whole.is_some_and(|whole| {
            words
                .iter()
                .all(|name| word(entry, name) == word(whole, name))
        })
    });
    if is_same && key == CRATE {
        LoaderLine::OfThis
    } else {
        LoaderLine::Own
    }
}

/// Returns the tag of an entry from our repository. One with another name in the code is the choice of the person.
fn tag_of<'a>(key: &str, entry: &'a Item) -> Option<&'a str> {
    let table = entry.as_table_like().filter(|_| key == CRATE)?;
    let is_ours = table.get("git")?.as_str() == Some(REPOSITORY);
    table.get("tag")?.as_str().filter(|_| is_ours)
}

/// Returns the version of a tag such as `v0.1.0`.
fn version_of(tag: &str) -> Option<Version> {
    tag.strip_prefix('v')?.parse().ok()
}

fn document_takes_comments(text: &str) -> bool {
    !text.lines().any(|line| {
        let line = line.trim_start();
        line.strip_prefix("dependencies")
            .is_some_and(|rest| rest.trim_start().starts_with('='))
    })
}

pub(crate) fn parse(old: &str) -> Result<(toml_edit::DocumentMut, Text), FileProblemKind> {
    text::parse(old.as_bytes()).map_err(|reason| match reason {
        crate::BrokenReason::Syntax { line, message } => FileProblemKind::Syntax {
            line,
            message: message.into(),
        },
        _ => FileProblemKind::NotText,
    })
}

pub(crate) fn problem_of(text: &str, error: &toml_edit::TomlError) -> FileProblemKind {
    FileProblemKind::Syntax {
        line: text::line(text, error.span().map_or(0, |span| span.start)),
        message: error.message().to_owned().into(),
    }
}

fn no_table() -> FileProblemKind {
    FileProblemKind::Syntax {
        line: 1,
        message: "`dependencies` is no table".to_owned().into(),
    }
}

pub(crate) fn write(style: &Text, document: &toml_edit::DocumentMut, old: &str) -> String {
    let mut new = String::from_utf8(style.write(document)).unwrap_or_default();
    // The writer ends the last line, also when the person did not.
    if !old.ends_with('\n') {
        new.truncate(new.trim_end_matches(['\r', '\n']).len());
    }
    new
}
