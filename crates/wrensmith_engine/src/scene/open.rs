// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The scenes that are open, how each one stands, and what the app hears about them.
//!
//! The app does not use `wrensmith_desk` yet, which has this too. A repair here belongs there as well, and this goes when
//! the app uses it.

use std::collections::VecDeque;

use bevy::ecs::change_detection::{DetectChangesMut, Mut};
use bevy::ecs::resource::Resource;
use bevy::ecs::world::World;
use wrensmith_link::engine::Link;
use wrensmith_link::message::{
    Event, PathInProject, SceneChanges, SceneFile, SceneState, SceneText, StepNumber, ThingNumber,
    ThingParts,
};
use wrensmith_project::ProjectPath;
use wrensmith_scene::{Changes, Done, OpenScene, ThingId};

use super::problems::Problems;
use super::shown;
use crate::gaze::{self, Kept};
use crate::pace::Redraw;
use crate::select::Selected;
use crate::tools;

/// The most things that one event names. After more, the app reads the scene again.
const MOST_NAMED: usize = 10_000;

/// The most events that wait for an app that is busy.
const MOST_WAITING: usize = 64;

/// The scenes that are open. All of them have their list of undo, and one is in the view.
#[derive(Default, Resource)]
pub(crate) struct Scenes {
    all: Vec<Opened>,
    shown: Option<PathInProject>,
    waiting: VecDeque<Event>,
}

/// A scene that is open.
#[derive(Debug)]
pub(crate) struct Opened {
    pub(crate) path: PathInProject,
    pub(crate) place: ProjectPath,
    pub(crate) scene: OpenScene,
    /// What was seen at its file.
    pub(crate) file: SceneFile,
    /// Whether its unsaved edits are from before a crash.
    pub(crate) came_back: bool,
}

impl Opened {
    pub(crate) fn state(&self) -> SceneState {
        let number = |step: wrensmith_scene::StepId| StepNumber(step.number());
        let mut state = SceneState::new(self.scene.revision());
        let things = self.scene.document().all_things().len();
        state.things = u32::try_from(things).unwrap_or(u32::MAX);
        state.is_unsaved = self.scene.has_unsaved_edits();
        state.undo = self.scene.next_undo().map(number);
        state.redo = self.scene.next_redo().map(number);
        state.file = self.file;
        state.came_back = self.came_back;
        state
    }
}

impl Scenes {
    pub(crate) fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &Opened> {
        self.all.iter()
    }

    pub(crate) fn get(&self, scene: &PathInProject) -> Option<&Opened> {
        self.all.iter().find(|opened| opened.path == *scene)
    }

    /// Returns the scene in the view.
    pub(crate) fn shown(&self) -> Option<&PathInProject> {
        self.shown.as_ref()
    }

    /// Returns the scene of a file, by whatever name it is open.
    pub(crate) fn at(&self, place: &ProjectPath) -> Option<&Opened> {
        let mut all = self.all.iter();
        all.find(|opened| opened.place.absolute() == place.absolute())
    }

    fn get_mut(&mut self, scene: &PathInProject) -> Option<&mut Opened> {
        self.all.iter_mut().find(|opened| opened.path == *scene)
    }

    /// Plans to tell the app what is different in a scene.
    fn tell_later(&mut self, scene: &PathInProject, changes: SceneChanges) {
        let Some(state) = self.get(scene).map(Opened::state) else {
            return;
        };
        let mut changes = changes;
        if self.waiting.len() >= MOST_WAITING {
            self.waiting.retain(|event| {
                !matches!(event, Event::SceneChanged { scene: other, .. } if other == scene)
            });
            changes = SceneChanges::everything();
        }
        self.waiting.push_back(Event::SceneChanged {
            scene: scene.clone(),
            changes,
            state,
        });
    }

    /// Gives the app as many events as it takes now.
    pub(crate) fn tell(&mut self, link: &Link) {
        while let Some(event) = self.waiting.front() {
            if link.tell(event.clone()).is_err() {
                return;
            }
            self.waiting.pop_front();
        }
    }
}

/// Opens a scene and puts it in the view.
pub(crate) fn add(world: &mut World, opened: Opened) {
    let path = opened.path.clone();
    let mut scenes = world.resource_mut::<Scenes>();
    scenes.all.retain(|other| other.path != path);
    scenes.all.push(opened);
    put_in_view(world, &path);
    let mut scenes = world.resource_mut::<Scenes>();
    scenes.tell_later(&path, SceneChanges::everything());
}

/// Puts a scene in the view that is open already. Returns false when it is not open.
pub(crate) fn show_open(world: &mut World, path: &PathInProject) -> bool {
    let scenes = world.resource::<Scenes>();
    if scenes.get(path).is_none() {
        return false;
    }
    if scenes.shown.as_ref() == Some(path) {
        world.resource_scope(|world, scenes: Mut<Scenes>| {
            if let Some(opened) = scenes.get(path) {
                shown::tell_again(world, path, opened.scene.document());
            }
        });
    } else {
        put_in_view(world, path);
    }
    true
}

/// Makes some things of the scene in the view again, because a file that they need was read.
pub(super) fn show_again(world: &mut World, things: &[ThingId]) {
    world.resource_scope(|world, scenes: Mut<Scenes>| {
        let shown = scenes.shown.as_ref().and_then(|path| scenes.get(path));
        if let Some(opened) = shown {
            shown::make_again(world, &opened.path, opened.scene.document(), things);
            world.resource_mut::<Redraw>().ask();
        }
    });
}

