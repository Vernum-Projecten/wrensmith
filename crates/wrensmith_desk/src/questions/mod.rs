// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the app and agents ask, answered once and in the order of asking.

mod edits;
mod looks;
mod reading;
mod words;

use std::collections::VecDeque;

use wrensmith_link::message::{
    AnswerFileChange, Done, LoadScene, Loaded, OpenProject, PathInProject, Refusal, SceneChanges,
    SceneEdited, SceneFile, UnsavedEdits,
};
use wrensmith_project::{ProjectPath, ProjectRoot};
use wrensmith_scene::file::{Look, look};
use wrensmith_scene::{OpenScene, StepId};

use crate::ask::{Asked, Reply};
use crate::disk::{self, Came};
use crate::open::Opened;
use crate::read;
use crate::room::Room;
use crate::trouble::Trouble;
use edits::{Asking, Editing};
use reading::{Read, Reading};

/// The questions that have no answer yet.
#[derive(Debug, Default)]
pub(crate) struct Questions {
    waiting: VecDeque<Asked>,
    /// One that closes scenes, and waits until their saves are on the disk.
    closing: Option<Asked>,
    /// The one that waits for the disk or for the engine.
    open: Option<Answering>,
}

/// A question that needs more than memory.
#[derive(Debug)]
enum Answering {
    OpenProject(Reading<OpenProject, Done, ProjectRoot>),
    LoadScene(Reading<LoadScene, Loaded, ReadScene>),
    AnswerFileChange(Reading<AnswerFileChange, SceneEdited, Look>),
    EditScene(Box<Asking>),
}

/// A scene that was read.
#[derive(Debug)]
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
}

impl Room {
    /// Answers what can be answered now.
    pub(crate) fn answer_questions(&mut self) {
        loop {
            if let Some(answering) = self.questions.open.take() {
                self.questions.open = self.finish(answering);
                if self.questions.open.is_some() {
                    return;
                }
            }
            let Some(asked) = self.next_question() else {
                return;
            };
            self.begin(asked);
        }
    }

    /// Returns the next question that can be answered now. One that closes scenes waits for their
    /// saves.
    fn next_question(&mut self) -> Option<Asked> {
        let asked = self.questions.closing.take();
        let asked = asked.or_else(|| self.questions.waiting.pop_front())?;
        let is_early = match &asked {
            Asked::CloseScene(question, _) => self.disk.is_saving(Some(&question.scene)),
            Asked::CloseProject(..) | Asked::OpenProject(..) => self.disk.is_saving(None),
            _ => false,
        };
        if is_early {
            self.questions.closing = Some(asked);
            return None;
        }
        Some(asked)
    }

    fn begin(&mut self, asked: Asked) {
        match asked {
            Asked::OpenProject(question, reply) => self.open_project(question, reply),
            Asked::CloseProject(question, reply) => answer(reply, || {
                may_close(self.scenes.iter(), question.unsaved)?;
                self.close_project();
                Ok(Done::new())
            }),
            Asked::LoadScene(question, reply) => self.load_scene(question, reply),
            Asked::CloseScene(question, reply) => answer(reply, || {
                may_close(self.scenes.get(&question.scene), question.unsaved)?;
                self.close_scene(&question.scene)
            }),
            Asked::ForgetWork(question, reply) => {
                answer(reply, || self.forget_work(&question.scene));
            }
            Asked::SaveScene(question, reply) => {
                if let Some(reply) = wanted(reply) {
                    self.disk.save(&mut self.scenes, &question, reply);
                }
            }
            Asked::AnswerFileChange(question, reply) => self.look_at_file(question, reply),
            Asked::EditScene(question, reply) => {
                let Some(reply) = wanted(reply) else { return };
                match words::command(question.command) {
                    Ok(command) => {
                        let asking = Editing::new(question.scene, command, reply).run(self);
                        let asking = asking.map(Box::new);
                        self.questions.open = asking.map(Answering::EditScene);
                    }
                    Err(refusal) => reply.refuse(refusal),
                }
            }
            Asked::Undo(question, reply) => answer(reply, || {
                edits::travel(self, &question.scene, OpenScene::undo)
            }),
            Asked::Redo(question, reply) => answer(reply, || {
                edits::travel(self, &question.scene, OpenScene::redo)
            }),
            Asked::GoToStep(question, reply) => answer(reply, || {
                let step = question.step.map(|step| StepId::from_number(step.0));
                edits::travel(self, &question.scene, |scene| scene.go_to(step))
            }),
            Asked::LookAtScene(question, reply) => {
                answer(reply, || looks::state(&self.scenes, &question.scene));
            }
            Asked::ListThings(question, reply) => {
                answer(reply, || looks::list_things(&self.scenes, &question));
            }
            Asked::ReadThing(question, reply) => {
                answer(reply, || looks::read_thing(&self.scenes, &question));
            }
            Asked::CopyThings(question, reply) => {
                answer(reply, || looks::copy_things(&self.scenes, &question));
            }
            Asked::ListSteps(question, reply) => {
                answer(reply, || looks::list_steps(&self.scenes, &question));
            }
        }
    }

