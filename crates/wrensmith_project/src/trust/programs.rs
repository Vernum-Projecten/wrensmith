// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Component, Path, PathBuf};

use toml_edit::{Item, TableLike};

use super::question::OwnFolders;
use crate::Foreign;
use crate::look::budget::Budget;
use crate::look::read::{self, FileProblem, FileProblemKind, WRITTEN};
use wrensmith_place::ProjectRoot;
use wrensmith_place::leads_to_another_computer;
use wrensmith_place::{is_clear, readable};

/// More files that settings name than this do not belong to one project.
const MOST: usize = 200;

/// A setting that decides which program starts, or what one gets.
///
/// It comes from the project and can hold a key, so only show it to the user.
#[derive(Clone, Eq, Ord, PartialEq, PartialOrd)]
pub struct ProgramSetting {
    /// The file, from the folder of the project, or the full path when it lies higher up.
    pub file: Foreign<PathBuf>,
    /// The name of the setting, such as `build.rustc-wrapper`. It is empty for a hook.
    pub key: Foreign<String>,
    /// Its value as the file has it.
    pub value: Foreign<String>,
    /// What it does.
    pub kind: SettingKind,
}

impl fmt::Debug for ProgramSetting {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProgramSetting")
            .field("file", &self.file)
            .field("key", &self.key)
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}

/// What a setting does.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum SettingKind {
    /// It names a program that starts.
    Program,
    /// It gives the compiler more arguments, which can name a program too.
    Arguments,
    /// It sets a variable for every program that Cargo starts.
    Environment,
    /// It changes where code is downloaded from.
    Downloads,
    /// It leads Git to a file or folder outside the repository. The programs there are not listed.
    Outside,
    /// It does something that this Wrensmith does not know.
    Other,
    /// The file is there and cannot be read here. Cargo may still use it.
    Unreadable,
    /// The time for the look was over before it. Nothing has to be wrong with it.
    NotReached,
    /// A folder for hooks outside the repository has too many files to compare them before each command.
    TooMany,
}

/// Whether nothing was wrong, and only the time for the look was over.
///
/// From then on nothing is read, so a file that is broken was seen before that.
pub(super) fn is_only_late(mut kinds: impl Iterator<Item = SettingKind>) -> bool {
    let is_late = |kind| kind == SettingKind::NotReached;
    let mut unknown = kinds.by_ref().filter(|kind| kind.is_unknown());
    unknown.next().is_some_and(is_late) && unknown.all(is_late)
}

impl SettingKind {
    /// Whether nobody knows what starts because of it, so nothing can be agreed to.
    #[must_use]
    pub const fn is_unknown(self) -> bool {
        matches!(self, Self::Unreadable | Self::NotReached | Self::TooMany)
    }
}

/// Everything that Cargo, `rustup` and `rust-analyzer` read before they start something.
#[derive(Debug, Default)]
pub(super) struct Programs {
    pub(super) settings: Vec<ProgramSetting>,
    /// The toolchain that the project asks `rustup` for.
    pub(super) toolchain: Option<String>,
    /// Every file that they read, with its whole text. A change in one asks again.
    pub(super) files: Vec<(PathBuf, String)>,
    /// Files that they would read and we cannot, so nobody knows what they start.
    pub(super) unreadable: Vec<FileProblem>,
}

/// Reads the settings that Cargo, `rustup` and `rust-analyzer` find from this folder.
///
/// Cargo and `rustup` also look in every folder above the project.
/// <https://doc.rust-lang.org/cargo/reference/config.html#hierarchical-structure>
/// <https://rust-lang.github.io/rustup/overrides.html>
pub(super) fn read(root: &ProjectRoot, own: &OwnFolders, budget: &Budget<'_>) -> Programs {
    let mut reader = Reader {
        root,
        budget,
        texts: BTreeMap::new(),
        parsed: BTreeSet::new(),
        named: 0,
        found: Programs::default(),
    };
    for folder in root.folder().ancestors() {
        let cargo = folder.join(".cargo");
        if !leads_to_another_computer(folder, &cargo) && own.is_the_users_cargo(&cargo) {
            continue;
        }
        for name in ["config", "config.toml"] {
            reader.cargo_file(folder, &cargo.join(name));
        }
    }
    reader.toolchain();
    reader.rust_analyzer();
    let mut found = reader.found;
    found.settings.sort();
    found.settings.dedup();
    found
}

