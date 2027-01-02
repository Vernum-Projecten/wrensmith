// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the app asks about the scene that it holds itself, and that is only in the view here.

use bevy::ecs::resource::Resource;
use bevy::ecs::world::World;
use wrensmith_link::engine::Reply;
use wrensmith_link::message::{
    Amount, Asked, Done, FindGround, FindPlaceAt, FindPlaces, FindPlacesIn, FollowDrag,
    FoundGround, FoundPlaceAt, FoundPlaces, PickThing, Picked, Position, ReadSelection, ReadValues,
    Refusal, ThingMove, ThingNumber,
};
use wrensmith_scene::ThingId;

use super::{answer, viewing, wanted};
use crate::pace::Redraw;
use crate::scene::Files;
use crate::{input, scene, tools, values};

/// The question about a drag that waits for something new. The app has one at a time.
#[derive(Default, Resource)]
pub(super) struct Following(Option<(FollowDrag, Reply<FollowDrag>)>);

/// The questions about values that wait until Bevy worked out what follows from the last edit.
#[derive(Default, Resource)]
pub(super) struct Values(Vec<(ReadValues, Reply<ReadValues>)>);

/// The questions about what is selected that wait for the inputs before them. A click selects with those.
#[derive(Default, Resource)]
pub(super) struct Selections(Vec<(ReadSelection, Reply<ReadSelection>)>);

/// The question that waits for a click on a thing. The app has one at a time.
#[derive(Default, Resource)]
pub(super) struct Picking(Option<(PickThing, Reply<PickThing>)>);

/// Whether the next click is for a question and selects nothing.
pub(crate) fn is_picking(world: &World) -> bool {
    let picking = world.get_resource::<Picking>();
    let question = picking.and_then(|picking| picking.0.as_ref());
    question.is_some_and(|(_, reply)| !reply.is_cancelled())
}

/// Answers the question that waits for a click, if there is one.
pub(crate) fn end_picking(world: &mut World, with: Picked) {
    let Some(mut picking) = world.get_resource_mut::<Picking>() else {
        return;
    };
    if let Some((_, reply)) = picking.0.take() {
        reply.give(with);
        // The handles come back.
        world.resource_mut::<Redraw>().ask();
    }
}

/// Ends the question when its scene is not in the view any more.
pub(super) fn watch_picking(world: &mut World) {
    let question = world.resource::<Picking>().0.as_ref();
    if question.is_some_and(|(question, _)| scene::in_view(world) != Some(&question.scene)) {
        end_picking(world, Picked::Ended {});
    }
}

/// Answers a question about the scene in the view. The app answers those about its scenes itself, so the others are
/// refused.
pub(super) fn begin(world: &mut World, asked: Asked) {
    match asked {
        Asked::ShowScene(question, reply) => answer(reply, || {
            // Without the trusted folder nobody knows where its models and pictures come from.
            let project = world.resource::<Files>().project();
            project.ok_or(Refusal::NoProject)?;
            scene::show(world, question)
        }),
        Asked::ChangeShown(question, reply) => answer(reply, || scene::change(world, question)),
        Asked::ForgetScene(question, reply) => answer(reply, || {
            scene::forget(world, &question.scene);
            Ok(Done::new())
        }),
        Asked::CompleteValues(question, reply) => {
            answer(reply, || Ok(scene::complete(world, &question)));
        }
        Asked::DescribeTypes(question, reply) => {
            answer(reply, || Ok(values::describe(world, &question)));
        }
        Asked::ReadValues(question, reply) => {
            world.resource_mut::<Values>().0.push((question, reply));
        }
        Asked::ReadSelection(question, reply) => {
            world.resource_mut::<Selections>().0.push((question, reply));
        }
        Asked::PickThing(question, reply) => {
            if scene::in_view(world) != Some(&question.scene) {
                return reply.refuse(Refusal::NotInView);
            }
            end_picking(world, Picked::Ended {});
            world.resource_mut::<Picking>().0 = Some((question, reply));
            // The handles go away.
            world.resource_mut::<Redraw>().ask();
        }
        Asked::EndPick(_, reply) => answer(reply, || {
            end_picking(world, Picked::Ended {});
            Ok(Done::new())
        }),
        Asked::FollowDrag(question, reply) => {
            let mut following = world.resource_mut::<Following>();
            if let Some((_, old)) = following.0.replace((question, reply)) {
                old.refuse(Refusal::Cancelled);
            }
        }
        Asked::EndDrag(question, reply) => answer(reply, || {
            tools::end_drag(world, question.press);
            Ok(Done::new())
        }),
        Asked::FindPlaces(question, reply) => answer(reply, || find_places(world, &question)),
        Asked::FindPlacesIn(question, reply) => answer(reply, || find_places_in(world, &question)),
        Asked::FindGround(question, reply) => answer(reply, || find_ground(world, &question)),
        Asked::FindPlaceAt(question, reply) => answer(reply, || find_place_at(world, &question)),
        // The main loop answers `End`.
        asked => asked.refuse(Refusal::NotUnderstood),
    }
}

