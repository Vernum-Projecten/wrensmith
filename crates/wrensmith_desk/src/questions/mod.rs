// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the app and agents ask, answered once and in the order of asking.

mod circles;
mod compare;
mod edits;
mod files;
mod inside;
mod looks;
mod moving;
mod reading;
mod sky;
mod words;

pub(crate) use circles::Circles;
pub(crate) use compare::moment;
#[cfg(test)]
pub(crate) use edits::travel;
pub(crate) use words::refused;

use std::collections::VecDeque;
use std::time::Instant;

use wrensmith_link::Trouble;
use wrensmith_link::message::{
    AnswerFileChange, CompareWithFile, ComparedScene, Done, KeepBoth, LoadScene, Loaded,
    PathInProject, ProjectFolder, Refusal, SceneChanges, SceneEdited, SceneFile, UnixMillis,
};
use wrensmith_project::{ProjectPath, ProjectRoot};
use wrensmith_scene::file::{Look, SceneName, look};
use wrensmith_scene::{Command, Gesture, OpenScene, StepId};

use crate::ask::{Asked, DeskError, Reply};
use crate::desk::Seat;
use crate::disk::{self, Came};
use crate::drag::END;
use crate::open;
use crate::project::{Asker, Opened, ProjectNumber, SceneUses, Unsaved, UnsavedScene};
use crate::read;
use crate::room::Room;
use edits::{Asking, Editing};
use files::{Renamed, Renaming};
use inside::Uses;
use moving::{Moving, Wanted};
use reading::{Read, Reading};

/// Something that somebody wants, with the project that is meant.
#[derive(Debug)]
pub(crate) struct Order {
    /// Nothing for a project that is to open.
    pub(crate) project: Option<ProjectNumber>,
    pub(crate) asker: Asker,
    pub(crate) wish: Wish,
    pub(crate) seat: Seat,
}

/// An order in the row.
#[derive(Debug)]
struct Waiting {
    order: Order,
    /// When it came, compared with the drags.
    number: u64,
    /// When an agent hears that the person still moves something. Nothing while it does not wait for that.
    until: Option<Instant>,
}

#[derive(Debug)]
pub(crate) enum Wish {
    OpenProject {
        folder: ProjectFolder,
        unsaved: Unsaved,
        reply: Reply<Opened>,
    },
    CloseProject {
        unsaved: Unsaved,
        reply: Reply<()>,
    },
    CloseScene {
        scene: PathInProject,
        unsaved: Unsaved,
        reply: Reply<()>,
    },
    WhoUses(PathInProject, Reply<SceneUses>),
    CopyScene {
        from: PathInProject,
        to: Vec<PathInProject>,
        reply: Reply<()>,
    },
    RenameScene {
        from: PathInProject,
        to: PathInProject,
        follow: bool,
        reply: Reply<()>,
    },
    CallOff {
        scene: PathInProject,
        gesture: u64,
        reply: Reply<bool>,
    },
    /// Ends what the person drags, and is answered behind everything that was asked before.
    FinishEdits(Reply<()>),
    Ask(Asked),
}

impl Wish {
    /// Whether nobody waits for the answer any more.
    fn is_cancelled(&self) -> bool {
        match self {
            Self::OpenProject { reply, .. } => reply.is_cancelled(),
            Self::CloseProject { reply, .. }
            | Self::CloseScene { reply, .. }
            | Self::CopyScene { reply, .. }
            | Self::RenameScene { reply, .. }
            | Self::FinishEdits(reply) => reply.is_cancelled(),
            Self::WhoUses(_, reply) => reply.is_cancelled(),
            Self::CallOff { reply, .. } => reply.is_cancelled(),
            Self::Ask(asked) => asked.is_cancelled(),
        }
    }

    pub(crate) fn refuse(self, error: DeskError) {
        match self {
            Self::OpenProject { reply, .. } => reply.refuse(error),
            Self::CloseProject { reply, .. }
            | Self::CloseScene { reply, .. }
            | Self::CopyScene { reply, .. }
            | Self::RenameScene { reply, .. }
            | Self::FinishEdits(reply) => reply.refuse(error),
            Self::WhoUses(_, reply) => reply.refuse(error),
            Self::CallOff { reply, .. } => reply.refuse(error),
            Self::Ask(asked) => asked.refuse(error),
        }
    }
}

