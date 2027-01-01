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
use wrensmith_link::message::{
    Asked, Done, LoadScene, Loaded, OpenProject, PathInProject, Question, Refusal, UnsavedEdits,
};
use wrensmith_project::{ProjectPath, ProjectRoot};
use wrensmith_scene::OpenScene;

use crate::pace::Redraw;
use crate::scene::{self, Files, Opened, Scenes, ShownScene};
#[cfg(test)]
pub(crate) use held::find_places;
use held::{Following, Values};
use reading::Reading;
pub(crate) use viewing::tell as tell_view;
#[cfg(test)]
pub(crate) use viewing::{change as change_view, move_camera, select as select_things};

pub(crate) struct QuestionPlugin;

impl Plugin for QuestionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Questions>()
            .init_resource::<Following>()
            .init_resource::<Values>()
            .add_systems(Last, (held::tell_drag, held::tell_values));
    }
}

/// The questions that have no answer yet.
#[derive(Default, Resource)]
pub(crate) struct Questions {
    waiting: VecDeque<Asked>,
    /// The one that waits for the disk.
    reading: Option<Answering>,
}

/// A question with work on another thread, so that a slow disk does not stop the engine.
enum Answering {
    OpenProject(Reading<OpenProject, ProjectRoot>),
    LoadScene(Reading<LoadScene, ReadScene>),
}

/// A scene that was read.
struct ReadScene {
    place: ProjectPath,
    scene: OpenScene,
}

impl Questions {
    pub(crate) fn add(&mut self, asked: Asked) {
        self.waiting.push_back(asked);
    }

    pub(crate) fn is_busy(&self) -> bool {
        !self.waiting.is_empty() || self.reading.is_some()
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
            let Some(asked) = questions.waiting.pop_front() else {
                return;
            };
            // What a question changes wakes the view by itself, so one that only reads costs no picture.
            begin(world, &mut questions, asked);
        }
    });
}

/// Refuses to close scenes whose file is gone, unless the question says to throw them away. The engine has the only
/// copy then, and the app may not know that yet.
fn may_close<'s>(
    scenes: impl IntoIterator<Item = &'s Opened>,
    unsaved: UnsavedEdits,
) -> Result<(), Refusal> {
    if unsaved == UnsavedEdits::ThrowAway {
        return Ok(());
    }
    let scenes = scenes.into_iter();
    let scenes = scenes.filter(|opened| opened.scene.has_unsaved_edits());
    let scenes: Vec<PathInProject> = scenes.map(|opened| opened.path.clone()).collect();
    if scenes.is_empty() {
        Ok(())
    } else {
        Err(Refusal::HasUnsavedEdits { scenes })
    }
}

fn begin(world: &mut World, questions: &mut Questions, asked: Asked) {
    match asked {
        Asked::OpenProject(question, reply) => {
            let Some(reply) = wanted(reply) else { return };
            let scenes = world.resource::<Scenes>().iter();
            if let Err(refusal) = may_close(scenes, question.unsaved) {
                return reply.refuse(refusal);
            }
            // The old one closes also when the new one cannot be opened.
            close_project(world);
            let folder = question.folder.clone();
            let files = world.resource::<Files>();
            let reading = Reading::start(question, reply, files, move || {
                let opened = folder.open();
                opened.map_err(|error| scene::refuse_project(&error))
            });
            questions.reading = reading.map(Answering::OpenProject);
        }
        Asked::CloseProject(question, reply) => answer(reply, || {
            may_close(world.resource::<Scenes>().iter(), question.unsaved)?;
            close_project(world);
            Ok(Done::new())
        }),
        Asked::LoadScene(question, reply) => {
            if let Some(reply) = wanted(reply) {
                questions.reading = load_scene(world, question, reply);
            }
        }
        Asked::CloseScene(question, reply) => answer(reply, || {
            let open = world.resource::<Scenes>().get(&question.scene);
            may_close(open, question.unsaved)?;
            let closed = scene::close(world, &question.scene);
            closed.map(|_| Done::new()).ok_or(Refusal::SceneNotOpen)
        }),
        Asked::ReadView(_, reply) => answer(reply, || Ok(viewing::state(world))),
        Asked::ChangeView(question, reply) => {
            answer(reply, || viewing::change(world, &question.changes));
        }
        Asked::MoveCamera(question, reply) => {
            answer(reply, || viewing::move_camera(world, &question.to));
        }
        Asked::Select(question, reply) => answer(reply, || viewing::select(world, question)),
        Asked::ReadSelection(question, reply) => {
            answer(reply, || viewing::selection(world, &question));
        }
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

fn loaded(world: &World) -> Loaded {
    Loaded::new(world.resource::<ShownScene>().is_empty())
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

fn load_scene(
    world: &mut World,
    question: LoadScene,
    reply: Reply<LoadScene>,
) -> Option<Answering> {
    let files = world.resource::<Files>().clone();
    let Some(project) = files.project() else {
        reply.refuse(Refusal::NoProject);
        return None;
    };
    if scene::show_open(world, &question.scene) {
        reply.give(loaded(world));
        return None;
    }
    let (path, loading) = (question.scene.clone(), files.loading().clone());
    let read = move || {
        loading.read_scene(&path, || {
            let place = scene::find(&path, &project)?;
            let scene = scene::read(&place)?;
            Ok(ReadScene { place, scene })
        })
    };
    let reading = Reading::start(question, reply, &files, read);
    reading.map(Answering::LoadScene)
}

pub(crate) fn close_project(world: &mut World) {
    scene::hide(world);
    scene::close_all(world);
    world.resource::<Files>().close();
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
            Ok((question, reply, read)) => {
                let path = question.scene;
                // The app shows one file in one place.
                if let Some(other) = world.resource::<Scenes>().at(&read.place) {
                    let scene = other.path.clone();
                    reply.refuse(Refusal::OpenAs { scene });
                    return None;
                }
                let ReadScene { place, scene } = read;
                scene::add(world, Opened { path, place, scene });
                world.resource_mut::<Redraw>().ask();
                reply.give(loaded(world));
                None
            }
            Err(waiting) => waiting.map(Answering::LoadScene),
        },
    }
}