fn put_in_view(world: &mut World, path: &PathInProject) {
    tools::let_go(world);
    gaze::keep(world);
    let old = world.resource_mut::<Scenes>().shown.replace(path.clone());
    if old.is_some() {
        shown::take(world);
    }
    world.resource_scope(|world, scenes: Mut<Scenes>| {
        if let Some(opened) = scenes.get(path) {
            shown::show(world, path, opened.scene.document());
        }
    });
    gaze::bring_back(world, path);
}

/// Closes a scene with its unsaved edits, and returns it.
pub(crate) fn close(world: &mut World, path: &PathInProject) -> Option<Opened> {
    let mut scenes = world.resource_mut::<Scenes>();
    let at = scenes.all.iter().position(|opened| opened.path == *path)?;
    let is_shown = scenes.shown.as_ref() == Some(path);
    let closed = scenes.all.remove(at);
    if is_shown {
        tools::let_go(world);
    }
    world.resource_mut::<Selected>().close(path);
    world.resource_mut::<Kept>().close(path);
    let mut scenes = world.resource_mut::<Scenes>();
    scenes
        .waiting
        .retain(|event| !matches!(event, Event::SceneChanged { scene, .. } if scene == path));
    if scenes.shown.as_ref() == Some(path) {
        scenes.shown = None;
        shown::take(world);
    }
    Some(closed)
}

/// Closes every scene, and returns them.
pub(crate) fn close_all(world: &mut World) -> Vec<Opened> {
    tools::let_go(world);
    let old = std::mem::take(&mut *world.resource_mut::<Scenes>());
    *world.resource_mut::<Selected>() = Selected::default();
    *world.resource_mut::<Kept>() = Kept::default();
    if old.shown.is_some() {
        shown::take(world);
    }
    old.all
}

/// Changes a scene, lets the view follow, and tells the app. Returns nothing when the scene is not
/// open.
///
/// `change` returns what is different in the scene, or an error when it is as it was. How the scene
/// stands can be different in both cases.
pub(crate) fn edit<T, E>(
    world: &mut World,
    path: &PathInProject,
    change: impl FnOnce(&mut Opened) -> Result<(T, Changes), E>,
) -> Option<Result<T, E>> {
    // Whoever follows the scenes draws again when they change, and a save changes nothing to see.
    // NOTE: bevy_ecs 0.20.1, `World::try_resource_scope`: it puts the resource back as a new one, so
    // the scenes count as changed after each one.
    let mut scenes = world.resource_mut::<Scenes>();
    let scenes = scenes.bypass_change_detection();
    let is_shown = scenes.shown.as_ref() == Some(path);
    let opened = scenes.get_mut(path)?;
    let before = opened.state();
    let done = change(opened);
    let is_different = opened.state() != before;
    let (answer, changes) = match done {
        Ok((answer, changes)) => (Ok(answer), changes),
        Err(error) => (Err(error), Changes::default()),
    };
    if changes.is_empty() {
        if is_different {
            scenes.tell_later(path, to_message(changes));
        }
        return Some(answer);
    }
    if is_shown {
        world.resource_scope(|world, scenes: Mut<Scenes>| {
            if let Some(opened) = scenes.get(path) {
                shown::follow(world, path, opened.scene.document(), &changes);
            }
        });
        world.resource_mut::<Redraw>().ask();
    }
    if !changes.removed.is_empty() {
        let mut selected = world.resource_mut::<Selected>();
        selected.forget(path, &changes.removed);
    }
    // This also marks the scenes as changed.
    let mut scenes = world.resource_mut::<Scenes>();
    scenes.tell_later(path, to_message(changes));
    Some(answer)
}

/// Splits what an edit did into its step and its changes.
pub(crate) fn split_done(done: Done) -> (Option<StepNumber>, Changes) {
    let step = done.step.map(|step| StepNumber(step.number()));
    (step, done.changes)
}

fn to_message(changes: Changes) -> SceneChanges {
    let numbers = |things: Vec<ThingId>| -> Vec<ThingNumber> {
        let numbers = things.into_iter().map(|thing| ThingNumber(thing.number()));
        numbers.collect()
    };
    let lists = [&changes.added, &changes.moved, &changes.removed];
    let count = lists.iter().map(|list| list.len()).sum::<usize>();
    if count.saturating_add(changes.parts.len()) > MOST_NAMED {
        return SceneChanges::everything();
    }
    let mut message = SceneChanges::default();
    message.added = numbers(changes.added);
    message.moved = numbers(changes.moved);
    message.removed = numbers(changes.removed);
    let parts = changes.parts.into_iter().map(|parts| ThingParts {
        thing: ThingNumber(parts.thing.number()),
        keys: parts.keys.into_iter().map(SceneText::from).collect(),
    });
    message.parts = parts.collect();
    message
}

/// Adds a problem of a scene that has to do with its file or its list of undo.
pub(crate) fn tell_problem(
    world: &mut World,
    path: &PathInProject,
    trouble: wrensmith_link::Trouble,
) {
    let mut problems = world.resource_mut::<Problems>();
    problems.add_of(path, trouble);
}

/// Opens a scene that has no file.
#[cfg(test)]
pub(crate) fn opened(path: &PathInProject, text: &str) -> Opened {
    let project = wrensmith_project::ProjectRoot::open(std::env::temp_dir());
    let place = path.resolve(&project.expect("a folder")).expect("a place");
    Opened {
        path: path.clone(),
        place,
        scene: super::read::parse(text).unwrap_or_else(|error| panic!("{error:?}")),
        file: SceneFile::Known,
        came_back: false,
    }
}
