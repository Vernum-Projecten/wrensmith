// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What this person added last. Our own things count in every project, and a file only in its own one.

use std::path::PathBuf;

use gpui_kit::{App, Task};
use wrensmith_link::message::PathInProject;
use wrensmith_project::Folders;
use wrensmith_project::ProjectRoot;
use wrensmith_project::trust::identity;
use wrensmith_project::used::UsedFile;

use super::Chosen;
use super::files::File;
use super::things::Thing;
use crate::{tasks, tools};

/// As many as a person sees without scrolling.
const MOST: usize = 8;

const EMPTY: &str = "Empty";

/// Returns the last ones that can come into this scene, the newest first. A file that is gone is not among them.
pub(super) fn read(game: Option<PathBuf>, scene: PathInProject, cx: &App) -> Task<Vec<Chosen>> {
    let Some(folders) = tools::folders(cx) else {
        return Task::ready(Vec::new());
    };
    let read = move || look(game, &scene, &folders);
    tasks::on_own_thread("the used things", read, cx)
}

/// Keeps one for the next time.
pub(super) fn remember(chosen: &Chosen, game: Option<PathBuf>, cx: &App) {
    let Some(folders) = tools::folders(cx) else {
        return;
    };
    let chosen = chosen.clone();
    let write = move || keep(&chosen, game, &folders);
    tasks::on_own_thread("the used things", write, cx).detach();
}

pub(super) fn look(game: Option<PathBuf>, scene: &PathInProject, folders: &Folders) -> Vec<Chosen> {
    let names = UsedFile::things(folders).read().unwrap_or_else(|error| {
        tracing::warn!(%error, "nobody knows which things were used");
        Vec::new()
    });
    let game = game.and_then(|game| ProjectRoot::open(&game).ok());
    let here = game.and_then(|game| Some((identity(&game)?, game)));
    let known = names.iter().filter_map(|name| {
        if let Some(own) = own(name) {
            return Some(own);
        }
        let (here, game) = here.as_ref()?;
        let path = name.strip_prefix(here.as_str())?.strip_prefix(' ')?;
        File::there(path, scene, game).map(Chosen::File)
    });
    known.take(MOST).collect()
}

pub(super) fn keep(chosen: &Chosen, game: Option<PathBuf>, folders: &Folders) {
    let name = match chosen {
        Chosen::Thing(thing) => format!("{thing:?}"),
        Chosen::Empty => EMPTY.to_owned(),
        Chosen::FlatCamera => return,
        Chosen::File(file) => {
            let game = game.and_then(|game| ProjectRoot::open(&game).ok());
            let Some(here) = game.and_then(|game| identity(&game)) else {
                return;
            };
            format!("{here} {}", file.path())
        }
    };
    if let Err(error) = UsedFile::things(folders).add(&name) {
        tracing::warn!(%error, "a used thing was not kept");
    }
}

fn own(name: &str) -> Option<Chosen> {
    if name == EMPTY {
        return Some(Chosen::Empty);
    }
    let mut all = Thing::ALL.into_iter();
    all.find(|thing| format!("{thing:?}") == name)
        .map(Chosen::Thing)
}