struct Reader<'a> {
    root: &'a ProjectRoot,
    budget: &'a Budget<'a>,
    /// The text of every file that was looked for. Two tools can read the same one.
    texts: BTreeMap<PathBuf, Option<String>>,
    /// The settings files of Cargo that were followed to the files that they name.
    parsed: BTreeSet<PathBuf>,
    /// How many files the settings named.
    named: usize,
    found: Programs,
}

impl Reader<'_> {
    /// Returns the path from the folder of the project, or the full one when it lies higher up.
    fn label(&self, path: &Path) -> PathBuf {
        path.strip_prefix(self.root.folder())
            .map_or_else(|_above| readable(path).into_owned(), Path::to_owned)
    }

    fn cannot_read(&mut self, path: &Path, kind: FileProblemKind) {
        let file = self.label(path);
        self.found.settings.push(ProgramSetting {
            file: file.clone().into(),
            key: Foreign::default(),
            value: Foreign::default(),
            kind: if kind == FileProblemKind::NotReached {
                SettingKind::NotReached
            } else {
                SettingKind::Unreadable
            },
        });
        self.found.unreadable.push(FileProblem {
            file: file.into(),
            kind,
        });
    }

    /// Reads a file and keeps its text. `above` is a folder that holds it and that we may read.
    ///
    /// Nothing that a file in the project names is followed out of the project.
    fn text(&mut self, above: &Path, path: &Path) -> Option<String> {
        if let Some(text) = self.texts.get(path) {
            return text.clone();
        }
        let text = if !self.budget.step() {
            Err(FileProblemKind::NotReached)
        } else if path.starts_with(self.root.folder()) {
            read::text(self.root, path, WRITTEN)
        } else {
            read::text_above(above, path, WRITTEN)
        };
        let text = text.unwrap_or_else(|kind| {
            self.cannot_read(path, kind);
            None
        });
        if let Some(text) = &text {
            self.found.files.push((self.label(path), text.clone()));
        }
        self.texts.insert(path.to_owned(), text.clone());
        text
    }

    /// Finds a file that a settings file names, seen from the folder this many steps above that file.
    fn named(&mut self, from: &Path, steps: usize, named: &str) -> Option<PathBuf> {
        self.named = self.named.saturating_add(1);
        if self.named > MOST {
            if self.named == MOST.saturating_add(1) {
                self.cannot_read(from, FileProblemKind::TooLarge);
            }
            return None;
        }
        let found = beside(from, steps, named).filter(|named| self.may_read(from, named));
        if found.is_none() {
            self.cannot_read(from, FileProblemKind::Outside);
        }
        found
    }

    fn add(&mut self, path: &Path, key: String, value: String, kind: SettingKind) {
        let file = self.label(path).into();
        self.found.settings.push(ProgramSetting {
            file,
            key: key.into(),
            value: value.into(),
            kind,
        });
    }

    /// Reads a settings file of Cargo with all files that it includes.
    fn cargo_file(&mut self, above: &Path, path: &Path) {
        let mut waiting = vec![path.to_owned()];
        while let Some(path) = waiting.pop() {
            if !self.parsed.insert(path.clone()) {
                continue;
            }
            let Some(text) = self.text(above, &path) else {
                continue;
            };
            let document = match read::parse(&text) {
                Ok(document) => document,
                // It can include another file, and we would not know.
                Err(kind) => {
                    self.cannot_read(&path, kind);
                    continue;
                }
            };
            for (key, value) in flat(document.as_item()) {
                let parts: Vec<&str> = key.iter().map(String::as_str).collect();
                let mut kind = kind_for_cargo(&parts);
                if parts == ["build", "target"] && value.contains(".json") {
                    kind = Some(SettingKind::Program);
                }
                if let Some(kind) = kind {
                    self.add(&path, key.join("."), value, kind);
                }
            }
            for named in included(document.get("include")) {
                waiting.extend(self.named(&path, 1, &named));
            }
            // A description of a target names the linker. It is seen from the folder of `.cargo`.
            let target = document
                .get("build")
                .and_then(|build| build.as_table_like()?.get("target"));
            for named in texts(target).filter(|named| named.contains(".json")) {
                if let Some(named) = self.named(&path, 2, &named) {
                    drop(self.text(above, &named));
                }
            }
        }
    }

    /// Says whether a file may lead us to another one. One in the project may not lead out of it.
    fn may_read(&self, from: &Path, named: &Path) -> bool {
        let root = self.root.folder();
        named.starts_with(root) || !from.starts_with(root)
    }

    /// Reads the nearest toolchain file, as `rustup` does.
    fn toolchain(&mut self) {
        let root = self.root.folder().to_owned();
        for folder in root.ancestors() {
            // When both are there, `rustup` takes the one without an ending.
            for name in ["rust-toolchain", "rust-toolchain.toml"] {
                let path = folder.join(name);
                let problems = self.found.unreadable.len();
                let Some(text) = self.text(folder, &path) else {
                    if self.found.unreadable.len() > problems {
                        return;
                    }
                    continue;
                };
                let document = read::parse(&text).ok();
                let named = |key: &str| {
                    let toolchain = document.as_ref()?.get("toolchain")?.as_table_like()?;
                    toolchain.get(key)?.as_str().map(ToOwned::to_owned)
                };
                let channel = named("channel").or_else(|| {
                    // The old form is one line with the name.
                    let line = text.trim();
                    (document.is_none() && !line.is_empty() && !line.contains('\n'))
                        .then(|| line.to_owned())
                });
                let path_in_channel = channel.clone().filter(|name| name.contains(['/', '\\']));
                if let Some(value) = named("path").or(path_in_channel) {
                    self.add(&path, "toolchain.path".into(), value, SettingKind::Program);
                }
                self.found.toolchain = channel;
                return;
            }
        }
    }

    /// Reads the files of `rust-analyzer`, which starts Cargo and other programs by itself.
    ///
    /// <https://rust-analyzer.github.io/book/configuration.html>
    /// <https://rust-analyzer.github.io/book/non_cargo_based_projects.html>
    fn rust_analyzer(&mut self) {
        let root = self.root.folder().to_owned();
        // It takes the first of these from the folders above in place of `Cargo.toml`.
        for folder in root.ancestors() {
            for name in ["rust-project.json", ".rust-project.json"] {
                let path = folder.join(name);
                if self.text(folder, &path).is_some() {
                    self.add(&path, String::new(), String::new(), SettingKind::Program);
                }
            }
        }
        let path = root.join("rust-analyzer.toml");
        let Some(text) = self.text(&root, &path) else {
            return;
        };
        let document = match read::parse(&text) {
            Ok(document) => document,
            Err(kind) => return self.cannot_read(&path, kind),
        };
        for (key, value) in flat(document.as_item()) {
            let name = key.last().map_or("", String::as_str);
            let kind = match name {
                "overrideCommand" | "command" | "server" | "sysroot" | "configPath" => {
                    SettingKind::Program
                }
                "extraArgs" | "metadataExtraArgs" | "extraTestBinaryArgs" => SettingKind::Arguments,
                _ if key.iter().any(|part| part == "extraEnv") => SettingKind::Environment,
                _ => continue,
            };
            self.add(&path, key.join("."), value, kind);
        }
    }
}

