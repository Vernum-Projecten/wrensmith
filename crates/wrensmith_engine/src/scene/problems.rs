// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What is wrong with a scene and its files, for the user. None of it goes to the log.

use std::collections::{BTreeSet, VecDeque};
use std::fmt;
use std::io;
use std::sync::Mutex;

use bevy::app::{App, Update};
use bevy::asset::io::AssetReaderError;
use bevy::asset::{
    AssetLoadError, AssetPath, AssetServer, UntypedAssetId, UntypedAssetLoadFailedEvent,
};
use bevy::ecs::change_detection::{Res, ResMut};
use bevy::ecs::message::MessageReader;
use bevy::ecs::resource::Resource;
use tracing::field::{Field, Visit};
use tracing::{Level, Subscriber, warn};
use tracing_subscriber::Layer;
use tracing_subscriber::filter::FilterFn;
use tracing_subscriber::layer::Context;
use tracing_subscriber::registry::LookupSpan;
use wrensmith_link::engine::Link;
use wrensmith_link::message::{Event, PathInProject, ReasonCode};
use wrensmith_project::PathError;

use super::document::describe;
use super::files::name_of;
use super::limits::Beyond;
use super::refused::NO_WORLDS;
use crate::pace::Redraw;
use crate::trouble::Trouble;

/// The most problems of one scene. After so many, the user knows enough.
const MOST: usize = 100;

/// How many rounds Bevy has to let go of the files of the scene before. It takes two.
const LETS_GO: u8 = 4;

pub(super) fn add_to(app: &mut App) {
    app.init_resource::<Problems>()
        .add_systems(Update, note_missing_files);
}

/// The problems that wait for the app. Each one is told once for a scene.
#[derive(Default, Resource)]
pub(crate) struct Problems {
    known: BTreeSet<(Option<PathInProject>, String)>,
    /// The ones of the scene in the view, for when somebody opens it again.
    told: Vec<Event>,
    waiting: VecDeque<Event>,
    /// The files that Bevy could not load. It tells that once, and keeps the ones that the next
    /// scene uses too.
    failed: Vec<(UntypedAssetId, Option<PathInProject>, Trouble)>,
    /// After so many rounds, Bevy has let go of what only the scene before used.
    rounds: u8,
    /// Whether one of `failed` was not told for this scene yet.
    has_new: bool,
    /// Whether the user knows that there are more.
    has_more: bool,
    scene: Option<PathInProject>,
}

impl Problems {
    pub(crate) fn add(&mut self, file: Option<PathInProject>, trouble: Trouble) {
        let known = (file.clone(), trouble.text.clone());
        if self.known.contains(&known) {
            return;
        }
        if self.known.len() < MOST {
            self.known.insert(known);
            self.push(trouble.into_event(file, self.scene.clone()));
        } else if !std::mem::replace(&mut self.has_more, true) {
            let text = format!("There are more than {MOST} problems. These are the first ones.");
            let more = Trouble::new(ReasonCode::MoreProblems, text).with(&MOST.to_string());
            self.push(more.into_event(self.scene.clone(), self.scene.clone()));
        }
    }

    fn push(&mut self, event: Event) {
        self.told.push(event.clone());
        self.waiting.push_back(event);
    }

    /// Tells the problems of the scene in the view once more.
    pub(super) fn tell_again(&mut self) {
        let told = self.told.iter();
        let told = told.filter(|event| !self.waiting.contains(event));
        let told: Vec<Event> = told.cloned().collect();
        self.waiting.extend(told);
    }

