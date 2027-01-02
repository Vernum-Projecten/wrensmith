// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What is wrong with a scene and its files, for the user. None of it goes to the log.

use std::collections::{BTreeSet, VecDeque};
use std::io;

use bevy::app::{App, Update};
use bevy::asset::io::AssetReaderError;
use bevy::asset::{
    AssetLoadError, AssetPath, AssetServer, UntypedAssetId, UntypedAssetLoadFailedEvent,
};
use bevy::ecs::change_detection::{Res, ResMut};
use bevy::ecs::message::MessageReader;
use bevy::ecs::resource::Resource;
use bevy::ecs::world::World;
use tracing::warn;
use wrensmith_link::Trouble;
use wrensmith_link::engine::Link;
use wrensmith_link::message::{Event, FolderFound, PathInProject, ReasonCode};
use wrensmith_loader::BsnLoaderError;
use wrensmith_place::{PathError, ProjectRoot, WrongFolder};

use super::explain::describe;
use super::files::{Files, name_of};
use super::limits::Beyond;
use super::refused::NO_WORLDS;
use crate::pace::Redraw;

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
    /// Adds a problem of the scene in front.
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

    /// Takes back a problem of the scene in front, because its cause is gone. It is told anew when that
    /// comes back.
    pub(super) fn take_back(&mut self, trouble: &Trouble) {
        if !self.known.remove(&(None, trouble.text.clone())) {
            return;
        }
        let problem = trouble.clone().into_event(None, self.scene.clone());
        self.waiting.retain(|event| *event != problem);
        self.push(trouble.is_gone(self.scene.clone()));
    }

    /// Takes back what was said about a file. The app forgets everything of this kind then, so the other files are told
    /// anew.
    fn file_is_over(&mut self, file: Option<PathInProject>, trouble: &Trouble) {
        if !self.known.remove(&(file, trouble.text.clone())) {
            return;
        }
        let gone = trouble.is_gone(self.scene.clone());
        for (_, file, other) in &self.failed {
            if other.is_gone(self.scene.clone()) == gone {
                self.known.remove(&(file.clone(), other.text.clone()));
                self.has_new = true;
            }
        }
        self.kind_is_over(trouble);
    }

    /// Takes back what is not in the view of a scene, because another scene in it changed.
    pub(super) fn scene_is_over(&mut self, scene: &PathInProject, told: &[Trouble]) {
        self.known.retain(|(file, _)| file.as_ref() != Some(scene));
        for trouble in told {
            self.kind_is_over(trouble);
        }
    }

    /// Takes back everything of a kind, also what the app did not take yet.
    fn kind_is_over(&mut self, trouble: &Trouble) {
        let gone = trouble.is_gone(self.scene.clone());
        self.waiting.retain(|event| match event {
            Event::Problem {
                scene,
                reason: Some(reason),
                ..
            } => {
                let of_it = Event::ProblemGone {
                    scene: scene.clone(),
                    reason: reason.code,
                };
                of_it != gone
            }
            event => *event != gone,
        });
        self.waiting.push_back(gone);
    }

    /// Tells the app something that belongs to no scene, or that was looked at already.
    pub(crate) fn push(&mut self, event: Event) {
        // The app did not take the same one yet, from before the scene was opened again.
        if !self.waiting.contains(&event) {
            self.waiting.push_back(event);
        }
    }

    /// Lets the problems of an earlier scene be told again, because this scene has them too.
    pub(super) fn start_scene(&mut self, scene: &PathInProject) {
        self.known.clear();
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

/// Tells the app when the folder of the project was not in its place. Any thread that opens a file can see that.
pub(crate) fn tell_about_the_folder(world: &mut World) {
    let project = world.resource::<Files>().project();
    for wrong in project.iter().flat_map(ProjectRoot::take_seen) {
        let found = match wrong {
            WrongFolder::Away => FolderFound::Nothing,
            WrongFolder::Another => FolderFound::Another,
        };
        let event = Event::FolderMissing { found };
        world.resource_mut::<Problems>().push(event);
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
        // A file that changed can be wrong in another way.
        let old = problems.failed.extract_if(.., |(id, ..)| *id == failure.id);
        for (_, file, old) in old.collect::<Vec<_>>() {
            problems.file_is_over(file, &old);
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
    if problems.rounds > 0 {
        return;
    }
    // Bevy forgets a file when nothing of the scene uses it any more.
    let failed = std::mem::take(&mut problems.failed).into_iter();
    let (failed, over): (Vec<_>, Vec<_>) =
        failed.partition(|(file, ..)| server.load_state(*file).is_failed());
    problems.failed = failed;
    for (_, file, trouble) in over {
        problems.file_is_over(file, &trouble);
        redraw.ask();
    }
    if std::mem::take(&mut problems.has_new) {
        let failed = std::mem::take(&mut problems.failed);
        for (_, file, trouble) in &failed {
            problems.add(file.clone(), trouble.clone());
        }
        problems.failed = failed;
    }
}

/// Returns where a file of the scene is in the project.
pub(crate) fn file_of(path: &AssetPath<'_>) -> Option<PathInProject> {
    PathInProject::try_from(name_of(path.path())).ok()
}

pub(crate) fn explain(error: &AssetLoadError) -> Trouble {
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
        AssetLoadError::AssetLoaderError(error)
            if let Some(BsnLoaderError::Circle(scene)) = error.error().downcast_ref() =>
        {
            let scene = name_of(scene.path());
            let text = format!("The scene {scene} is inside itself. A game shows nothing of it.");
            Trouble::new(ReasonCode::ScenesInCircle, text).with(&scene)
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
