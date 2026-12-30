// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use bevy::ecs::resource::Resource;
use bevy::ecs::world::World;
use wrensmith_link::message::PathInProject;

use super::document::Document;
use super::problems::Problems;
use super::shown;

/// The scenes that are open. The one in the view is somewhere else, see [`shown`].
#[derive(Default, Resource)]
pub(crate) struct Scenes {
    hidden: Vec<(PathInProject, Document)>,
    shown: Option<PathInProject>,
}

impl Scenes {
    pub(crate) fn is_empty(&self) -> bool {
        self.hidden.is_empty() && self.shown.is_none()
    }

    fn take_hidden(&mut self, scene: &PathInProject) -> Option<Document> {
        let at = self.hidden.iter().position(|(other, _)| other == scene)?;
        Some(self.hidden.remove(at).1)
    }
}

/// Opens a scene and puts it in the view.
pub(crate) fn add(world: &mut World, scene: &PathInProject, document: Document) {
    hide_shown(world);
    world.resource_mut::<Scenes>().shown = Some(scene.clone());
    shown::show(world, scene, document);
}

/// Puts a scene in the view that is open already. Returns false when it is not open.
pub(crate) fn show_open(world: &mut World, scene: &PathInProject) -> bool {
    let mut scenes = world.resource_mut::<Scenes>();
    if scenes.shown.as_ref() == Some(scene) {
        world.resource_mut::<Problems>().tell_again();
        return true;
    }
    let Some(document) = scenes.take_hidden(scene) else {
        return false;
    };
    add(world, scene, document);
    true
}

/// Closes a scene. Returns false when it is not open.
pub(crate) fn close(world: &mut World, scene: &PathInProject) -> bool {
    let mut scenes = world.resource_mut::<Scenes>();
    if scenes.shown.as_ref() == Some(scene) {
        scenes.shown = None;
        drop(shown::take(world));
        return true;
    }
    scenes.take_hidden(scene).is_some()
}

/// Closes every scene.
pub(crate) fn close_all(world: &mut World) {
    let old = std::mem::take(&mut *world.resource_mut::<Scenes>());
    if old.shown.is_some() {
        drop(shown::take(world));
    }
}

/// Takes the scene out of the view and keeps it open.
fn hide_shown(world: &mut World) {
    if let Some(path) = world.resource_mut::<Scenes>().shown.take() {
        let document = shown::take(world);
        let hidden = &mut world.resource_mut::<Scenes>().hidden;
        hidden.push((path, document));
    }
}
