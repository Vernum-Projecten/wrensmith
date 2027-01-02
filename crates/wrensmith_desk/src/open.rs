// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The scenes that are open, and how each one stands.

use wrensmith_link::message::{
    PathInProject, SceneChanges, SceneFile, SceneState, SceneText, StepNumber, ThingNumber,
    ThingParts, UnixMillis,
};
use wrensmith_project::ProjectPath;
use wrensmith_scene::file::SceneName;
use wrensmith_scene::{Changes, OpenScene, StepId, ThingId};

use crate::copy::SceneCopy;
use crate::project::UnsavedScene;

/// The most things that one event names. After more, the app reads the scene again.
const MOST_NAMED: usize = 10_000;

/// The scenes that are open. All of them have their list of undo, and one is in front.
#[derive(Debug, Default)]
pub(crate) struct Scenes {
    all: Vec<Opened>,
    front: Option<PathInProject>,
}

/// A scene that is open.
#[derive(Debug)]
pub(crate) struct Opened {
    pub(crate) path: PathInProject,
    pub(crate) place: ProjectPath,
    pub(crate) scene: OpenScene,
    /// Tells it from an earlier time that the same file was open.
    pub(crate) number: u64,
    /// What was seen at its file.
    pub(crate) file: SceneFile,
    /// What its unsaved edits are kept under.
    pub(crate) kept_as: SceneName,
    /// Whether its unsaved edits are from before a crash.
    pub(crate) came_back: bool,
    /// When its file was written last.
    pub(crate) saved_at: Option<UnixMillis>,
}

impl Opened {
    /// Returns the scene as one that somebody has to be asked about, when it has unsaved edits.
    pub(crate) fn unsaved(&self) -> Option<UnsavedScene> {
        self.scene.has_unsaved_edits().then(|| UnsavedScene {
            scene: self.path.clone(),
            opened: self.number,
            revision: self.scene.revision(),
        })
    }

    /// Returns what is known of its file. Undo can take out what another program wrote, and then it has changed.
    pub(crate) fn file(&self) -> SceneFile {
        if self.file == SceneFile::Known && self.scene.lacks_work_of_others() {
            SceneFile::Changed
        } else {
            self.file
        }
    }

    /// Takes the scene with its unsaved edits, to write it somewhere else. Nothing when it has none.
    pub(crate) fn copy(&self) -> Option<SceneCopy> {
        Some(SceneCopy {
            of: self.unsaved()?,
            text: self.scene.document().write(),
            goes_along: self.kept_as.goes_along(),
        })
    }

    pub(crate) fn state(&self) -> SceneState {
        let number = |step: StepId| StepNumber(step.number());
        let mut state = SceneState::new(self.scene.revision());
        let things = self.scene.document().count();
        state.things = u32::try_from(things).unwrap_or(u32::MAX);
        state.is_unsaved = self.scene.has_unsaved_edits();
        state.undo = self.scene.next_undo().map(number);
        state.redo = self.scene.next_redo().map(number);
        state.file = self.file();
        state.came_back = self.came_back;
        state.saved_at = self.saved_at;
        state
    }
}

impl Scenes {
    pub(crate) const fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &Opened> {
        self.all.iter()
    }

    pub(crate) fn get(&self, scene: &PathInProject) -> Option<&Opened> {
        self.all.iter().find(|opened| opened.path == *scene)
    }

    pub(crate) fn get_mut(&mut self, scene: &PathInProject) -> Option<&mut Opened> {
        self.all.iter_mut().find(|opened| opened.path == *scene)
    }

    /// Returns the scene of a file, by whatever name it is open.
    pub(crate) fn at(&self, place: &ProjectPath) -> Option<&Opened> {
        let mut all = self.all.iter();
        all.find(|opened| opened.place.absolute() == place.absolute())
    }

    /// Returns the scene in front, which the view shows.
    pub(crate) fn front(&self) -> Option<&Opened> {
        self.get(self.front.as_ref()?)
    }

    /// Opens a scene and puts it in front.
    pub(crate) fn add(&mut self, opened: Opened) {
        self.all.retain(|other| other.path != opened.path);
        self.front = Some(opened.path.clone());
        self.all.push(opened);
    }

    /// Puts a scene in front that is open already. Returns false when it is not open.
    pub(crate) fn put_in_front(&mut self, path: &PathInProject) -> bool {
        let is_open = self.get(path).is_some();
        if is_open {
            self.front = Some(path.clone());
        }
        is_open
    }

    /// Gives an open scene another path, at its place among the others.
    pub(crate) fn rename(
        &mut self,
        from: &PathInProject,
        to: &PathInProject,
        change: impl FnOnce(&mut Opened),
    ) {
        if let Some(opened) = self.get_mut(from) {
            opened.path = to.clone();
            change(opened);
        }
        if self.front.as_ref() == Some(from) {
            self.front = Some(to.clone());
        }
    }

    /// Closes a scene with its unsaved edits, and returns it.
    pub(crate) fn close(&mut self, path: &PathInProject) -> Option<Opened> {
        let at = self.all.iter().position(|opened| opened.path == *path)?;
        if self.front.as_ref() == Some(path) {
            self.front = None;
        }
        Some(self.all.remove(at))
    }
}

/// Says what an edit did, for the app.
pub(crate) fn to_message(changes: &Changes) -> SceneChanges {
    let numbers = |things: &[ThingId]| -> Vec<ThingNumber> {
        let numbers = things.iter().map(|thing| ThingNumber(thing.number()));
        numbers.collect()
    };
    let lists = [&changes.added, &changes.moved, &changes.removed];
    let count = lists.iter().map(|list| list.len()).sum::<usize>();
    if count.saturating_add(changes.parts.len()) > MOST_NAMED {
        return SceneChanges::everything();
    }
    let mut message = SceneChanges::default();
    message.added = numbers(&changes.added);
    message.moved = numbers(&changes.moved);
    message.removed = numbers(&changes.removed);
    let parts = changes.parts.iter().map(|parts| ThingParts {
        thing: ThingNumber(parts.thing.number()),
        keys: parts
            .keys
            .iter()
            .map(|key| SceneText::from(key.as_str()))
            .collect(),
    });
    message.parts = parts.collect();
    message
}
