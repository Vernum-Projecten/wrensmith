// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the app asks, answered once and in the order of asking.

mod reading;
mod scenes;
#[cfg(test)]
mod tests;
mod viewing;
mod words;

use std::collections::VecDeque;

use bevy::app::{App, Plugin};
use bevy::ecs::change_detection::Mut;
use bevy::ecs::resource::Resource;
use bevy::ecs::world::World;
use wrensmith_link::engine::Reply;
use wrensmith_link::message::{
    AnswerFileChange, Asked, Done, ForgetWork, LoadScene, Loaded, OpenProject, PathInProject,
    Question, Refusal, SceneFile, UnsavedEdits,
};
use wrensmith_project::{ProjectPath, ProjectRoot};
use wrensmith_scene::OpenScene;
use wrensmith_scene::file::{Look, look};

use crate::disk::{self, Came, Disk};
use crate::pace::Redraw;
use crate::scene::{self, Files, Opened, Scenes, ShownScene};
use crate::trouble::Trouble;
use reading::Reading;
pub(crate) use viewing::tell as tell_view;
#[cfg(test)]
pub(crate) use viewing::{
    change as change_view, move_camera, move_things, select as select_things,
};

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
    /// One that closes scenes, and waits until their saves are on the disk.
    closing: Option<Asked>,
    /// The one that waits for the disk.
    reading: Option<Answering>,
}

/// A question with work on another thread, so that a slow disk does not stop the engine.
enum Answering {
    OpenProject(Reading<OpenProject, ProjectRoot>),
    LoadScene(Reading<LoadScene, ReadScene>),
    AnswerFileChange(Reading<AnswerFileChange, Look>),
}

/// A scene that was read.
struct ReadScene {
    place: ProjectPath,
    scene: OpenScene,
    came: Came,
    trouble: Option<Trouble>,
}

impl Questions {
    pub(crate) fn add(&mut self, asked: Asked) {
        self.waiting.push_back(asked);
    }

    pub(crate) fn is_busy(&self) -> bool {
        !self.waiting.is_empty() || self.closing.is_some() || self.reading.is_some()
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
            let Some(asked) = next(world, &mut questions) else {
                return;
            };
            let shows = !only_reads(&asked);
            begin(world, &mut questions, asked);
            if shows {
                world.resource_mut::<Redraw>().ask();
            }
        }
    });
}

/// Whether the view looks the same after this question, so that a view at rest does no work for it.
///
/// A question that is not named here gets a picture. One too many costs little, and one that is missing
/// leaves something wrong in the view.
const fn only_reads(asked: &Asked) -> bool {
    matches!(
        asked,
        Asked::LookAtScene(..)
            | Asked::ListThings(..)
            | Asked::ReadThing(..)
            | Asked::CopyThings(..)
            | Asked::ListSteps(..)
            | Asked::ReadView(..)
            | Asked::ReadSelection(..)
            | Asked::SaveScene(..)
            | Asked::KeepWork(..)
            | Asked::ForgetWork(..)
    )
}

/// Returns the next question that can be answered now. One that closes scenes waits for their saves.
fn next(world: &World, questions: &mut Questions) -> Option<Asked> {
    let asked = questions.closing.take();
    let asked = asked.or_else(|| questions.waiting.pop_front())?;
    let disk = world.resource::<Disk>();
    let is_early = match &asked {
        Asked::CloseScene(question, _) => disk.is_saving(Some(&question.scene)),
        Asked::CloseProject(..) | Asked::OpenProject(..) => disk.is_saving(None),
        _ => false,
    };
    if is_early {
        questions.closing = Some(asked);
        return None;
    }
    Some(asked)
}

/// Refuses to close scenes with unsaved edits, unless the question says to throw them away. The app
/// may not know of them yet, because a save failed or an agent edited a moment ago.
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
            let closed = closed.ok_or(Refusal::SceneNotOpen)?;
            let files = world.resource::<Files>().clone();
            world.resource_mut::<Disk>().closed(&closed, &files);
            Ok(Done::new())
        }),
        Asked::KeepWork(question, reply) => answer(reply, || {
            let folder = question.folder.path().to_owned();
            world.resource_mut::<Disk>().keep_in(folder);
            Ok(Done::new())
        }),
        Asked::ForgetWork(question, reply) => answer(reply, || forget_work(world, &question)),
        Asked::SaveScene(question, reply) => {
            if let Some(reply) = wanted(reply) {
                disk::save(world, &question, reply);
            }
        }
        Asked::AnswerFileChange(question, reply) => {
            if let Some(reply) = wanted(reply) {
                questions.reading = look_at_file(world, question, reply);
            }
        }
        Asked::EditScene(question, reply) => answer(reply, || scenes::edit(world, question)),
        Asked::Undo(question, reply) => answer(reply, || {
            scenes::travel(world, &question.scene, OpenScene::undo)
        }),
        Asked::Redo(question, reply) => answer(reply, || {
            scenes::travel(world, &question.scene, OpenScene::redo)
        }),
        Asked::GoToStep(question, reply) => answer(reply, || {
            let step = question.step.map(scenes::step_id);
            scenes::travel(world, &question.scene, |scene| scene.go_to(step))
        }),
        Asked::LookAtScene(question, reply) => {
            answer(reply, || scenes::state(world, &question.scene));
        }
        Asked::ListThings(question, reply) => {
            answer(reply, || scenes::list_things(world, &question));
        }
        Asked::ReadThing(question, reply) => {
            answer(reply, || scenes::read_thing(world, &question));
        }
        Asked::CopyThings(question, reply) => {
            answer(reply, || scenes::copy_things(world, &question));
        }
        Asked::ListSteps(question, reply) => {
            answer(reply, || scenes::list_steps(world, &question));
        }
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
        Asked::MoveThings(question, reply) => {
            answer(reply, || viewing::move_things(world, &question));
        }
        // The main loop answers `End`. Dropping a newer question says that there is no answer.
        _ => {}
    }
}