/// Lists the files that `include` names, in each form that Cargo knows: a list of texts, a list of
/// tables, and `[[include]]`. A missing optional one is passed over, as any missing file.
fn included(item: Option<&Item>) -> Vec<String> {
    let path = |table: &dyn TableLike| Some(table.get("path")?.as_str()?.to_owned());
    let mut files: Vec<String> = texts(item).collect();
    if let Some(tables) = item.and_then(Item::as_array_of_tables) {
        files.extend(tables.iter().filter_map(|table| path(table)));
    }
    let list = item.and_then(Item::as_array).into_iter().flatten();
    files.extend(list.filter_map(|value| path(value.as_inline_table()?)));
    files
}

/// Returns one text, or those in a list.
fn texts(item: Option<&Item>) -> impl Iterator<Item = String> {
    let one = item.and_then(Item::as_str).map(ToOwned::to_owned);
    let list = item.and_then(Item::as_array).into_iter().flatten();
    one.into_iter()
        .chain(list.filter_map(|value| value.as_str().map(ToOwned::to_owned)))
}

/// Returns the full path of a file that another one names. It is seen from the folder that lies
/// this many steps above that file, and Cargo takes `..` out before it follows links, on every system.
/// Nothing comes back when the name could mean another file on Windows.
pub(super) fn beside(file: &Path, steps: usize, named: &str) -> Option<PathBuf> {
    if !is_clear(Path::new(named)) {
        return None;
    }
    let mut path = file.ancestors().nth(steps)?.join(named);
    if !path.is_absolute() {
        return None;
    }
    let parts = std::mem::take(&mut path);
    for part in parts.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => drop(path.pop()),
            part => path.push(part),
        }
    }
    Some(path)
}