/// Tells the app what is new in a drag, after everything moved in this round.
pub(super) fn tell_drag(world: &mut World) {
    let Some((question, reply)) = world.resource_mut::<Following>().0.take() else {
        return;
    };
    let Some(reply) = wanted(reply) else { return };
    match tools::news(world, &question) {
        Some(news) => reply.give(news),
        None => world.resource_mut::<Following>().0 = Some((question, reply)),
    }
}

/// Tells the values that the app asked for in this round.
pub(super) fn tell_values(world: &mut World) {
    let waiting = std::mem::take(&mut world.resource_mut::<Values>().0);
    for (question, reply) in waiting {
        answer(reply, || scene::read_values(world, &question));
    }
}

/// Tells what is selected, after the clicks before the question.
pub(super) fn tell_selections(world: &mut World) {
    if input::is_waiting(world) {
        return;
    }
    let waiting = std::mem::take(&mut world.resource_mut::<Selections>().0);
    for (question, reply) in waiting {
        answer(reply, || viewing::selection(world, &question));
    }
}

pub(crate) fn find_places(
    world: &mut World,
    question: &FindPlaces,
) -> Result<FoundPlaces, Refusal> {
    if !scene::has_version(world, &question.scene, question.version) {
        return Err(Refusal::OtherVersion);
    }
    if question.by == (ThingMove::ToTheView {}) {
        let thing = viewing::one_of(world, &question.scene, &question.things)?;
        return Ok(tools::place_at_view(world, thing));
    }
    let mut found = FoundPlaces::default();
    found.places = if question.by == (ThingMove::ToTheGround {}) {
        let group = viewing::group_of(world, &question.scene, &question.things)?;
        tools::places_below(world, &group)
    } else if let ThingMove::LineUp(how) = question.by {
        found.without_place = viewing::without_place(world, &question.scene, &question.things)?;
        if !found.without_place.is_empty() {
            return Ok(found);
        }
        let group = viewing::group_of(world, &question.scene, &question.things)?;
        let sides = tools::Sides::of(&viewing::state(world));
        let last = question.things.last().ok_or(Refusal::NoSuchThing)?;
        let last = ThingId::from_number(last.0);
        tools::places_in_line(world, (&group, last), how, sides)
    } else {
        let asked = (
            question.things.as_slice(),
            question.by.clone(),
            question.space,
        );
        let (group, by) = viewing::work_out(world, &question.scene, asked)?;
        group.places(by)
    };
    Ok(found)
}

fn find_ground(world: &mut World, question: &FindGround) -> Result<FoundGround, Refusal> {
    if scene::in_view(world) != Some(&question.scene) {
        return Err(Refusal::NotInView);
    }
    let [_, eye, _] = viewing::state(world).camera.at.get();
    let height = tools::ground_at(world, question.at.get().into(), eye);
    let mut found = FoundGround::default();
    found.height = height.and_then(Amount::new);
    Ok(found)
}

fn find_place_at(world: &mut World, question: &FindPlaceAt) -> Result<FoundPlaceAt, Refusal> {
    let at = viewing::in_view(world, &question.scene, question.at)?;
    let place = tools::place_after_click(world, at);
    let mut found = FoundPlaceAt::default();
    found.place = place.and_then(|place| Position::new(place.x, place.y, place.z));
    Ok(found)
}

fn find_places_in(world: &World, question: &FindPlacesIn) -> Result<FoundPlaces, Refusal> {
    if !scene::has_version(world, &question.scene, question.version) {
        return Err(Refusal::OtherVersion);
    }
    let id = |thing: &ThingNumber| ThingId::from_number(thing.0);
    let things: Vec<_> = question.things.iter().map(id).collect();
    Ok(tools::places_in(
        world,
        &things,
        question.inside.as_ref().map(id),
        question.in_a_new_one,
    ))
}
