// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What is selected in each scene that is open, how the pointer finds it, and how it shows.
//!
//! A selection is no edit. It belongs to the scene, so it is still there when another scene was in
//! the view meanwhile.

mod aims;
mod body;
mod coming;
mod hidden;
mod outline;
mod pick;
#[cfg(test)]
mod tests;
mod twin;
mod unseen;

use std::collections::{HashMap, HashSet, VecDeque};

use bevy::app::{App, Plugin};
use bevy::ecs::change_detection::{DetectChanges as _, Res};
use bevy::ecs::entity::Entity;
use bevy::ecs::resource::Resource;
use bevy::ecs::system::SystemParam;
use bevy::ecs::world::World;
use bevy::math::Vec2;
use wrensmith_link::engine::Link;
use wrensmith_link::message::{Event, PathInProject, SelectHow, Selection, ThingNumber};
use wrensmith_scene::{Document, ThingId};

use crate::pace::Redraw;
use crate::scene::{self, SceneCopy, ShownScene};
#[cfg(test)]
pub(crate) use aims::of as aims_of;
pub(crate) use aims::tell as tell_aims;
pub(crate) use body::{Bodies, Body};
pub(crate) use coming::Coming;
pub(crate) use hidden::HiddenOrLocked;
pub(crate) use outline::{COLOUR, DeepOutline, EDGE, LAYER, Outlined, scale_of};
pub(crate) use pick::{Mark, Marks, Picker, Surface};
pub(crate) use twin::Twin;
pub(crate) use unseen::tell as tell_unseen;

/// A click so near to the last one means the same place, in units of the interface.
const SAME_PLACE: f32 = 4.0;

/// Shows what is selected. It needs the part of Bevy that draws.
pub(crate) struct SelectPlugin;

impl Plugin for SelectPlugin {
    fn build(&self, app: &mut App) {
        hidden::add_to(app);
        outline::add_to(app);
        twin::add_to(app);
    }
}

/// What is selected.
#[derive(Debug, Default, Resource)]
pub(crate) struct Selected {
    scenes: HashMap<PathInProject, Vec<ThingId>>,
    /// The scenes whose selection the app does not know yet.
    waiting: VecDeque<PathInProject>,
    /// Where the last click was, and what it chose.
    clicked: Option<(Vec2, Option<ThingId>)>,
}

/// What is selected in the scene that is in the view.
#[derive(SystemParam)]
pub(crate) struct SelectedHere<'w> {
    selected: Res<'w, Selected>,
    apart: Res<'w, HiddenOrLocked>,
    copy: Res<'w, SceneCopy>,
    shown: Res<'w, ShownScene>,
}

impl SelectedHere<'_> {
    /// Whether it may be something else than before.
    pub(crate) fn is_changed(&self) -> bool {
        self.selected.is_changed() || self.apart.is_changed() || self.copy.is_changed()
    }

    /// Returns those that a person can see.
    pub(crate) fn entities(&self) -> impl Iterator<Item = Entity> {
        let scene = self.copy.shown();
        let things = scene.map(|scene| self.selected.of(scene));
        let things = things.into_iter().flatten();
        things
            .filter_map(|thing| self.shown.entity_of(*thing))
            .filter(|entity| !self.apart.is_hidden(*entity))
    }
}

impl Selected {
    /// Returns what is selected in a scene. The last one was selected last.
    pub(crate) fn of(&self, scene: &PathInProject) -> &[ThingId] {
        self.scenes.get(scene).map_or(&[], Vec::as_slice)
    }

    /// Changes what is selected in a scene. Things that are not in it have no place here.
    fn change(&mut self, scene: &PathInProject, things: Vec<ThingId>, how: SelectHow) -> bool {
        let old = self.of(scene);
        let named: HashSet<ThingId> = things.iter().copied().collect();
        let without = || old.iter().filter(|thing| !named.contains(*thing)).copied();
        let new: Vec<ThingId> = match how {
            SelectHow::OnlyIfNew if named.iter().any(|thing| old.contains(thing)) => return false,
            SelectHow::Only | SelectHow::OnlyIfNew => once_each(things),
            SelectHow::Remove => without().collect(),
            SelectHow::Switch => {
                let had: HashSet<ThingId> = old.iter().copied().collect();
                let more = once_each(things).into_iter();
                without()
                    .chain(more.filter(|thing| !had.contains(thing)))
                    .collect()
            }
            // The named ones come last, also those that were selected already.
            _ => without().chain(once_each(things)).collect(),
        };
        self.set(scene, new)
    }

    fn set(&mut self, scene: &PathInProject, new: Vec<ThingId>) -> bool {
        if self.of(scene) == new {
            return false;
        }
        self.scenes.insert(scene.clone(), new);
        if !self.waiting.contains(scene) {
            self.waiting.push_back(scene.clone());
        }
        true
    }

    /// Forgets things that are gone.
    pub(crate) fn forget(&mut self, scene: &PathInProject, gone: &[ThingId]) {
        if gone.is_empty() || self.of(scene).is_empty() {
            return;
        }
        let gone: HashSet<ThingId> = gone.iter().copied().collect();
        let left = self.of(scene).iter().filter(|thing| !gone.contains(*thing));
        let left = left.copied().collect();
        self.set(scene, left);
    }