    /// Looks whether the disk or the engine is done, and gives the answer. Returns the question when it
    /// is not.
    fn finish(&mut self, answering: Answering) -> Option<Answering> {
        match answering {
            Answering::OpenProject(reading) => match reading.look() {
                Read::Done(_, reply, project) => {
                    self.project = Some(project);
                    reply.give(Done::new());
                    None
                }
                Read::Open(reading) => Some(Answering::OpenProject(reading)),
                Read::Answered => None,
            },
            Answering::LoadScene(reading) => match reading.look() {
                Read::Done(question, reply, read) => {
                    self.scene_is_read(&question.scene, reply, read);
                    None
                }
                Read::Open(reading) => Some(Answering::LoadScene(reading)),
                Read::Answered => None,
            },
            Answering::AnswerFileChange(reading) => match reading.look() {
                Read::Done(question, reply, now) => {
                    answer(reply, || self.answer_file_change(&question, now));
                    None
                }
                Read::Open(reading) => Some(Answering::AnswerFileChange(reading)),
                Read::Answered => None,
            },
            Answering::EditScene(asking) => {
                let bell = self.waker().clone();
                let asking = asking.look(self, &bell).map(Box::new);
                asking.map(Answering::EditScene)
            }
        }
    }

    fn open_project(&mut self, question: OpenProject, reply: Reply<Done>) {
        let Some(reply) = wanted(reply) else { return };
        if let Err(refusal) = may_close(self.scenes.iter(), question.unsaved) {
            return reply.refuse(refusal);
        }
        // The old one closes also when the new one cannot be opened.
        self.close_project();
        let folder = question.folder.clone();
        let reading = Reading::start(question, reply, &self.bell, move || {
            let opened = folder.open();
            opened.map_err(|error| read::explain_path(&error).in_project())
        });
        self.questions.open = reading.map(Answering::OpenProject);
    }

    fn close_project(&mut self) {
        let scenes: Vec<PathInProject> = self
            .scenes
            .iter()
            .map(|opened| opened.path.clone())
            .collect();
        for scene in scenes {
            // It is open, so this works.
            let _is_closed = self.close_scene(&scene);
        }
        self.project = None;
    }

    fn close_scene(&mut self, scene: &PathInProject) -> Result<Done, Refusal> {
        let closed = self.scenes.close(scene).ok_or(Refusal::SceneNotOpen)?;
        self.forget_changes(scene);
        self.disk.closed(&closed);
        if self.scenes.front().is_none() {
            self.view.show(None);
        }
        Ok(Done::new())
    }

    fn forget_work(&mut self, scene: &PathInProject) -> Result<Done, Refusal> {
        let project = self.project.as_ref().ok_or(Refusal::NoProject)?;
        let place = read::find(scene, project)?;
        let open = self.scenes.at(&place).map(|opened| &opened.path);
        self.disk.forget(disk::name_of(&place), open);
        Ok(Done::new())
    }

    fn load_scene(&mut self, question: LoadScene, reply: Reply<Loaded>) {
        let Some(reply) = wanted(reply) else { return };
        let Some(project) = self.project.clone() else {
            return reply.refuse(Refusal::NoProject);
        };
        if self.scenes.put_in_front(&question.scene) {
            self.view.show(Some(&question.scene));
            return reply.give(Loaded::default());
        }
        let folder = self.disk.work_folder().cloned();
        // The scene can be on its way to the disk, or its kept edits on their way out.
        let writes = self.disk.wait_for_writes();
        let path = question.scene.clone();
        let read = move || {
            writes.until_done();
            let place = read::find(&path, &project)?;
            let work = folder.map(|folder| disk::look_for_work(&folder, &place));
            let (back, came, trouble) = work.unwrap_or_default();
            let scene = back.map_or_else(|| read::read(&place), Ok)?;
            Ok(ReadScene {
                place,
                scene,
                came,
                trouble,
            })
        };
        let reading = Reading::start(question, reply, &self.bell, read);
        self.questions.open = reading.map(Answering::LoadScene);
    }

    fn scene_is_read(&mut self, path: &PathInProject, reply: Reply<Loaded>, read: ReadScene) {
        // Two of one file would go over the edits of each other.
        if let Some(other) = self.scenes.at(&read.place) {
            let scene = other.path.clone();
            return reply.refuse(Refusal::OpenAs { scene });
        }
        self.disk.opened(path, read.came);
        self.scenes.add(Opened {
            path: path.clone(),
            place: read.place,
            came_back: read.came == Came::Back && read.scene.has_unsaved_edits(),
            scene: read.scene,
            file: SceneFile::Known,
        });
        self.view.show(Some(path));
        self.tell_changes(path, SceneChanges::everything());
        if let Some(trouble) = read.trouble {
            self.tell_problem(path, trouble);
        }
        reply.give(Loaded::default());
    }

    /// Looks at the file of a scene, for the answer of the person about it.
    fn look_at_file(&mut self, question: AnswerFileChange, reply: Reply<SceneEdited>) {
        let Some(reply) = wanted(reply) else { return };
        let Some(opened) = self.scenes.get(&question.scene) else {
            return reply.refuse(Refusal::SceneNotOpen);
        };
        if !matches!(opened.file, SceneFile::Changed | SceneFile::NoScene { .. }) {
            return reply.refuse(Refusal::NothingAsked);
        }
        let (place, known) = (opened.place.clone(), opened.scene.known());
        let read = move || {
            let now = look(place.absolute(), &known);
            now.map_err(|error| read::refuse_file(&error))
        };
        let reading = Reading::start(question, reply, &self.bell, read);
        self.questions.open = reading.map(Answering::AnswerFileChange);
    }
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

/// Answers a question that needs only memory.
fn answer<A>(reply: Reply<A>, work: impl FnOnce() -> Result<A, Refusal>) {
    let Some(reply) = wanted(reply) else { return };
    match work() {
        Ok(answer) => reply.give(answer),
        Err(refusal) => reply.refuse(refusal),
    }
}

/// Leaves out a question that was taken back while it waited behind another one.
fn wanted<A>(reply: Reply<A>) -> Option<Reply<A>> {
    (!reply.is_cancelled()).then_some(reply)
}