/// The questions that have no answer yet.
#[derive(Debug, Default)]
pub(crate) struct Questions {
    waiting: VecDeque<Waiting>,
    /// One that closes scenes, and waits until their saves are on the disk.
    closing: Option<Waiting>,
    /// The one that waits for the disk or for the engine.
    open: Option<Answering>,
    /// Whether the desk closes, and nobody waits for the person any more.
    pub(crate) is_the_end: bool,
    /// The end waits no longer than this for the engine, whatever still wants something from it.
    pub(crate) until_the_end: Option<Instant>,
    /// When the engine did not say in time where things come to stand, compared with the questions.
    engine_was_busy_at: u64,
}

impl Questions {
    /// Whether the desk closes and has waited long enough for the engine.
    fn has_no_time_left(&self) -> bool {
        self.until_the_end
            .is_some_and(|until| until <= Instant::now())
    }

    /// Whether one waits for the disk or for the engine.
    #[cfg(test)]
    pub(crate) const fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// Whether a desk that closes still works on one. Others wait only behind that one or behind the end of a drag.
    pub(crate) const fn are_left(&self) -> bool {
        self.open.is_some() || self.closing.is_some()
    }

    /// Returns the moment when the desk has to come round for one that waits for the person.
    pub(crate) fn until(&self) -> Option<Instant> {
        // Before that, the disk or the engine rings for the one that is first.
        if self.open.is_some() || self.closing.is_some() {
            return None;
        }
        self.waiting.iter().filter_map(|next| next.until).min()
    }
}

/// A question that needs more than memory.
#[derive(Debug)]
enum Answering {
    OpenProject(Reading<(), Opened, ProjectRoot>),
    LoadScene(Reading<LoadScene, Loaded, ReadScene>),
    AnswerFileChange(Reading<AnswerFileChange, SceneEdited, Look>),
    Compare(Reading<CompareWithFile, ComparedScene, Look>),
    KeepBoth(Reading<KeepBoth, SceneEdited, Look>),
    EditScene(Box<Asking>),
    /// An edit that brings other scenes or a picture of the sky, until it is known what is in those.
    BringScenes(Box<Reading<(PathInProject, Command), SceneEdited, ()>>),
    MoveThings(Box<Moving>),
    WhoUses(Reading<(), SceneUses, SceneUses>),
    CopyScene(Reading<(), (), ()>),
    RenameScene(Reading<Renaming, (), Renamed>),
}

/// A scene that was read.
#[derive(Debug)]
struct ReadScene {
    place: ProjectPath,
    scene: OpenScene,
    /// What its unsaved edits are kept under.
    kept_as: SceneName,
    came: Came,
    troubles: Vec<Trouble>,
    /// When the file was written last.
    saved_at: Option<UnixMillis>,
}

impl Room {
    pub(crate) fn add_question(&mut self, order: Order) {
        let number = self.count();
        self.questions.waiting.push_back(Waiting {
            order,
            number,
            until: None,
        });
    }

    /// Answers what can be answered now.
    pub(crate) fn answer_questions(&mut self) {
        loop {
            if let Some(answering) = self.questions.open.take() {
                self.questions.open = self.finish(answering);
                if self.questions.open.is_some() {
                    return;
                }
            }
            let Some(Waiting { order, number, .. }) = self.next_order() else {
                return;
            };
            let Order {
                project,
                asker: _,
                wish,
                seat,
            } = order;
            drop(seat);
            if project.is_some() && project != self.project_number() {
                wish.refuse(DeskError::OtherProject);
            } else {
                self.begin(wish, number);
            }
        }
    }

