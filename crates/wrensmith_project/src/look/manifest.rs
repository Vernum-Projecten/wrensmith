// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::PathBuf;

use toml_edit::{DocumentMut, Item, TableLike};

/// The kinds of dependencies that end up in the game.
const IN_THE_GAME: &[&str] = &["dependencies"];

/// The kinds of dependencies that Cargo can build.
const ANY: &[&str] = &[
    "dependencies",
    "dev-dependencies",
    "dev_dependencies",
    "build-dependencies",
    "build_dependencies",
];

/// What a `Cargo.toml` says. What is missing or makes no sense counts as not there.
#[derive(Debug)]
pub(super) struct Manifest(DocumentMut);

/// Where a package gets its build script.
#[derive(Debug, Eq, PartialEq)]
pub(super) enum BuildScript {
    /// `build.rs`, when that file is there.
    Usual,
    /// Files with other names.
    Named(Vec<PathBuf>),
    /// None, also when there is a `build.rs`.
    Off,
}

/// The most signs of a title.
const LONGEST_TITLE: usize = 80;

/// Where a dependency comes from.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Source {
    CratesIo,
    OtherRegistry,
    Git,
    /// A folder, seen from the one that holds the `Cargo.toml`.
    Folder(PathBuf),
}

/// A crate that a package uses.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Dependency {
    /// The real name, also when the package gives it another one.
    pub(super) name: String,
    pub(super) wanted: Option<String>,
    pub(super) source: Source,
    /// Whether the entry stands in the workspace, so that a folder is seen from there.
    pub(super) of_the_workspace: bool,
}

impl Manifest {
    pub(super) const fn new(document: DocumentMut) -> Self {
        Self(document)
    }

    fn table(&self, name: &str) -> Option<&dyn TableLike> {
        self.0.get(name)?.as_table_like()
    }

    fn package(&self) -> Option<&dyn TableLike> {
        self.table("package").or_else(|| self.table("project"))
    }

    /// Returns the name of the package, or nothing when the file only holds a workspace.
    pub(super) fn name(&self) -> Option<&str> {
        self.package()?.get("name")?.as_str()
    }

    /// Returns what people call the game, when Wrensmith or a person wrote it down.
    ///
    /// Cargo leaves this table to other tools.
    /// <https://doc.rust-lang.org/cargo/reference/manifest.html#the-metadata-table>
    pub(super) fn title(&self) -> Option<String> {
        let metadata = self.package()?.get("metadata")?.as_table_like()?;
        let ours = metadata.get("wrensmith")?.as_table_like()?;
        let title = ours.get("name")?.as_str()?.trim();
        (!title.is_empty()).then(|| short(title))
    }

    pub(super) fn is_workspace(&self) -> bool {
        self.table("workspace").is_some()
    }

    /// Returns a list of texts from the table of the workspace.
    pub(super) fn workspace_list(&self, name: &str) -> Vec<String> {
        self.table("workspace")
            .and_then(|table| table.get(name))
            .map_or_default(texts)
    }

    /// Returns the folder of the workspace, when the package names it.
    pub(super) fn named_workspace(&self) -> Option<PathBuf> {
        Some(self.package()?.get("workspace")?.as_str()?.into())
    }

    pub(super) fn build_script(&self) -> BuildScript {
        match self.package().and_then(|package| package.get("build")) {
            None => BuildScript::Usual,
            Some(item) => match item.as_bool() {
                Some(true) => BuildScript::Usual,
                Some(false) => BuildScript::Off,
                None => BuildScript::Named(texts(item).into_iter().map(PathBuf::from).collect()),
            },
        }
    }

    /// Says whether the package makes macros, which run while the game is built.
    pub(super) fn is_macro(&self) -> bool {
        let Some(library) = self.table("lib") else {
            return false;
        };
        ["proc-macro", "proc_macro"]
            .iter()
            .any(|name| library.get(name).and_then(Item::as_bool) == Some(true))
            || ["crate-type", "crate_type"].iter().any(|name| {
                library
                    .get(name)
                    .is_some_and(|kinds| texts(kinds).iter().any(|kind| kind == "proc-macro"))
            })
    }

