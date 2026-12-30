// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;
use std::path::{Path, PathBuf};

use toml_edit::{DocumentMut, Item};

use super::question::OwnFolders;
use crate::look::read::{self, FileProblemKind, WRITTEN};
use crate::path::ProjectRoot;
use crate::readable;

/// Settings files that lead to each other are followed this deep.
const DEEPEST: usize = 8;

/// A setting that decides which program starts, or what one gets.
///
/// It comes from the project and can hold a key, so only show it to the user.
#[derive(Clone, Eq, Ord, PartialEq, PartialOrd)]
pub struct ProgramSetting {
    /// The file, from the folder of the project, or the full path when it lies higher up.
    pub file: PathBuf,
    /// The name of the setting, such as `build.rustc-wrapper`. It is empty for a hook.
    pub key: String,
    /// Its value as the file has it.
    pub value: String,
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
    /// It does something that this Wrensmith does not know.
    Other,
    /// The file is there and cannot be read here. Cargo may still use it.
    Unreadable,
}

/// The settings of a project that decide which programs start.
#[derive(Debug, Default)]
pub(super) struct Programs {
    pub(super) settings: Vec<ProgramSetting>,
    /// The toolchain that the project asks `rustup` for.
    pub(super) toolchain: Option<String>,
}

/// Reads the settings that Cargo, `rustup` and `rust-analyzer` find from this folder.
///
/// Cargo and `rustup` also look in every folder above the project.
/// <https://doc.rust-lang.org/cargo/reference/config.html#hierarchical-structure>
/// <https://rust-lang.github.io/rustup/overrides.html>
pub(super) fn read(root: &ProjectRoot, own: &OwnFolders) -> Programs {
    let mut found = Programs::default();
    for folder in root.folder().ancestors() {
        let cargo = folder.join(".cargo");
        if !own.is_the_users_cargo(&cargo) {
            for name in ["config", "config.toml"] {
                cargo_file(root, &cargo.join(name), 0, &mut found.settings);
            }
        }
    }
    toolchain(root, &mut found);
    rust_analyzer(root, &mut found.settings);
    found.settings.sort();
    found.settings.dedup();
    found
}

/// Reads a file in the project without leaving it, and one above the project as it is.
fn text(root: &ProjectRoot, path: &Path) -> Result<Option<String>, FileProblemKind> {
    if path.starts_with(root.folder()) {
        read::text(root, path, WRITTEN)
    } else {
        read::text_at(path, WRITTEN)
    }
}

fn label(root: &ProjectRoot, path: &Path) -> PathBuf {
    path.strip_prefix(root.folder())
        .map_or_else(|_above| readable(path).into_owned(), Path::to_owned)
}

fn document(root: &ProjectRoot, path: &Path) -> Result<Option<DocumentMut>, FileProblemKind> {
    text(root, path)?.map(|text| read::parse(&text)).transpose()
}

fn unreadable(root: &ProjectRoot, path: &Path) -> ProgramSetting {
    ProgramSetting {
        file: label(root, path),
        key: String::new(),
        value: String::new(),
        kind: SettingKind::Unreadable,
    }
}

fn cargo_file(root: &ProjectRoot, path: &Path, depth: usize, found: &mut Vec<ProgramSetting>) {
    let document = match document(root, path) {
        Ok(Some(document)) => document,
        Ok(None) => return,
        Err(_problem) => {
            found.push(unreadable(root, path));
            return;
        }
    };
    for (key, value) in flat(document.as_item()) {
        let parts: Vec<&str> = key.iter().map(String::as_str).collect();
        if parts == ["include"] {
            include(root, path, document.get("include"), depth, found);
        }
        if let Some(kind) = kind_for_cargo(&parts) {
            found.push(ProgramSetting {
                file: label(root, path),
                key: key.join("."),
                value,
                kind,
            });
        }
    }
}

/// Reads the files that a settings file of Cargo includes, as far as they lie in the project.
fn include(
    root: &ProjectRoot,
    from: &Path,
    item: Option<&Item>,
    depth: usize,
    found: &mut Vec<ProgramSetting>,
) {
    let Some(folder) = from
        .parent()
        .and_then(|folder| folder.strip_prefix(root.folder()).ok())
    else {
        return;
    };
    if depth >= DEEPEST {
        return;
    }
    for value in item.and_then(Item::as_array).into_iter().flatten() {
        let named = value
            .as_str()
            .or_else(|| value.as_inline_table()?.get("path")?.as_str());
        let named = named.and_then(|named| read::inside(folder, Path::new(named)));
        if let Some(named) = named {
            cargo_file(
                root,
                &root.folder().join(named),
                depth.saturating_add(1),
                found,
            );
        }
    }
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

/// Reads the nearest toolchain file, as `rustup` does.
fn toolchain(root: &ProjectRoot, found: &mut Programs) {
    for folder in root.folder().ancestors() {
        // When both are there, `rustup` takes the one without an ending.
        for name in ["rust-toolchain", "rust-toolchain.toml"] {
            let path = folder.join(name);
            let text = match text(root, &path) {
                Ok(Some(text)) => text,
                Ok(None) => continue,
                Err(_problem) => {
                    found.settings.push(unreadable(root, &path));
                    return;
                }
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
                found.settings.push(ProgramSetting {
                    file: label(root, &path),
                    key: "toolchain.path".into(),
                    value,
                    kind: SettingKind::Program,
                });
            }
            found.toolchain = channel;
            return;
        }
    }
}

/// Reads the settings file of `rust-analyzer`, which starts Cargo and other programs by itself.
///
/// <https://rust-analyzer.github.io/book/configuration.html>
fn rust_analyzer(root: &ProjectRoot, found: &mut Vec<ProgramSetting>) {
    let path = root.folder().join("rust-analyzer.toml");
    let document = match document(root, &path) {
        Ok(Some(document)) => document,
        Ok(None) => return,
        Err(_problem) => {
            found.push(unreadable(root, &path));
            return;
        }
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
        found.push(ProgramSetting {
            file: label(root, &path),
            key: key.join("."),
            value,
            kind,
        });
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
