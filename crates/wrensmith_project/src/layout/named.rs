// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use toml_edit::{ArrayOfTables, DocumentMut, Item, Table, value};

use super::file::{NAME, PANELS, text};

/// The list of layouts in the file.
const LAYOUTS: &str = "layout";

/// A layout that a person saved, for every project.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NamedLayout {
    /// The name that the person gave.
    pub name: String,
    /// The panels in the words of the interface, which this crate does not read.
    pub panels: String,
}

/// Returns the layouts of the file. An entry that makes no sense is skipped.
pub(super) fn read(document: &DocumentMut) -> Vec<NamedLayout> {
    let tables = document.get(LAYOUTS).and_then(Item::as_array_of_tables);
    let tables = tables.into_iter().flatten();
    let mut layouts: Vec<_> = tables
        .filter_map(|table| {
            Some(NamedLayout {
                name: text(table.get(NAME))?,
                panels: text(table.get(PANELS))?,
            })
        })
        .collect();
    layouts.sort_by(|one, other| one.name.cmp(&other.name));
    layouts.dedup_by(|later, first| later.name == first.name);
    layouts
}

/// Changes the entry with this name, or adds one at the end.
pub(super) fn write(document: &mut DocumentMut, layout: &NamedLayout) {
    let item = document
        .entry(LAYOUTS)
        .or_insert_with(|| Item::ArrayOfTables(ArrayOfTables::new()));
    if !item.is_array_of_tables() {
        *item = Item::ArrayOfTables(ArrayOfTables::new());
    }
    let Some(layouts) = item.as_array_of_tables_mut() else {
        return;
    };
    let panels = value(layout.panels.as_str());
    if let Some(table) = layouts.iter_mut().find(|table| has(table, &layout.name)) {
        // What a later version added to the entry stays.
        table.insert(PANELS, panels);
        return;
    }
    let mut table = Table::new();
    table.insert(NAME, value(layout.name.as_str()));
    table.insert(PANELS, panels);
    layouts.push(table);
}

pub(super) fn remove(document: &mut DocumentMut, name: &str) {
    let layouts = document.get_mut(LAYOUTS);
    if let Some(layouts) = layouts.and_then(Item::as_array_of_tables_mut) {
        layouts.retain(|table| !has(table, name));
    }
}

fn has(table: &Table, name: &str) -> bool {
    table.get(NAME).and_then(Item::as_str) == Some(name)
}