/// Says what a setting of Cargo does, or nothing when it is known to be harmless.
///
/// A setting that is not known counts, so one that a later Cargo adds is shown too.
fn kind_for_cargo(key: &[&str]) -> Option<SettingKind> {
    match key {
        // An alias only runs when somebody types it, and it cannot replace a command of Cargo.
        [
            "alias" | "term" | "profile" | "cargo-new" | "future-incompat-report" | "cache",
            ..,
        ]
        | [
            "resolver",
            "incompatible-rust-versions" | "incompatible-publish-age",
        ]
        | [
            "build",
            "jobs" | "target" | "profile" | "incremental" | "warnings" | "dep-info-basedir",
        ]
        | ["net", "retry" | "offline"]
        | [
            "http",
            "multiplexing" | "timeout" | "low-speed-limit" | "debug",
        ] => None,
        [
            "build",
            "rustc" | "rustc-wrapper" | "rustc-workspace-wrapper" | "rustdoc",
        ]
        | ["target", _, "linker" | "runner"]
        | ["host" | "credential-alias", ..]
        | ["doc", "browser"]
        | [
            "registry",
            "credential-provider" | "global-credential-providers",
        ]
        | ["registries", _, "credential-provider"]
        | ["net", "git-fetch-with-cli"] => Some(SettingKind::Program),
        ["build", "rustflags" | "rustdocflags"] | ["target", _, "rustflags" | "rustdocflags"] => {
            Some(SettingKind::Arguments)
        }
        ["env", ..] => Some(SettingKind::Environment),
        [
            "source" | "patch" | "paths" | "registry" | "registries" | "http",
            ..,
        ] => Some(SettingKind::Downloads),
        _ => Some(SettingKind::Other),
    }
}

/// Lists every value with the names that lead to it.
fn flat(item: &Item) -> Vec<(Vec<String>, String)> {
    let mut values = Vec::new();
    let mut waiting = vec![(Vec::new(), item)];
    while let Some((names, item)) = waiting.pop() {
        match item.as_table_like() {
            Some(table) => {
                for (key, item) in table.iter() {
                    let mut names = names.clone();
                    names.push(key.to_owned());
                    waiting.push((names, item));
                }
            }
            None => values.push((
                names,
                item.as_str()
                    .map_or_else(|| item.to_string().trim().to_owned(), ToOwned::to_owned),
            )),
        }
    }
    values
}
