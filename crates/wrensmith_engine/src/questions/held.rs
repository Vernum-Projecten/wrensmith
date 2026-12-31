// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the app asks about the scene that it holds itself, and that is only in the view here.

use bevy::ecs::resource::Resource;
use bevy::ecs::world::World;
use wrensmith_link::engine::Reply;
use wrensmith_link::message::{Asked, Done, FindPlaces, FollowDrag, FoundPlaces, Refusal};

use super::{answer, viewing, wanted};
use crate::{scene, tools};

/// The question about a drag that waits for something new. The app has one at a time.
#[derive(Default, Resource)]
pub(super) struct Following(Option<(FollowDrag, Reply<FollowDrag>)>);

/// Answers a question about the scene in the view. The app answers those about its scenes itself, so the others are
/// refused.
pub(super) fn begin(world: &mut World, asked: Asked) {
    match asked {
        Asked::ShowScene(question, reply) => answer(reply, || scene::show(world, question)),
        Asked::ChangeShown(question, reply) => answer(reply, || scene::change(world, question)),
        Asked::ForgetScene(question, reply) => answer(reply, || {
            scene::forget(world, &question.scene);
            Ok(Done::new())
        }),
        Asked::CompleteValues(question, reply) => {
            answer(reply, || Ok(scene::complete(world, &question)));
        }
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

pub(crate) fn find_places(
    world: &mut World,
    question: &FindPlaces,
) -> Result<FoundPlaces, Refusal> {
    if !scene::has_version(world, &question.scene, question.version) {
        return Err(Refusal::OtherVersion);
    }
    let (group, by) = viewing::work_out(
        world,
        &question.scene,
        (&question.things, question.by, question.space),
    )?;
    let mut found = FoundPlaces::default();
    found.places = group.places(by);
    Ok(found)
}