    /// Returns the next order that can be done now. One that closes scenes waits for their saves.
    ///
    /// All of them wait for a drag that the person let go before. It is a step of the scene as soon as the
    /// engine says where the things are. An agent also waits for one that goes on, and only its own later questions
    /// wait behind that.
    fn next_order(&mut self) -> Option<Waiting> {
        if let Some(closing) = self.questions.closing.take() {
            self.questions.waiting.push_front(closing);
        }
        let mut held: Vec<Asker> = Vec::new();
        let mut at = 0_usize;
        let next = loop {
            let next = self.questions.waiting.get(at)?;
            if self.has_drag_let_go_before(next.number) {
                return None;
            }
            let asker = next.order.asker;
            let is_behind = held.contains(&asker);
            let reason = self.reason_to_wait(&next.order);
            if reason.is_none() && !is_behind {
                break self.questions.waiting.remove(at)?;
            }
            let is_the_end = self.questions.is_the_end;
            let next = self.questions.waiting.get_mut(at)?;
            let now = Instant::now();
            // Those behind it wait at the same time, so a long row takes no longer than one.
            let until = *next
                .until
                .get_or_insert_with(|| now.checked_add(END).unwrap_or(now));
            if let Some(reason) = reason
                && !is_behind
                && (is_the_end || until <= now || next.order.wish.is_cancelled())
            {
                let late = self.questions.waiting.remove(at)?;
                late.order.wish.refuse(reason);
                continue;
            }
            held.push(asker);
            at = at.saturating_add(1);
        };
        let is_early = match &next.order.wish {
            Wish::CloseScene { scene, .. } | Wish::RenameScene { from: scene, .. } => {
                self.disk.is_saving(Some(scene))
            }
            Wish::CloseProject { .. } | Wish::OpenProject { .. } => self.disk.is_saving(None),
            Wish::WhoUses(..)
            | Wish::CopyScene { .. }
            | Wish::CallOff { .. }
            | Wish::FinishEdits(_)
            | Wish::Ask(_) => false,
        };
        if is_early {
            self.questions.closing = Some(next);
            return None;
        }
        Some(next)
    }

    /// Returns why an agent has to wait with this, if it has to.
    fn reason_to_wait(&self, order: &Order) -> Option<DeskError> {
        if order.asker == Asker::Person || order.project != self.project_number() {
            return None;
        }
        if self.person_is_asked() && !only_looks(&order.wish) {
            return Some(DeskError::PersonIsAsked);
        }
        // Those that wait behind it are in the same scene.
        let drag = self.drag.as_ref()?;
        ends_a_drag(&order.wish, drag.scene()).then_some(DeskError::PersonIsMoving)
    }

    fn begin(&mut self, wish: Wish, number: u64) {
        let mut drags = self.drag.iter().chain(&self.next_drags);
        // An agent waited until there is none.
        if drags.any(|drag| ends_a_drag(&wish, drag.scene())) {
            self.end_drag_before(number);
        }
        match wish {
            Wish::OpenProject {
                folder,
                unsaved,
                reply,
            } => self.open_project(folder, &unsaved, reply),
            Wish::CloseProject { unsaved, reply } => answer(reply, || {
                may_close(self.scenes.iter(), &unsaved)?;
                self.close_project();
                Ok::<(), DeskError>(())
            }),
            Wish::CloseScene {
                scene,
                unsaved,
                reply,
            } => answer(reply, || {
                may_close(self.scenes.get(&scene), &unsaved)?;
                let is_closed = self.close_scene(&scene);
                is_closed
                    .then_some(())
                    .ok_or(DeskError::Refused(Refusal::SceneNotOpen))
            }),
            Wish::WhoUses(scene, reply) => self.who_uses(scene, reply),
            Wish::CopyScene { from, to, reply } => self.copy_scene(from, to, reply),
            Wish::RenameScene {
                from,
                to,
                follow,
                reply,
            } => self.rename_scene(from, to, follow, reply),
            Wish::CallOff {
                scene,
                gesture,
                reply,
            } => answer(reply, || edits::call_off(self, &scene, Gesture(gesture))),
            Wish::FinishEdits(reply) => reply.give(()),
            Wish::Ask(asked) => self.answer_one(asked, number),
        }
    }

