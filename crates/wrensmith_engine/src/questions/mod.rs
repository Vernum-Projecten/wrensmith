// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the app asks, answered once and in the order of asking.

mod reading;
#[cfg(test)]
mod tests;

use std::collections::VecDeque;

use bevy::app::{App, Plugin};
use bevy::ecs::change_detection::Mut;
use bevy::ecs::resource::Resource;
use bevy::ecs::world::World;
use wrensmith_link::engine::Reply;
use wrensmith_link::message::{Asked, Done, Loaded, Question, Refusal};
use wrensmith_project::ProjectRoot;

use crate::pace::Redraw;
use crate::scene::{self, Document, Files, Scenes, ShownScene};
use reading::Reading;

/// The rounds in which Bevy forgets the files of a project that was closed. It drops them in the
/// round after the last thing that uses them is gone, and a file with the same name in the next
/// project would otherwise show the old one.
const FORGETTING: u8 = 3;

pub(crate) struct QuestionPlugin;

impl Plugin for QuestionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Questions>();
    }
}

/// The questions that have no answer yet.
#[derive(Default, Resource)]
pub(crate) struct Questions {
    waiting: VecDeque<Asked>,
    /// The one that waits for the disk.
    reading: Option<Answering>,
    forgetting: u8,
}

/// A question with work on another thread, so that a slow disk does not stop the engine.
enum Answering {
    OpenProject(Reading<wrensmith_link::message::OpenProject, ProjectRoot>),
    LoadScene(Reading<wrensmith_link::message::LoadScene, Document>),
}

impl Questions {
    pub(crate) fn add(&mut self, asked: Asked) {
        self.waiting.push_back(asked);
    }

    pub(crate) fn is_busy(&self) -> bool {
        !self.waiting.is_empty() || self.reading.is_some() || self.forgetting > 0
    }
}

/// Answers what can be answered now.
pub(crate) fn work(world: &mut World) {
    world.resource_scope(|world, mut questions: Mut<Questions>| {
        if !questions.is_busy() {
            return;
        }
        loop {
            if let Some(answering) = questions.reading.take() {
                questions.reading = finish(world, answering);
                if questions.reading.is_some() {
                    return;
                }
            }
            if questions.forgetting > 0 {
                questions.forgetting = questions.forgetting.saturating_sub(1);
                return;
            }
            let Some(asked) = questions.waiting.pop_front() else {
                return;
            };
            begin(world, &mut questions, asked);
            world.resource_mut::<Redraw>().ask();
        }
    });
}

fn begin(world: &mut World, questions: &mut Questions, asked: Asked) {
    let Some(asked) = still_wanted(asked) else {
        return;
    };
    match asked {
        Asked::OpenProject(question, reply) => {
            // The old one closes also when the new one cannot be opened.
            close_project(world, questions);
            let folder = question.folder.clone();
            let files = world.resource::<Files>();
            let reading = Reading::start(question, reply, files, move || {
                let opened = folder.open();
                opened.map_err(|error| scene::explain_path(&error).in_project())
            });
            questions.reading = reading.map(Answering::OpenProject);
        }
        Asked::CloseProject(_, reply) => {
            close_project(world, questions);
            reply.give(Done::new());
        }
        Asked::LoadScene(question, reply) => {
            let Some(project) = world.resource::<Files>().project() else {
                reply.refuse(Refusal::NoProject);
                return;
            };
            if scene::show_open(world, &question.scene) {
                reply.give(loaded(world));
                return;
            }
            let path = question.scene.clone();
            let files = world.resource::<Files>();
            let loading = files.loading().clone();
            let read = move || loading.read_scene(&path, || scene::read(&path, &project));
            let reading = Reading::start(question, reply, files, read);
            questions.reading = reading.map(Answering::LoadScene);
        }
        Asked::CloseScene(question, reply) => {
            if scene::close(world, &question.scene) {
                reply.give(Done::new());
            } else {
                reply.refuse(Refusal::SceneNotOpen);
            }
        }
        // The main loop answers `End`. Dropping a newer question says that there is no answer.
        _ => {}
    }
}

fn loaded(world: &World) -> Loaded {
    Loaded::new(world.resource::<ShownScene>().is_empty())
}

/// Refuses a question that was taken back while it waited behind another one. The app then knows
/// that nothing changed.
fn still_wanted(asked: Asked) -> Option<Asked> {
    fn wanted<Q: Question>(
        question: Q,
        reply: Reply<Q>,
        asked: fn(Q, Reply<Q>) -> Asked,
    ) -> Option<Asked> {
        if reply.is_cancelled() {
            reply.refuse(Refusal::NotBegun);
            return None;
        }
        Some(asked(question, reply))
    }
    match asked {
        Asked::OpenProject(question, reply) => wanted(question, reply, Asked::OpenProject),
        Asked::CloseProject(question, reply) => wanted(question, reply, Asked::CloseProject),
        Asked::LoadScene(question, reply) => wanted(question, reply, Asked::LoadScene),
        Asked::CloseScene(question, reply) => wanted(question, reply, Asked::CloseScene),
        other => Some(other),
    }
}

fn close_project(world: &mut World, questions: &mut Questions) {
    let had_scenes = !world.resource::<Scenes>().is_empty();
    scene::close_all(world);
    world.resource::<Files>().close();
    if had_scenes {
        questions.forgetting = FORGETTING;
    }
}

/// Looks whether the disk is done, and gives the answer. Returns the question when it is not.
fn finish(world: &mut World, answering: Answering) -> Option<Answering> {
    match answering {
        Answering::OpenProject(reading) => match reading.look() {
            Ok((_, reply, project)) => {
                world.resource::<Files>().open(project);
                reply.give(Done::new());
                None
            }
            Err(waiting) => waiting.map(Answering::OpenProject),
        },
        Answering::LoadScene(reading) => match reading.look() {
            Ok((question, reply, document)) => {
                scene::add(world, &question.scene, document);
                world.resource_mut::<Redraw>().ask();
                reply.give(loaded(world));
                None
            }
            Err(waiting) => waiting.map(Answering::LoadScene),
        },
    }
}
