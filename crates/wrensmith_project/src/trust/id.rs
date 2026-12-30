// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::Path;

use toml_edit::{DocumentMut, Item, Table, value};

use crate::document::{self, ChangeError, Found, formats};
use crate::look::read::WRITTEN;
use crate::path::ProjectRoot;
use crate::save::Access;

/// The settings file of a project, which everyone who works on it shares.
pub(crate) const FILE: &str = "wrensmith.toml";

const TABLE: &str = "project";
const KEY: &str = "id";

/// The bytes of an id. Nobody gets the same one by chance.
const BYTES: usize = 16;

/// The id of a project, which stays the same when its folder moves.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ProjectId(String);

/// The id in the settings file of a project.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum FoundId {
    None,
    Known(ProjectId),
    /// The file is there and does not tell, for example in the middle of a merge.
    Unreadable,
}

impl ProjectId {
    /// Makes a new one.
    pub(crate) fn new() -> Result<Self, getrandom::Error> {
        let mut bytes = [0; BYTES];
        getrandom::fill(&mut bytes)?;
        Ok(Self(hex(&bytes)))
    }

    pub(super) fn parse(text: &str) -> Option<Self> {
        let is_ours = text.len() == BYTES * 2
            && text
                .bytes()
                .all(|sign| sign.is_ascii_hexdigit() && !sign.is_ascii_uppercase());
        is_ours.then(|| Self(text.to_owned()))
    }

    pub(super) fn as_str(&self) -> &str {
        &self.0
    }

    /// Returns the settings file of a new project.
    pub(crate) fn new_file(&self) -> String {
        format!("version = 1\n\n[{TABLE}]\n{KEY} = \"{}\"\n", self.0)
    }

    fn write(&self, document: &mut DocumentMut) -> Result<(), String> {
        let table = document
            .entry(TABLE)
            .or_insert_with(|| Item::Table(Table::new()));
        let table = table.as_table_like_mut().ok_or(TABLE)?;
        table.insert(KEY, value(self.as_str()));
        Ok(())
    }
}

/// Writes bytes as text, with two signs for each.
pub(super) fn hex(bytes: &[u8]) -> String {
    let halves = bytes.iter().flat_map(|byte| [byte >> 4, byte & 0xf]);
    halves
        .filter_map(|half| char::from_digit(half.into(), 16))
        .collect()
}

pub(super) fn read(root: &ProjectRoot) -> FoundId {
    let Ok(path) = root.resolve(FILE) else {
        return FoundId::Unreadable;
    };
    let is_small = path
        .absolute()
        .metadata()
        .is_ok_and(|found| found.len() <= WRITTEN);
    match document::read(path.absolute(), formats::PROJECT) {
        Found::Missing => FoundId::None,
        Found::Usable(usable) if is_small => match usable.document.get(TABLE) {
            None => FoundId::None,
            Some(table) => match table.as_table_like().and_then(|table| table.get(KEY)) {
                None if table.is_table_like() => FoundId::None,
                Some(id) => id
                    .as_str()
                    .and_then(ProjectId::parse)
                    .map_or(FoundId::Unreadable, FoundId::Known),
                None => FoundId::Unreadable,
            },
        },
        Found::Usable(_) | Found::Broken { .. } | Found::Newer { .. } | Found::Unreadable(_) => {
            FoundId::Unreadable
        }
    }
}

/// Gives a project an id. Everything else in its settings file stays.
pub(super) fn give(root: &ProjectRoot) -> Option<ProjectId> {
    let id = ProjectId::new().ok()?;
    let path = root.resolve(Path::new(FILE)).ok()?;
    let given: Result<_, ChangeError> = document::change(
        path.absolute(),
        formats::PROJECT,
        Access::LikeOtherFiles,
        &|document| id.write(document),
    );
    // NOTE: our own design; a project that cannot be written, such as one on a read-only disk, is
    // still known by its folder.
    given.ok().map(|_changed| id)
}
