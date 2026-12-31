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
use super::shift::{Group, Shift};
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
    /// The one before. The person let go, and the edit is on its way.
    over: Option<Preview>,
}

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
        let all = [&mut self.now, &mut self.over].into_iter().flatten();
        all.into_iter().find(|preview| preview.press == press)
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
    if let Some(by) = preview.by
        && !matches!(preview.moves, Moves::Nothing)
        && preview.group.show(world, by)
    {
        handles::place_again(world);
        world.resource_mut::<Redraw>().ask();
    }
    world.resource_mut::<Previews>().now = Some(preview);
}

fn begin(world: &mut World) -> Option<Preview> {
    let scene = scene::in_view(world)?.clone();
    let things = world.resource::<Selected>().of(&scene).to_vec();
    let group = Group::of(world, &things)?;
    Some(Preview {
        press: world.resource::<Previews>().press,
        scene,
        group,
        moves: Moves::Nothing,
        by: None,
        told: None,
        is_called_off: false,
    })
}

/// Ends a drag where it is. The things stay there in the picture until the app says that its edit is done.
pub(super) fn let_go(world: &mut World) {
    let mut previews = world.resource_mut::<Previews>();
    if let Some(now) = previews.now.take() {
        previews.over = Some(now);
    }
}

/// Takes a drag back that goes on.
pub(super) fn call_off(world: &mut World) {
    let Some(mut preview) = world.resource_mut::<Previews>().now.take() else {
        return;
    };
    preview.is_called_off = true;
    put_back(world, &mut preview);
    world.resource_mut::<Previews>().over = Some(preview);
}

/// Lets the picture show what the scene has, and selects what was selected before there were copies.
fn put_back(world: &mut World, preview: &mut Preview) {
    let things = preview.group.things().collect();
    scene::put_back(world, &preview.scene, things);
    if preview.is_called_off
        && let Moves::Copies(before) = std::mem::replace(&mut preview.moves, Moves::Nothing)
    {
        select::select(world, &preview.scene, before, SelectHow::Only);
    }
}

/// Lets the picture show what the scene has, because the app is done with a drag.
pub(crate) fn end_drag(world: &mut World, press: InputNumber) {
    let is_now = |preview: &Option<Preview>| preview.as_ref().is_some_and(|it| it.press == press);
    if is_now(&world.resource::<Previews>().now) {
        // The app ended it and not the person, for example because another scene comes to the front.
        hand::let_go(world);
        let_go(world);
    }
    let over = &mut world.resource_mut::<Previews>().over;
    if is_now(over)
        && let Some(mut preview) = over.take()
    {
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
    let group = Group::of(world, &copies);
    let mut previews = world.resource_mut::<Previews>();
    let Some(preview) = previews.find(press) else {
        return;
    };
    let scene = preview.scene.clone();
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