    /// Returns the names of the programs that the file lists.
    pub(super) fn listed_programs(&self) -> Vec<String> {
        let Some(item) = self.0.get("bin") else {
            return Vec::new();
        };
        let name = |table: &dyn TableLike| Some(table.get("name")?.as_str()?.to_owned());
        if let Some(tables) = item.as_array_of_tables() {
            tables.iter().filter_map(|table| name(table)).collect()
        } else {
            item.as_array()
                .into_iter()
                .flatten()
                .filter_map(|value| name(value.as_inline_table()?))
                .collect()
        }
    }

    /// Says whether files in `src` become programs without being listed.
    pub(super) fn finds_programs(&self) -> bool {
        self.package()
            .and_then(|package| package.get("autobins"))
            .and_then(Item::as_bool)
            .unwrap_or(true)
    }

    pub(super) fn default_program(&self) -> Option<&str> {
        self.package()?.get("default-run")?.as_str()
    }

    /// Returns the crates that end up in the game.
    pub(super) fn dependencies(&self, workspace: &Self) -> Vec<Dependency> {
        self.dependencies_of(IN_THE_GAME, workspace)
    }

    /// Returns every crate that Cargo can build for this package.
    pub(super) fn all_dependencies(&self, workspace: &Self) -> Vec<Dependency> {
        let mut all = self.dependencies_of(ANY, workspace);
        all.extend(self.replacements());
        all
    }

    /// Returns the crates that stand in for others, from `[patch]` and `[replace]`.
    pub(super) fn replacements(&self) -> Vec<Dependency> {
        let patches = self
            .table("patch")
            .into_iter()
            .flat_map(TableLike::iter)
            .filter_map(|(_, source)| source.as_table_like());
        patches
            .chain(self.table("replace"))
            .flat_map(|table| table.iter())
            .map(|(key, item)| {
                // A key in `[replace]` is `name:version`.
                let name = key.split_once(':').map_or(key, |(name, _)| name);
                read(name, item, false)
            })
            .collect()
    }

    fn dependencies_of(&self, kinds: &[&str], workspace: &Self) -> Vec<Dependency> {
        let everywhere = self.0.as_table();
        let targets = self
            .table("target")
            .into_iter()
            .flat_map(TableLike::iter)
            .filter_map(|(_, target)| target.as_table_like());
        std::iter::once::<&dyn TableLike>(everywhere)
            .chain(targets)
            .flat_map(|table| kinds.iter().filter_map(|kind| table.get(kind)))
            .filter_map(Item::as_table_like)
            .flat_map(TableLike::iter)
            .map(|(key, item)| {
                let is_inherited = item
                    .as_table_like()
                    .and_then(|table| table.get("workspace"))
                    .and_then(Item::as_bool)
                    == Some(true);
                let shared = is_inherited
                    .then(|| workspace.table("workspace")?.get("dependencies"))
                    .flatten()
                    .and_then(|shared| shared.as_table_like()?.get(key));
                match shared {
                    Some(shared) => read(key, shared, true),
                    None => read(key, item, false),
                }
            })
            .collect()
    }
}

fn read(key: &str, item: &Item, of_the_workspace: bool) -> Dependency {
    let text = |name: &str| item.as_table_like()?.get(name)?.as_str();
    let source = if let Some(folder) = text("path") {
        Source::Folder(folder.into())
    } else if text("git").is_some() {
        Source::Git
    } else if text("registry").is_some() || text("registry-index").is_some() {
        Source::OtherRegistry
    } else {
        Source::CratesIo
    };
    Dependency {
        name: text("package").unwrap_or(key).to_owned(),
        wanted: item
            .as_str()
            .or_else(|| text("version"))
            .map(ToOwned::to_owned),
        source,
        of_the_workspace,
    }
}

/// Returns one text or a list of them.
fn texts(item: &Item) -> Vec<String> {
    if let Some(text) = item.as_str() {
        return vec![text.to_owned()];
    }
    let list = item.as_array().into_iter().flatten();
    list.filter_map(|value| value.as_str().map(ToOwned::to_owned))
        .collect()
}

/// Cuts a title that is too long for a window, a menu or a list.
fn short(title: &str) -> String {
    let mut signs = title.chars();
    let mut short: String = signs.by_ref().take(LONGEST_TITLE).collect();
    if signs.next().is_some() {
        short.push('…');
    }
    short
}
