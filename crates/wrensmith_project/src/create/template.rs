// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::borrow::Cow;
use std::collections::BTreeMap;

use toml_edit::{DocumentMut, Item, Value};

use super::ProjectName;
use crate::bevy;
use crate::loader::LoaderSource;

mod files {
    include!(concat!(env!("OUT_DIR"), "/templates.rs"));
}

/// The folder with files that every template gets.
const EVERY: &str = "every";

/// The file that describes a template.
const DESCRIPTION: &str = "template.toml";

/// The file with instructions for AI tools. Codex, Antigravity and Claude Code read this name.
pub(super) const INSTRUCTIONS: &str = "AGENTS.md";

/// The end of a name that a file has only in our own repository.
///
/// A game gets the library from there, and Cargo reads every `Cargo.toml` that it finds on the way. It shows an error
/// for one with words of ours in it.
/// <https://doc.rust-lang.org/cargo/reference/specifying-dependencies.html#specifying-dependencies-from-git-repositories>
const ONLY_HERE: &str = ".template";

/// The version of the description that this code reads.
const VERSION: i64 = 1;

/// A start for a new project.
///
/// Each one is a folder in `templates/` with a `template.toml` and the folder `files`. A new
/// folder there is a new template, without a change in the code.
#[derive(Clone, Debug)]
pub struct Template {
    id: &'static str,
    kind: Kind,
    order: i64,
    files: BTreeMap<&'static str, &'static [u8]>,
}

/// Whether a template starts flat or with depth. Every project can hold both later.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    /// Pictures and shapes on a plane.
    TwoD,
    /// Models in space.
    ThreeD,
}

/// A template that comes with the app is described in a wrong way.
#[derive(Clone, Debug, Eq, PartialEq, thiserror::Error)]
#[error("the template {id} is described in a wrong way")]
pub struct TemplateError {
    /// The template.
    pub id: String,
}

/// Returns the templates that come with the app, in the order to show them.
///
/// # Errors
///
/// Returns an error when one of them is described in a wrong way, which a test makes sure of.
pub fn templates() -> Result<Vec<Template>, TemplateError> {
    gather(files::FILES)
}

pub(super) fn gather(
    files: &'static [(&'static str, &'static [u8])],
) -> Result<Vec<Template>, TemplateError> {
    let mut folders: BTreeMap<&str, BTreeMap<&str, &[u8]>> = BTreeMap::new();
    for (path, bytes) in files {
        if let Some((folder, file)) = path.split_once('/') {
            let file = file.strip_suffix(ONLY_HERE).unwrap_or(file);
            folders.entry(folder).or_default().insert(file, bytes);
        }
    }
    let every = folders.remove(EVERY).unwrap_or_default();
    let mut templates = Vec::new();
    for (id, folder) in folders {
        let wrong = || TemplateError { id: id.to_owned() };
        let description = folder.get(DESCRIPTION).ok_or_else(wrong)?;
        let (kind, order) = describe(description).ok_or_else(wrong)?;
        let mut files = every.clone();
        for (path, bytes) in &folder {
            match path.strip_prefix("files/") {
                Some(path) => drop(files.insert(path, bytes)),
                None if *path == DESCRIPTION => {}
                None => return Err(wrong()),
            }
        }
        templates.push(Template {
            id,
            kind,
            order,
            files,
        });
    }
    templates.sort_by_key(|template| template.order);
    Ok(templates)
}

fn describe(description: &[u8]) -> Option<(Kind, i64)> {
    let document: DocumentMut = str::from_utf8(description).ok()?.parse().ok()?;
    if document.get("version").and_then(Item::as_integer) != Some(VERSION) {
        return None;
    }
    let kind = match document.get("kind")?.as_str()? {
        "2d" => Kind::TwoD,
        "3d" => Kind::ThreeD,
        _ => return None,
    };
    Some((kind, document.get("order")?.as_integer()?))
}

impl Template {
    /// Returns the permanent name of the template, such as `empty-3d`.
    ///
    /// The app finds the title, the text and the picture for a person with it.
    #[must_use]
    pub const fn id(&self) -> &'static str {
        self.id
    }

    /// Says whether it starts flat or with depth.
    #[must_use]
    pub const fn kind(&self) -> Kind {
        self.kind
    }

    /// Returns the files of a project, by their path in it. People know the game by its title.
    pub(super) fn files(
        &self,
        title: &str,
        name: &ProjectName,
        loader: &LoaderSource,
    ) -> Vec<(&'static str, Cow<'static, [u8]>)> {
        let words = [
            ("{{name}}", name.as_str().to_owned()),
            ("{{crate}}", name.in_code()),
            ("{{bevy}}", bevy::SUPPORTED.to_string()),
            ("{{rust}}", bevy::RUST.to_string()),
            ("{{loader}}", loader.value().to_string()),
            // These come last, because a person can write one of the words above in a title.
            ("{{title}}", title.to_owned()),
            ("{{title in Rust}}", format!("{title:?}")),
            ("{{title in TOML}}", Value::from(title).to_string()),
        ];
        let fill = |bytes: &'static [u8]| match str::from_utf8(bytes) {
            Ok(text) if words.iter().any(|(word, _)| text.contains(word)) => {
                let text = words.iter().fold(text.to_owned(), |text, (word, value)| {
                    text.replace(word, value)
                });
                Cow::Owned(text.into_bytes())
            }
            // A picture or a text without a word of ours stays as it is.
            Ok(_) | Err(_) => Cow::Borrowed(bytes),
        };
        self.files
            .iter()
            .map(|(path, bytes)| (*path, fill(bytes)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each person who makes a game would see an error of Cargo about our file.
    #[test]
    fn cargo_finds_no_template_when_it_looks_for_our_library() {
        let names = files::FILES.iter().map(|(path, _)| *path);
        let packages: Vec<_> = names.filter(|path| path.ends_with("Cargo.toml")).collect();
        assert_eq!(packages, [""; 0]);
    }
}