    /// Forgets what is not in a scene any more.
    pub(crate) fn keep_those_in(&mut self, scene: &PathInProject, document: &Document) {
        let things = self.of(scene).iter().copied();
        let gone: Vec<ThingId> = things
            .filter(|thing| document.thing(*thing).is_none())
            .collect();
        self.forget(scene, &gone);
    }

    /// Whether there is something to forget about a scene.
    pub(crate) fn knows(&self, scene: &PathInProject) -> bool {
        self.scenes.contains_key(scene) || self.waiting.contains(scene)
    }

    /// Forgets a scene that is closed.
    pub(crate) fn close(&mut self, scene: &PathInProject) {
        self.scenes.remove(scene);
        self.waiting.retain(|other| other != scene);
    }

    /// Returns the selection of a scene for the app.
    pub(crate) fn message(&self, scene: &PathInProject) -> Selection {
        let things = self.of(scene).iter();
        Selection::new(things.map(|thing| ThingNumber(thing.number())).collect())
    }

    /// Tells the app what else is selected, as far as it takes news now.
    pub(crate) fn tell(&mut self, link: &Link) {
        while let Some(scene) = self.waiting.front() {
            let event = Event::SelectionChanged {
                scene: scene.clone(),
                selection: self.message(scene),
            };
            if link.tell(event).is_err() {
                return;
            }
            self.waiting.pop_front();
        }
    }
}

/// Keeps the first of each.
fn once_each(things: Vec<ThingId>) -> Vec<ThingId> {
    let mut seen = HashSet::with_capacity(things.len());
    let mut things = things;
    things.retain(|thing| seen.insert(*thing));
    things
}

/// Selects things of a scene that is open.
pub(crate) fn select(
    world: &mut World,
    scene: &PathInProject,
    things: Vec<ThingId>,
    how: SelectHow,
) {
    let mut selected = world.resource_mut::<Selected>();
    if selected.change(scene, things, how) {
        world.resource_mut::<Redraw>().ask();
    }
}

/// Returns every thing that a person can reach with the mouse. In a scene that is not in the view that is each one.
pub(crate) fn all(world: &World, scene: &PathInProject, document: &Document) -> Vec<ThingId> {
    let mut things = document.all_things();
    if scene::in_view(world) == Some(scene) {
        things.retain(|thing| !is_hidden_or_locked(world, *thing));
    }
    things
}

/// Whether a thing of the scene in the view is hidden or locked.
pub(crate) fn is_hidden_or_locked(world: &World, thing: ThingId) -> bool {
    let entity = world.resource::<ShownScene>().entity_of(thing);
    entity.is_some_and(|entity| world.resource::<HiddenOrLocked>().has(entity))
}

/// Finds the nearest thing at a place in the view, given in units of the interface.
pub(crate) fn thing_at(world: &mut World, at: Vec2) -> Option<ThingId> {
    let found = world.run_system_cached_with(pick::things_at, at);
    found.ok()?.first().copied()
}

/// Whether a thing of the scene in the view is locked.
pub(crate) fn is_locked(world: &World, thing: ThingId) -> bool {
    let entity = world.resource::<ShownScene>().entity_of(thing);
    entity.is_some_and(|entity| world.resource::<HiddenOrLocked>().is_locked(entity))
}

/// Selects what is at a place in the view, given in units of the interface.
///
/// The same place once more finds what is behind the thing that is selected there.
pub(crate) fn select_at(world: &mut World, at: Vec2, how: SelectHow) {
    let Some(scene) = scene::in_view(world).cloned() else {
        return;
    };
    let found = world.run_system_cached_with(pick::things_at, at);
    let found = found.unwrap_or_default();
    let mut selected = world.resource_mut::<Selected>();
    let is_known = |thing: &ThingId| selected.of(&scene).contains(thing);
    let last = selected.clicked;
    let last = last.filter(|(last, _)| last.distance(at) <= SAME_PLACE);
    // A person points at the nearest one, or at the one that their clicks at this place went on to.
    let is_meant = |thing: &ThingId| found.contains(thing) && is_known(thing);
    let chosen = last.and_then(|(_, chosen)| chosen);
    if how == SelectHow::OnlyIfNew
        && (found.first().is_some_and(is_known) || chosen.as_ref().is_some_and(is_meant))
    {
        return;
    }
    // Whoever looks for what is there, to add it or for a menu, clicked nothing yet.
    let is_same = how == SelectHow::Only && last.is_some();
    let before = match selected.of(&scene) {
        [only] if is_same => found.iter().position(|thing| thing == only),
        _ => None,
    };
    let next = before.map_or(0, |before| before.saturating_add(1));
    let next = found.get(next).or_else(|| found.first()).copied();
    if how == SelectHow::Only {
        selected.clicked = Some((at, next));
    }
    select(world, &scene, next.into_iter().collect(), how);
}

/// Selects what has its middle between two corners in the view.
pub(crate) fn select_between(world: &mut World, corners: (Vec2, Vec2), how: SelectHow) {
    let Some(scene) = scene::in_view(world).cloned() else {
        return;
    };
    let found = world.run_system_cached_with(pick::things_between, corners);
    select(world, &scene, found.unwrap_or_default(), how);
}
