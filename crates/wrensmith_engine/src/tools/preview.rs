// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A drag of a handle in a scene that the app holds.
//!
//! The things move in the picture only. The app asks where they are, makes one edit of the last answer,
//! and says when that is done. Nothing moves before the app asked, because it says whether the press may
//! move something, and whether that is a copy.

use bevy::app::App;
use bevy::ecs::resource::Resource;
use bevy::ecs::world::World;
use wrensmith_link::message::{
    Dragged, FollowDrag, InputNumber, PathInProject, SelectHow, ThingNumber,
};
use wrensmith_scene::ThingId;

use super::hand::{self, Hand};
use super::handles;
use super::shift::{Aside, Group, Shift};
use crate::pace::Redraw;
use crate::scene;
use crate::select::{self, Selected};

pub(super) fn add_to(app: &mut App) {
    app.init_resource::<Previews>();
}

/// The drags that the app did not end yet.
#[derive(Debug, Default, Resource)]
pub(crate) struct Previews {
    /// The last input with a button.
    press: InputNumber,
    /// The one that goes on.
    now: Option<Preview>,
    /// Those before. The person let go, and the edits are on their way.
    over: Vec<Preview>,
}

/// The most drags that wait for the app. It ends each one that it knows.
const MOST: usize = 8;

#[derive(Debug)]
struct Preview {
    press: InputNumber,
    scene: PathInProject,
    group: Group,
    moves: Moves,
    /// What the person did with the handles. Nothing before the first move.
    by: Option<Shift>,
    /// What the app knows.
    told: Option<Shift>,
    is_called_off: bool,
    /// Whether the picture has the things elsewhere than the scene.
    is_shown: bool,
}

impl Preview {
    /// Shows the things where the handles are. Returns whether that is something new.
    fn show(&mut self, world: &mut World) -> bool {
        let Some((group, by)) = self.moved() else {
            return false;
        };
        let is_new = group.show(world, by);
        self.is_shown |= is_new;
        is_new
    }

    /// Returns the things that move in the picture, and how.
    fn moved(&self) -> Option<(&Group, Shift)> {
        let is_shown = !self.is_called_off && !matches!(self.moves, Moves::Nothing);
        Some((&self.group, self.by.filter(|_| is_shown)?))
    }
}

/// What moves in the picture.
#[derive(Debug)]
enum Moves {
    /// Nothing, because the app did not say it yet.
    Nothing,
    /// The things that were selected.
    Things,
    /// Copies of them. The others were selected before.
    Copies(Vec<ThingId>),
}

impl Previews {
    fn find(&mut self, press: InputNumber) -> Option<&mut Preview> {
        let mut all = self.now.iter_mut().chain(&mut self.over);
        all.find(|preview| preview.press == press)
    }

    /// Returns what the drags move in the picture.
    fn moved(&self) -> impl Iterator<Item = (&Group, Shift)> {
        let all = self.over.iter().chain(&self.now);
        all.filter_map(Preview::moved)
    }
}

/// Notes the input with a button that Bevy hears next.
pub(crate) fn note_press(world: &mut World, press: InputNumber) {
    if let Some(mut previews) = world.get_resource_mut::<Previews>() {
        previews.press = press;
    }
}

pub(super) fn goes_on(world: &World) -> bool {
    world.resource::<Previews>().now.is_some()
}

/// Moves the things in the picture as the handles went.
pub(super) fn follow(world: &mut World, is_active: bool) {
    if !is_active {
        let_go(world);
        return;
    }
    let preview = world.resource_mut::<Previews>().now.take();
    let Some(mut preview) = preview.or_else(|| begin(world)) else {
        return;
    };
    if let Some(by) = handles::pulled(world)
        && (preview.by.is_some() || !by.is_nothing())
    {
        preview.by = Some(by);
    }
    if preview.show(world) {
        handles::place_again(world);
        world.resource_mut::<Redraw>().ask();
    }
    world.resource_mut::<Previews>().now = Some(preview);
}

fn begin(world: &mut World) -> Option<Preview> {
    let scene = scene::in_view(world)?.clone();
    let things = world.resource::<Selected>().of(&scene).to_vec();
    let group = start_of(world, &scene, &things)?;
    Some(Preview {
        press: world.resource::<Previews>().press,
        scene,
        group,
        moves: Moves::Nothing,
        by: None,
        told: None,
        is_called_off: false,
        is_shown: false,
    })
}

/// Gathers things for a drag, and shows them where it begins.
fn start_of(world: &mut World, scene: &PathInProject, things: &[ThingId]) -> Option<Group> {
    scene::put_back(world, scene, things);
    show_again(world);
    Group::of(world, things, &aside(world))
}

/// Returns where the drags have things whose edits are on their way.
pub(super) fn aside(world: &World) -> Aside {
    let mut aside = Aside::new();
    for (group, by) in world.resource::<Previews>().moved() {
        group.note(world, by, &mut aside);
    }
    aside
}

