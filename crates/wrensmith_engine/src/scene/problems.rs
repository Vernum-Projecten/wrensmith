// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What is wrong with a scene and its files, for the user. None of it goes to the log.

use std::collections::{BTreeSet, VecDeque};
use std::io::ErrorKind;
use std::sync::Mutex;

use bevy::app::{App, Update};
use bevy::asset::io::AssetReaderError;
use bevy::asset::{AssetLoadError, AssetPath, UntypedAssetLoadFailedEvent};
use bevy::ecs::change_detection::ResMut;
use bevy::ecs::message::MessageReader;
use bevy::ecs::resource::Resource;
use log::{Level, LevelFilter, Log, Metadata, Record};
use tracing::warn;
use wrensmith_link::engine::Link;
use wrensmith_link::message::{Event, PathInProject, Text};

use super::document::describe;
use super::files::ASSETS;
use super::refused::NO_WORLDS;

/// The most problems of one scene. After so many, the user knows enough.
const MOST: usize = 100;

pub(super) fn add_to(app: &mut App) {
    app.init_resource::<Problems>()
        .add_systems(Update, note_missing_files);
}

/// The problems that wait for the app. Each one is told once for a scene.
#[derive(Default, Resource)]
pub(crate) struct Problems {
    known: BTreeSet<(Option<PathInProject>, String)>,
    waiting: VecDeque<Event>,
}

impl Problems {
    pub(crate) fn add(&mut self, file: Option<PathInProject>, text: &str) {
        let is_new = self.known.len() < MOST && self.known.insert((file.clone(), text.to_owned()));
        if is_new {
            let text = Text::shortened(text);
            self.waiting.push_back(Event::Problem { file, text });
        }
    }

    /// Lets the problems of an earlier scene be told again, because this scene has them too.
    pub(super) fn start_scene(&mut self) {
        self.known.clear();
    }

    /// Gives the app as many as it takes now.
    pub(crate) fn tell(&mut self, link: &Link) {
        while let Some(event) = self.waiting.front() {
            if link.tell(event.clone()).is_err() {
                return;
            }
            self.waiting.pop_front();
        }
    }

    #[cfg(test)]
    pub(super) fn waiting(&self) -> impl Iterator<Item = &Event> {
        self.waiting.iter()
    }
}

fn note_missing_files(
    mut failures: MessageReader<UntypedAssetLoadFailedEvent>,
    mut problems: ResMut<Problems>,
) {
    for failure in failures.read() {
        let path = failure.path.path().to_string_lossy();
        let file = file_of(&failure.path);
        let text = explain(&failure.error);
        warn!("a file of the scene cannot be used");
        // A path that leads nowhere in the project is only in the text.
        let text = if file.is_none() {
            format!("{path}: {text}")
        } else {
            text
        };
        problems.add(file, &text);
    }
}

/// Returns where a file of the scene is in the project.
pub(super) fn file_of(path: &AssetPath<'_>) -> Option<PathInProject> {
    let path = path.path().to_string_lossy().replace('\\', "/");
    PathInProject::try_from(format!("{ASSETS}/{path}")).ok()
}

fn explain(error: &AssetLoadError) -> String {
    match error {
        AssetLoadError::AssetReaderError(AssetReaderError::NotFound(_)) => {
            "The scene uses this file, and it is not there.".to_owned()
        }
        AssetLoadError::AssetReaderError(AssetReaderError::Io(error))
            if error.kind() == ErrorKind::PermissionDenied =>
        {
            format!("The scene uses this file, and it may not: {error}.")
        }
        AssetLoadError::AssetReaderError(AssetReaderError::Io(error))
            if matches!(
                error.kind(),
                ErrorKind::FileTooLarge | ErrorKind::InvalidData
            ) =>
        {
            format!("The view leaves this file out. {error}")
        }
        AssetLoadError::AssetLoaderError(error)
            if error.error().to_string().trim_end() == NO_WORLDS =>
        {
            NO_WORLDS.to_owned()
        }
        // The text of Bevy also names its own part that failed.
        AssetLoadError::AssetLoaderError(error) => {
            let error = error.error().to_string();
            let reason = error.lines().next().unwrap_or_default();
            format!("This file cannot be read: {reason}.")
        }
        AssetLoadError::MissingLabel { label, .. } => {
            format!("The scene uses the part `{label}` of this file, and it has none.")
        }
        AssetLoadError::MissingAssetLoader { .. }
        | AssetLoadError::MissingAssetLoaderForExtension(_)
        | AssetLoadError::MissingAssetLoaderForTypeName(_)
        | AssetLoadError::MissingAssetLoaderForTypeIdError(_) => {
            "The engine cannot read files of this kind.".to_owned()
        }
        error => format!("This file cannot be read: {}", describe(error).as_str()),
    }
}

/// What the reader of scenes says while it makes the things of a scene.
static WORDS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Catches the warnings of the reader of scenes, which has no other way to tell what it left out.
///
/// It uses the crate `log`, as do other libraries. All of theirs stay out, like in our own log.
struct ReaderWords;

impl Log for ReaderWords {
    fn enabled(&self, about: &Metadata<'_>) -> bool {
        about.level() <= Level::Warn && about.target().starts_with("jackdaw_bsn")
    }

    fn log(&self, record: &Record<'_>) {
        if self.enabled(record.metadata())
            && let Ok(mut words) = WORDS.lock()
            && words.len() < MOST
        {
            words.push(record.args().to_string());
        }
    }

    fn flush(&self) {}
}

pub(crate) fn listen_to_the_reader() {
    if log::set_logger(&ReaderWords).is_ok() {
        log::set_max_level(LevelFilter::Warn);
    }
}

pub(super) fn forget_words_of_the_reader() {
    drop(words_of_the_reader());
}

pub(super) fn words_of_the_reader() -> Vec<String> {
    WORDS
        .lock()
        .map_or_else(|_| Vec::new(), |mut words| std::mem::take(&mut *words))
}
