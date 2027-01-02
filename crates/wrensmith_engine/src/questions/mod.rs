// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the app asks, answered once and in the order of asking.

mod held;
mod reading;
#[cfg(test)]
mod tests;
mod viewing;

use std::collections::VecDeque;

use bevy::app::{App, Last, Plugin};
use bevy::ecs::change_detection::Mut;
use bevy::ecs::resource::Resource;
use bevy::ecs::world::World;
use wrensmith_link::engine::Reply;
use wrensmith_link::message::{Asked, Done, OpenProject, Question, Refusal};
use wrensmith_place::ProjectRoot;

use crate::scene::{self, Files};
#[cfg(feature = "own")]
use crate::small;
#[cfg(test)]
pub(crate) use held::find_places;
use held::{Following, Values};
pub(crate) use held::{end_picking, is_picking};
use reading::Reading;
pub(crate) use viewing::tell as tell_view;
#[cfg(test)]
pub(crate) use viewing::{change as change_view, move_camera, select as select_things};

pub(crate) struct QuestionPlugin;

impl Plugin for QuestionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Questions>()
            .init_resource::<viewing::Newest>()
            .init_resource::<Following>()
            .init_resource::<Values>()
            .init_resource::<held::Selections>()
            .init_resource::<held::Picking>()
            .add_systems(
                Last,
                (
                    held::tell_drag,
                    held::tell_values,
                    held::tell_selections,
                    held::watch_picking,
                ),
            );
    }
}

/// The questions that have no answer yet.
#[derive(Default, Resource)]
pub(crate) struct Questions {
    waiting: VecDeque<Asked>,
    /// The one that waits for the disk, which must not stop the engine when it is slow.
    opening: Option<Opening>,
}

type Opening = Reading<OpenProject, ProjectRoot>;

impl Questions {
    pub(crate) fn add(&mut self, asked: Asked) {
        self.waiting.push_back(asked);
    }

    pub(crate) fn is_busy(&self) -> bool {
        !self.waiting.is_empty() || self.opening.is_some()
    }
}

/// Answers what can be answered now.
pub(crate) fn work(world: &mut World) {
    world.resource_scope(|world, mut questions: Mut<Questions>| {
        if !questions.is_busy() {
            return;
        }
        loop {
            if let Some(opening) = questions.opening.take() {
                questions.opening = finish(world, opening);
                if questions.opening.is_some() {
                    return;
                }
            }
            let Some(asked) = questions.waiting.pop_front() else {
                return;
            };
            // What a question changes wakes the view by itself, so one that only reads costs no picture.
            begin(world, &mut questions, asked);
        }
    });
}

fn begin(world: &mut World, questions: &mut Questions, asked: Asked) {
    match asked {
        Asked::OpenProject(question, reply) => {
            let Some(reply) = wanted(reply) else { return };
            // The old one closes also when the new one cannot be opened.
            close_project(world);
            let folder = question.folder.clone();
            let files = world.resource::<Files>();
            questions.opening = Reading::start(question, reply, files, move || {
                let opened = folder.open();
                opened.map_err(|error| scene::refuse_project(&error))
            });
        }
        Asked::CloseProject(_, reply) => answer(reply, || {
            close_project(world);
            Ok(Done::new())
        }),
        Asked::ReadView(_, reply) => answer(reply, || Ok(viewing::state(world))),
        Asked::ChangeView(question, reply) => {
            world.insert_resource(viewing::Newest(question.number));
            answer(reply, || viewing::change(world, &question.changes));
        }
        Asked::MoveCamera(question, reply) => {
            world.insert_resource(viewing::Newest(question.number));
            answer(reply, || viewing::move_camera(world, &question.to));
        }
        Asked::Select(question, reply) => answer(reply, || viewing::select(world, question)),
        Asked::HideAndLock(question, reply) => answer(reply, || {
            viewing::hide_and_lock(world, question);
            Ok(Done::new())
        }),
        #[cfg(feature = "own")]
        Asked::DrawSmallPicture(question, reply) => small::ask(world, question, reply),
        #[cfg(not(feature = "own"))]
        Asked::DrawSmallPicture(_, reply) => reply.refuse(Refusal::NotUnderstood),
        asked => held::begin(world, asked),
    }
}

/// Answers a question that needs no disk.
fn answer<Q: Question>(reply: Reply<Q>, work: impl FnOnce() -> Result<Q::Answer, Refusal>) {
    let Some(reply) = wanted(reply) else { return };
    match work() {
        Ok(answer) => reply.give(answer),
        Err(refusal) => reply.refuse(refusal),
    }
}

/// Refuses a question that was taken back while it waited behind another one. The app then knows
/// that nothing changed.
fn wanted<Q: Question>(reply: Reply<Q>) -> Option<Reply<Q>> {
    if reply.is_cancelled() {
        reply.refuse(Refusal::NotBegun);
        return None;
    }
    Some(reply)
}

pub(crate) fn close_project(world: &mut World) {
    scene::forget_all(world);
    world.resource::<Files>().close();
}

/// Looks whether the disk is done, and gives the answer. Returns the question when it is not.
fn finish(world: &World, opening: Opening) -> Option<Opening> {
    match opening.look() {
        Ok((_, reply, project)) => {
            world.resource::<Files>().open(project);
            reply.give(Done::new());
            None
        }
        Err(waiting) => waiting,
    }
}