fn forget_work(world: &mut World, question: &ForgetWork) -> Result<Done, Refusal> {
    let files = world.resource::<Files>().clone();
    let project = files.project().ok_or(Refusal::NoProject)?;
    let place = scene::find(&question.scene, &project)?;
    let scenes = world.resource::<Scenes>();
    let open = scenes.at(&place).map(|opened| opened.path.clone());
    let mut disk = world.resource_mut::<Disk>();
    disk.forget(disk::name_of(&place), open.as_ref(), &files);
    Ok(Done::new())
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
    let mut disk = world.resource_mut::<Disk>();
    let folder = disk.work_folder().cloned();
    // The scene can be on its way to the disk, or its kept edits on their way out.
    let writes = disk.wait_for_writes(&files);
    let (path, loading) = (question.scene.clone(), files.loading().clone());
    let read = move || {
        writes.until_done();
        loading.read_scene(&path, || {
            let place = scene::find(&path, &project)?;
            let work = folder.map(|folder| disk::look_for_work(&folder, &place));
            let (back, came, trouble) = work.unwrap_or_default();
            let scene = back.map_or_else(|| scene::read(&place), Ok)?;
            Ok(ReadScene {
                place,
                scene,
                came,
                trouble,
            })
        })
    };
    let reading = Reading::start(question, reply, &files, read);
    reading.map(Answering::LoadScene)
}

/// Looks at the file of a scene, for the answer of the person about it.
fn look_at_file(
    world: &World,
    question: AnswerFileChange,
    reply: Reply<AnswerFileChange>,
) -> Option<Answering> {
    let Some(opened) = world.resource::<Scenes>().get(&question.scene) else {
        reply.refuse(Refusal::SceneNotOpen);
        return None;
    };
    if !matches!(opened.file, SceneFile::Changed | SceneFile::NoScene { .. }) {
        reply.refuse(Refusal::NothingAsked);
        return None;
    }
    let (place, known) = (opened.place.clone(), opened.scene.known());
    let read = move || look(&place, &known).map_err(|error| scene::refuse_file(&error));
    let reading = Reading::start(question, reply, world.resource::<Files>(), read);
    reading.map(Answering::AnswerFileChange)
}

fn close_project(world: &mut World) {
    let closed = scene::close_all(world);
    let files = world.resource::<Files>().clone();
    let mut disk = world.resource_mut::<Disk>();
    for opened in &closed {
        disk.closed(opened, &files);
    }
    files.close();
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
                // Two of one file would go over the edits of each other.
                if let Some(other) = world.resource::<Scenes>().at(&read.place) {
                    let scene = other.path.clone();
                    reply.refuse(Refusal::OpenAs { scene });
                    return None;
                }
                world.resource_mut::<Disk>().opened(&path, read.came);
                let opened = Opened {
                    path: path.clone(),
                    place: read.place,
                    came_back: read.came == Came::Back && read.scene.has_unsaved_edits(),
                    scene: read.scene,
                    file: SceneFile::Known,
                };
                scene::add(world, opened);
                if let Some(trouble) = read.trouble {
                    scene::tell_problem(world, &path, trouble);
                }
                world.resource_mut::<Redraw>().ask();
                reply.give(loaded(world));
                None
            }
            Err(waiting) => waiting.map(Answering::LoadScene),
        },
        Answering::AnswerFileChange(reading) => match reading.look() {
            Ok((question, reply, now)) => {
                match disk::answer(world, &question, now) {
                    Ok(edited) => reply.give(edited),
                    Err(refusal) => reply.refuse(refusal),
                }
                None
            }
            Err(waiting) => waiting.map(Answering::AnswerFileChange),
        },
    }
}