    fn answer_one(&mut self, asked: Asked, number: u64) {
        match asked {
            Asked::LoadScene(question, reply) => self.load_scene(question, reply),
            Asked::ForgetWork(question, reply) => {
                answer(reply, || self.forget_work(&question.scene));
            }
            Asked::SaveScene(question, reply) => {
                if let Some(reply) = wanted(reply) {
                    self.disk.save(&mut self.scenes, &question, reply);
                }
            }
            Asked::AnswerFileChange(question, reply) => {
                let scene = question.scene.clone();
                self.look_at_file(&scene, question, reply, Answering::AnswerFileChange);
            }
            Asked::CompareWithFile(question, reply) => {
                let scene = question.scene.clone();
                self.look_at_file(&scene, question, reply, Answering::Compare);
            }
            Asked::KeepBoth(question, reply) => {
                let scene = question.scene.clone();
                self.look_at_file(&scene, question, reply, Answering::KeepBoth);
            }
            Asked::EditScene(question, reply) => {
                let Some(reply) = wanted(reply) else { return };
                let reply = self.counts_for(&question.command.author, reply);
                match words::command(question.command) {
                    Ok(command) => self.edit_scene(question.scene, command, reply),
                    Err(refusal) => reply.refuse(refusal),
                }
            }
            Asked::MoveThings(question, reply) => {
                if let Some(reply) = wanted(reply) {
                    let reply = self.counts_for(&question.author, reply);
                    self.go_on_moving(Moving::new(Wanted::By(question), number, reply));
                }
            }
            Asked::PlaceThings(question, reply) => {
                if let Some(reply) = wanted(reply) {
                    let reply = self.counts_for(&question.author, reply);
                    self.go_on_moving(Moving::new(Wanted::To(question), number, reply));
                }
            }
            Asked::GroupThings(question, reply) => {
                if let Some(reply) = wanted(reply) {
                    let reply = self.counts_for(&question.author, reply);
                    self.go_on_moving(Moving::new(Wanted::Group(question), number, reply));
                }
            }
            Asked::UngroupThings(question, reply) => {
                if let Some(reply) = wanted(reply) {
                    let reply = self.counts_for(&question.author, reply);
                    self.go_on_moving(Moving::new(Wanted::Ungroup(question), number, reply));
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
                answer(reply, || {
                    looks::read_thing(&self.scenes, self.view.shown(), &question)
                });
            }
            Asked::ReadTree(question, reply) => {
                answer(reply, || looks::read_tree(&self.scenes, &question));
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
                Read::Done((), reply, project) => {
                    reply.give(self.project_opened(project));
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
            Answering::WhoUses(reading) => match reading.look() {
                Read::Done((), reply, uses) => {
                    reply.give(uses);
                    None
                }
                Read::Open(reading) => Some(Answering::WhoUses(reading)),
                Read::Answered => None,
            },
            Answering::CopyScene(reading) => match reading.look() {
                Read::Done((), reply, ()) => {
                    reply.give(());
                    None
                }
                Read::Open(reading) => Some(Answering::CopyScene(reading)),
                Read::Answered => None,
            },
            Answering::RenameScene(reading) => match reading.look_to_the_end() {
                Read::Done(question, reply, renamed) => {
                    self.scene_is_renamed(&question, reply, renamed);
                    None
                }
                Read::Open(reading) => Some(Answering::RenameScene(reading)),
                Read::Answered => None,
            },
            Answering::Compare(reading) => match reading.look() {
                Read::Done(question, reply, now) => {
                    answer(reply, || self.compare(&question, now));
                    None
                }
                Read::Open(reading) => Some(Answering::Compare(reading)),
                Read::Answered => None,
            },
            Answering::KeepBoth(reading) => match reading.look() {
                Read::Done(question, reply, now) => {
                    answer(reply, || self.keep_both(&question, now));
                    None
                }
                Read::Open(reading) => Some(Answering::KeepBoth(reading)),
                Read::Answered => None,
            },
            Answering::EditScene(asking) => {
                let bell = self.waker().clone();
                let asking = asking.look(self, &bell).map(Box::new);
                asking.map(Answering::EditScene)
            }
            Answering::BringScenes(reading) => match reading.look() {
                Read::Done((scene, command), reply, ()) => self.run_command(scene, command, reply),
                Read::Open(reading) => Some(Answering::BringScenes(Box::new(reading))),
                Read::Answered => None,
            },
            Answering::MoveThings(moving) => {
                let bell = self.waker().clone();
                let moving = moving.look(self, &bell).map(Box::new);
                moving.map(Answering::MoveThings)
            }
        }
    }

    fn edit_scene(&mut self, scene: PathInProject, command: Command, reply: Reply<SceneEdited>) {
        let (new, pictures) = (command.other_scenes(), command.sky_pictures());
        let reads_files = !new.is_empty() || !pictures.is_empty();
        let project = self.folder().filter(|_| reads_files).cloned();
        self.questions.open = if let Some(project) = project {
            let (uses, into) = (Uses::new(project.clone(), &self.scenes), scene.clone());
            let check = move || {
                sky::check(&project, &pictures)?;
                uses.check(&into, &new)
            };
            let reading = Reading::start((scene, command), reply, &self.bell, check);
            reading.map(|reading| Answering::BringScenes(Box::new(reading)))
        } else {
            self.run_command(scene, command, reply)
        };
    }

    fn run_command(
        &mut self,
        scene: PathInProject,
        command: Command,
        reply: Reply<SceneEdited>,
    ) -> Option<Answering> {
        let asking = Editing::new(scene, command, reply).run(self);
        asking.map(|asking| Answering::EditScene(Box::new(asking)))
    }

    fn go_on_moving(&mut self, moving: Moving) {
        let bell = self.waker().clone();
        let moving = moving.look(self, &bell).map(Box::new);
        self.questions.open = moving.map(Answering::MoveThings);
    }

    fn open_project(&mut self, folder: ProjectFolder, unsaved: &Unsaved, reply: Reply<Opened>) {
        let Some(reply) = wanted(reply) else { return };
        if let Err(error) = may_close(self.scenes.iter(), unsaved) {
            return reply.refuse(error);
        }
        // The old one closes also when the new one cannot be opened.
        self.close_project();
        let reading = Reading::start((), reply, &self.bell, move || {
            let opened = folder.open();
            opened.map_err(|error| read::refuse_project(&error))
        });
        self.questions.open = reading.map(Answering::OpenProject);
    }

    fn close_project(&mut self) {
        let scenes = self.scenes.iter().map(|opened| opened.path.clone());
        for scene in scenes.collect::<Vec<PathInProject>>() {
            self.close_scene(&scene);
        }
        self.project_closed();
    }

    /// Closes a scene with its unsaved edits. Returns false when it is not open.
    fn close_scene(&mut self, scene: &PathInProject) -> bool {
        let Some(closed) = self.scenes.close(scene) else {
            return false;
        };
        self.forget_changes(scene);
        self.circles.closed(scene);
        self.disk.closed(&closed);
        self.view.close(scene);
        true
    }

    fn forget_work(&mut self, scene: &PathInProject) -> Result<Done, Refusal> {
        let project = self.folder().ok_or(Refusal::NoProject)?;
        let place = read::find(scene, project)?;
        let open = self.scenes.at(&place);
        let name = open.map_or_else(
            || disk::name_of(&place, project),
            |opened| opened.kept_as.clone(),
        );
        self.disk.forget(name, open.map(|opened| &opened.path));
        Ok(Done::new())
    }

    fn load_scene(&mut self, question: LoadScene, reply: Reply<Loaded>) {
        let Some(reply) = wanted(reply) else { return };
        let Some(project) = self.folder().cloned() else {
            return reply.refuse(Refusal::NoProject);
        };
        if self.scenes.put_in_front(&question.scene) {
            self.circles.opened(&question.scene);
            self.view.show(&question.scene);
            return reply.give(self.loaded(&question.scene));
        }
        let folder = self.disk.work_folder().cloned();
        // The scene can be on its way to the disk, or its kept edits on their way out.
        let writes = self.disk.wait_for_writes();
        let path = question.scene.clone();
        let read = move || {
            writes.until_done();
            let place = read::find(&path, &project)?;
            let kept_as = disk::name_of(&place, &project);
            let work = folder.map(|folder| disk::look_for_work(&folder, &place, &kept_as));
            let (back, came, troubles) = work.unwrap_or_default();
            // Asked before the file is read: when another program writes now, the watch finds both.
            let saved_at = disk::saved_at(&place);
            let scene = back.map_or_else(|| read::read(&place), Ok)?;
            Ok(ReadScene {
                place,
                scene,
                kept_as,
                came,
                troubles,
                saved_at,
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
        let number = self.count();
        self.scenes.add(open::Opened {
            path: path.clone(),
            number,
            place: read.place,
            kept_as: read.kept_as,
            came_back: read.came == Came::Back && read.scene.has_unsaved_edits(),
            scene: read.scene,
            file: SceneFile::Known,
            saved_at: read.saved_at,
        });
        self.circles.opened(path);
        self.view.show(path);
        self.tell_changes(path, SceneChanges::everything());
        for trouble in read.troubles {
            self.tell_problem(path, trouble);
        }
        reply.give(self.loaded(path));
    }

    /// Says whether anything stands in a scene.
    fn loaded(&self, scene: &PathInProject) -> Loaded {
        let opened = self.scenes.get(scene);
        Loaded::new(opened.is_some_and(|it| it.scene.document().things().next().is_none()))
    }

    /// Looks at the file of a scene that another program changed, for a question about it.
    fn look_at_file<Q: Send + 'static, A: Send + 'static>(
        &mut self,
        scene: &PathInProject,
        question: Q,
        reply: Reply<A>,
        then: fn(Reading<Q, A, Look>) -> Answering,
    ) {
        let Some(reply) = wanted(reply) else { return };
        let Some(opened) = self.scenes.get(scene) else {
            return reply.refuse(Refusal::SceneNotOpen);
        };
        if !matches!(
            opened.file(),
            SceneFile::Changed | SceneFile::NoScene { .. }
        ) {
            return reply.refuse(Refusal::NothingAsked);
        }
        let (place, known) = (opened.place.clone(), opened.scene.known());
        let read = move || {
            let now = look(&place, &known);
            now.map_err(|error| read::refuse_file(&error))
        };
        let reading = Reading::start(question, reply, &self.bell, read);
        self.questions.open = reading.map(then);
    }
}

/// Whether this changes no scene and no file.
const fn only_looks(wish: &Wish) -> bool {
    matches!(
        wish,
        Wish::WhoUses(..)
            | Wish::Ask(
                Asked::LookAtScene(..)
                    | Asked::CompareWithFile(..)
                    | Asked::ListThings(..)
                    | Asked::ReadThing(..)
                    | Asked::ReadTree(..)
                    | Asked::CopyThings(..)
                    | Asked::ListSteps(..)
            )
    )
}

/// Whether a drag in this scene ends before this.
///
/// Its things would leave the view, or it would miss in the file or in the list of steps. An edit does not end it,
/// because an agent can work while the person drags.
fn ends_a_drag(wish: &Wish, dragged: &PathInProject) -> bool {
    let about = match wish {
        // Another scene comes in front, or none.
        Wish::OpenProject { .. }
        | Wish::CloseProject { .. }
        | Wish::FinishEdits(_)
        | Wish::Ask(Asked::LoadScene(..)) => {
            return true;
        }
        Wish::CloseScene { scene, .. }
        | Wish::CopyScene { from: scene, .. }
        | Wish::RenameScene { from: scene, .. } => scene,
        Wish::Ask(Asked::Undo(question, _)) => &question.scene,
        Wish::Ask(Asked::Redo(question, _)) => &question.scene,
        Wish::Ask(Asked::GoToStep(question, _)) => &question.scene,
        Wish::Ask(Asked::SaveScene(question, _)) => &question.scene,
        Wish::Ask(Asked::AnswerFileChange(question, _)) => &question.scene,
        Wish::Ask(Asked::KeepBoth(question, _)) => &question.scene,
        // An agent has no gesture of the person to call off.
        Wish::WhoUses(..) | Wish::CallOff { .. } | Wish::Ask(_) => return false,
    };
    about == dragged
}

/// Refuses to close scenes with unsaved edits, unless somebody was asked about these very edits. An
/// agent can edit while the person decides, or a save can fail.
fn may_close<'s>(
    scenes: impl IntoIterator<Item = &'s open::Opened>,
    unsaved: &Unsaved,
) -> Result<(), DeskError> {
    let scenes: Vec<UnsavedScene> = scenes
        .into_iter()
        .filter_map(open::Opened::unsaved)
        .collect();
    let may_go = match unsaved {
        Unsaved::Keep => scenes.is_empty(),
        Unsaved::ThrowAway(asked) => scenes.iter().all(|scene| asked.contains(scene)),
    };
    if may_go {
        Ok(())
    } else {
        Err(DeskError::UnsavedEdits(scenes))
    }
}

/// Answers a question that needs only memory.
fn answer<A, E: Into<DeskError>>(reply: Reply<A>, work: impl FnOnce() -> Result<A, E>) {
    if let Some(reply) = wanted(reply) {
        reply.send(work().map_err(Into::into));
    }
}

/// Leaves out a question that was taken back while it waited behind another one.
fn wanted<A>(reply: Reply<A>) -> Option<Reply<A>> {
    (!reply.is_cancelled()).then_some(reply)
}
