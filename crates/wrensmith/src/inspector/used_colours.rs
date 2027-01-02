// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The colours that a game has already, and those that this person chose last.

use std::fs;
use std::path::{Path, PathBuf};

use gpui_kit::component::Colorize;
use gpui_kit::{App, Hsla, Task};
use wrensmith_project::used::UsedFile;
use wrensmith_project::{ProjectRoot, colours, scenes};

use super::texts::{colour_in_file, colour_of_shape};
use crate::{tasks, tools};

/// So many stand beside each other in the field.
const MOST: usize = 8;

/// Scenes above these sizes are rare, and nobody waits for them to see a few colours.
const MOST_SCENES: usize = 200;
const LARGEST: u64 = 1024 * 1024;

/// A colour as a scene file writes it.
const COLOUR: &str = "bevy_color::color::Color::";
/// The file with the colour of a simple shape.
const OF_SHAPE: &str = "materials/";

#[derive(Debug, Default)]
pub(super) struct Found {
    /// The most used first.
    pub(super) here: Vec<Hsla>,
    /// The newest first.
    pub(super) lately: Vec<Hsla>,
}

pub(super) fn look(game: Option<PathBuf>, cx: &App) -> Task<Found> {
    let (folders, disk) = (tools::folders(cx), tools::disk(cx));
    let look = move || {
        let lately = folders.map(|folders| UsedFile::colours(&folders).read());
        let lately = lately.and_then(|read| {
            let warn = |error| tracing::warn!(%error, "nobody knows which colours were used");
            read.map_err(warn).ok()
        });
        let lately = lately.into_iter().flatten();
        disk.begins();
        Found {
            here: game.map_or_default(|game| in_game(&game)),
            lately: lately.filter_map(|code| of_code(&code)).collect(),
        }
    };
    tasks::on_own_thread("the used colours", look, cx)
}

#[expect(
    clippy::disallowed_methods,
    reason = "a person chose it for a game, so it belongs to no theme"
)]
fn of_code(code: &str) -> Option<Hsla> {
    Hsla::parse_hex(code).ok()
}

/// Keeps a colour for the next time.
pub(super) fn remember(colour: Hsla, cx: &App) {
    let Some(folders) = tools::folders(cx) else {
        return;
    };
    let code = colour.to_hex();
    let write = move || {
        if let Err(error) = UsedFile::colours(&folders).add(&code) {
            tracing::warn!(%error, "a used colour was not kept");
        }
    };
    tasks::on_own_thread("the used colours", write, cx).detach();
}

fn in_game(game: &Path) -> Vec<Hsla> {
    let Ok(root) = ProjectRoot::open(game) else {
        return Vec::new();
    };
    let mut all: Vec<(Hsla, usize)> = Vec::new();
    for scene in scenes::find(&root).scenes.iter().take(MOST_SCENES) {
        let Ok(file) = root.resolve(scene) else {
            continue;
        };
        let file = file.absolute();
        if !fs::metadata(file).is_ok_and(|about| about.len() <= LARGEST) {
            continue;
        }
        let Ok(text) = fs::read_to_string(file) else {
            continue;
        };
        for colour in in_scene(&text) {
            match all.iter_mut().find(|(known, _)| *known == colour) {
                Some((_, count)) => *count += 1,
                None => all.push((colour, 1)),
            }
        }
    }
    all.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    all.into_iter()
        .take(MOST)
        .map(|(colour, _)| colour)
        .collect()
}

/// Returns each colour in the text of a scene.
fn in_scene(text: &str) -> Vec<Hsla> {
    let values = text.match_indices(COLOUR).filter_map(|(at, _)| {
        let value = text.get(at..)?;
        let mut depth = 0_usize;
        let end = value.char_indices().find_map(|(at, sign)| {
            match sign {
                '(' | '{' => depth += 1,
                ')' | '}' => depth = depth.saturating_sub(1),
                _ => return None,
            }
            (depth == 0).then_some(at + 1)
        })?;
        colour_in_file(value.get(..end)?)
    });
    let shapes = text.match_indices(OF_SHAPE).filter_map(|(at, _)| {
        let name = text.get(at..)?.split(['#', '"']).next()?;
        colour_of_shape(colours::colour_of(name)?)
    });
    values.chain(shapes).collect()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use gpui_kit::component::Colorize;

    use super::in_game;

    #[test]
    fn a_game_has_the_colours_of_its_scenes() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("Cargo.toml"), "").unwrap();
        let assets = folder.path().join("assets");
        fs::create_dir_all(&assets).unwrap();
        let red = "bevy_color::color::Color::Srgba(bevy_color::srgba::Srgba { red: 1.0, green: 0.0, \
                   blue: 0.0, alpha: 1.0 })";
        let one = format!("#A\nx::Y {{ a: {red}, b: bevy_color::color::Color::Srgba(");
        fs::write(assets.join("one.bsn"), one).unwrap();
        let two = format!("#B\nx::Y {{ a: {red} }}\nM(\"materials/ff8800.gltf#Material0/std\")\n");
        fs::write(assets.join("two.bsn"), two).unwrap();
        let codes: Vec<_> = in_game(folder.path())
            .iter()
            .map(Colorize::to_hex)
            .collect();
        assert_eq!(codes, ["#FF0000", "#FF8800"]);
    }
}