/// Shows once more what the drags move in the picture.
fn show_again(world: &mut World) {
    let mut previews = std::mem::take(&mut *world.resource_mut::<Previews>());
    for preview in previews.over.iter_mut().chain(&mut previews.now) {
        preview.show(world);
    }
    *world.resource_mut::<Previews>() = previews;
}

/// Ends a drag where it is. The things stay there in the picture until the app says that its edit is done.
pub(super) fn let_go(world: &mut World) {
    let mut previews = world.resource_mut::<Previews>();
    let now = previews.now.take();
    previews.over.extend(now);
    if previews.over.len() > MOST {
        let mut oldest = previews.over.remove(0);
        put_back(world, &mut oldest);
    }
}

/// Takes a drag back that goes on.
pub(super) fn call_off(world: &mut World) {
    let Some(mut preview) = world.resource_mut::<Previews>().now.take() else {
        return;
    };
    preview.is_called_off = true;
    put_back(world, &mut preview);
    world.resource_mut::<Previews>().over.push(preview);
}

/// Lets the picture show what the scene has, and selects what was selected before there were copies.
fn put_back(world: &mut World, preview: &mut Preview) {
    if std::mem::take(&mut preview.is_shown) {
        let things: Vec<ThingId> = preview.group.things().collect();
        scene::put_back(world, &preview.scene, &things);
        // Another drag can have moved the same things on.
        show_again(world);
    }
    if preview.is_called_off
        && let Moves::Copies(before) = std::mem::replace(&mut preview.moves, Moves::Nothing)
    {
        select::select(world, &preview.scene, before, SelectHow::Only);
    }
}

/// Lets the picture show what the scene has, because the app is done with a drag.
pub(crate) fn end_drag(world: &mut World, press: InputNumber) {
    let now = world.resource::<Previews>().now.as_ref();
    if now.is_some_and(|now| now.press == press) {
        // The app ended it and not the person, for example because another scene comes to the front.
        hand::let_go(world);
        let_go(world);
    }
    let over = &mut world.resource_mut::<Previews>().over;
    if let Some(at) = over.iter().position(|preview| preview.press == press) {
        let mut preview = over.remove(at);
        put_back(world, &mut preview);
    }
}

/// Returns what is new since a press, or nothing when the app has to wait for it.
pub(crate) fn news(world: &mut World, question: &FollowDrag) -> Option<Dragged> {
    let Some(hand) = world.get_resource::<Hand>() else {
        return Some(Dragged::Nothing {});
    };
    let is_held = matches!(hand, Hand::Handles(_));
    let mut previews = world.resource_mut::<Previews>();
    let press = previews.press;
    let Some(preview) = previews.find(question.press) else {
        // The press can be on its way to the handles.
        let can_come = question.press > press || (question.press == press && is_held);
        return (!can_come).then_some(Dragged::Nothing {});
    };
    if preview.is_called_off || preview.scene != question.scene {
        return Some(Dragged::Nothing {});
    }
    if matches!(preview.moves, Moves::Nothing) {
        if !question.with_copies {
            preview.moves = Moves::Things;
            world.resource_mut::<Redraw>().ask();
        } else if let Some(copies) = &question.copies {
            take_copies(world, question.press, copies);
        }
    }
    let mut previews = world.resource_mut::<Previews>();
    let is_over = previews.now.as_ref().map(|now| now.press) != Some(question.press);
    let preview = previews.find(question.press)?;
    if preview.is_called_off {
        return Some(Dragged::Nothing {});
    }
    let Some(by) = preview.by else {
        return is_over.then_some(Dragged::Nothing {});
    };
    if matches!(preview.moves, Moves::Nothing) {
        let things = preview.group.things();
        let things = things.map(|thing| ThingNumber(thing.number())).collect();
        return Some(Dragged::Copy { things });
    }
    let is_new = preview.told != Some(by);
    preview.told = Some(by);
    match (is_over, is_new) {
        (true, _) => Some(Dragged::LetGo {
            places: preview.group.places(by),
        }),
        (false, true) => Some(Dragged::To {
            places: preview.group.places(by),
        }),
        (false, false) => None,
    }
}

/// Lets copies move from here on, which the app made. The things stay where they are.
fn take_copies(world: &mut World, press: InputNumber, copies: &[ThingNumber]) {
    let copies = copies.iter().map(|thing| ThingId::from_number(thing.0));
    let copies: Vec<ThingId> = copies.collect();
    let mut previews = world.resource_mut::<Previews>();
    let Some(scene) = previews.find(press).map(|preview| preview.scene.clone()) else {
        return;
    };
    let group = start_of(world, &scene, &copies);
    let mut previews = world.resource_mut::<Previews>();
    let Some(preview) = previews.find(press) else {
        return;
    };
    let Some(group) = group else {
        // There is nothing to move, and the first ones have to stay.
        preview.is_called_off = true;
        return;
    };
    preview.group = group;
    let before = world.resource::<Selected>().of(&scene).to_vec();
    if let Some(preview) = world.resource_mut::<Previews>().find(press) {
        preview.moves = Moves::Copies(before);
    }
    select::select(world, &scene, copies, SelectHow::Only);
    world.resource_mut::<Redraw>().ask();
}