    /// Lets the problems of an earlier scene be told again, because this scene has them too.
    pub(super) fn start_scene(&mut self, scene: &PathInProject) {
        self.known.clear();
        self.told.clear();
        self.has_more = false;
        self.rounds = LETS_GO;
        self.has_new = !self.failed.is_empty();
        self.scene = Some(scene.clone());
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

    /// As if the app took them all.
    #[cfg(test)]
    pub(super) fn forget_waiting(&mut self) {
        self.waiting.clear();
    }

    #[cfg(test)]
    pub(super) fn waiting(&self) -> impl Iterator<Item = &Event> {
        self.waiting.iter()
    }
}

fn note_missing_files(
    mut failures: MessageReader<UntypedAssetLoadFailedEvent>,
    mut problems: ResMut<Problems>,
    mut redraw: ResMut<Redraw>,
    server: Res<AssetServer>,
) {
    for failure in failures.read() {
        if let AssetLoadError::AssetReaderError(AssetReaderError::Io(error)) = &failure.error
            && Beyond::find(error) == Some(Beyond::NotWanted)
        {
            continue;
        }
        let path = failure.path.path().to_string_lossy();
        let file = file_of(&failure.path);
        let mut trouble = explain(&failure.error);
        warn!("a file of the scene cannot be used");
        // A path that leads nowhere in the project is only in the text.
        if file.is_none() {
            trouble.text = format!("{path}: {}", trouble.text);
            trouble = trouble.with(&path);
        }
        problems.failed.push((failure.id, file, trouble));
        problems.has_new = true;
    }
    if problems.rounds > 0 {
        // What failed until now can belong to the scene before.
        problems.rounds = problems.rounds.saturating_sub(1);
        if problems.has_new {
            redraw.ask();
        }
    }
    if problems.rounds == 0 && std::mem::take(&mut problems.has_new) {
        let mut failed = std::mem::take(&mut problems.failed);
        failed.retain(|(file, ..)| server.load_state(*file).is_failed());
        for (_, file, trouble) in &failed {
            problems.add(file.clone(), trouble.clone());
        }
        problems.failed = failed;
    }
}

/// Returns where a file of the scene is in the project.
pub(super) fn file_of(path: &AssetPath<'_>) -> Option<PathInProject> {
    PathInProject::try_from(name_of(path.path())).ok()
}

fn explain(error: &AssetLoadError) -> Trouble {
    match error {
        AssetLoadError::AssetReaderError(AssetReaderError::NotFound(_)) => Trouble::new(
            ReasonCode::FileMissing,
            "The scene uses this file, and it is not there.",
        ),
        AssetLoadError::AssetReaderError(AssetReaderError::Io(error)) => explain_reading(error),
        AssetLoadError::AssetLoaderError(error)
            if error.error().to_string().trim_end() == NO_WORLDS =>
        {
            Trouble::new(ReasonCode::WorldOfBevy, NO_WORLDS)
        }
        // The text of Bevy also names its own part that failed.
        AssetLoadError::AssetLoaderError(error) => {
            let error = error.error().to_string();
            broken(error.lines().next().unwrap_or_default())
        }
        AssetLoadError::MissingLabel { label, .. } => Trouble::new(
            ReasonCode::PartMissing,
            format!("The scene uses the part `{label}` of this file, and it has none."),
        )
        .with(label),
        AssetLoadError::MissingAssetLoader { .. }
        | AssetLoadError::MissingAssetLoaderForExtension(_)
        | AssetLoadError::MissingAssetLoaderForTypeName(_)
        | AssetLoadError::MissingAssetLoaderForTypeIdError(_) => Trouble::new(
            ReasonCode::FileOfUnknownKind,
            "The engine cannot read files of this kind.",
        ),
        error => broken(&describe(error)),
    }
}

fn explain_reading(error: &io::Error) -> Trouble {
    if let Some(beyond) = Beyond::find(error) {
        let mut trouble = beyond.explain();
        trouble.text = format!("The view leaves this file out. {}", trouble.text);
        return trouble;
    }
    let outside = error.get_ref().and_then(|error| error.downcast_ref());
    if let Some(PathError::Outside(_)) = outside {
        let text = format!("The scene uses this file, and it may not: {error}.");
        return Trouble::new(ReasonCode::FileOutside, text);
    }
    let why = describe(error);
    let text = format!("The scene uses this file, and the system does not give it: {why}.");
    Trouble::new(ReasonCode::FileRefused, text).with(&why)
}

fn broken(why: &str) -> Trouble {
    let text = format!("This file cannot be read: {why}.");
    Trouble::new(ReasonCode::FileBroken, text).with(why)
}

/// What the reader of scenes says while it makes the things of a scene.
static WORDS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Catches the warnings of the reader of scenes, which has no other way to tell what it left out.
///
/// It writes them with the crate `log`, and `tracing-subscriber` hands those on. All that other
/// libraries write stays out, like in our own log.
#[derive(Debug)]
pub(crate) struct ReaderWords;

impl ReaderWords {
    pub(crate) fn listen<S>() -> impl Layer<S>
    where
        S: Subscriber + for<'a> LookupSpan<'a>,
    {
        Self.with_filter(FilterFn::new(|about| {
            *about.level() <= Level::WARN && about.target().starts_with("jackdaw_bsn")
        }))
    }
}

impl<S: Subscriber> Layer<S> for ReaderWords {
    fn on_event(&self, event: &tracing::Event<'_>, _: Context<'_, S>) {
        let mut message = Message::default();
        event.record(&mut message);
        if let Ok(mut words) = WORDS.lock()
            && words.len() <= MOST
        {
            words.push(message.0);
        }
    }
}

/// The text of a warning.
#[derive(Default)]
struct Message(String);

impl Visit for Message {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        if field.name() == "message" {
            self.0 = format!("{value:?}");
        }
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
