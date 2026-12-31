// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What happens on the disk with the scenes that are open, away from the loop that draws.
//!
//! One thread writes: saves, and the unsaved edits for a crash. It does one thing after the other,
//! so an older save never comes after a newer one. Another thread looks whether a file of a scene
//! changed outside.
//!
//! The app does not use `wrensmith_desk` yet, which has this too. A repair here belongs there as well, and this goes when
//! the app uses it.

mod keep;
#[cfg(test)]
mod tests;
mod watch;
mod worker;

use std::time::Duration;

use bevy::app::{App, Plugin};
use bevy::ecs::change_detection::Mut;
use bevy::ecs::resource::Resource;
use bevy::ecs::world::World;
use tracing::error;
use wrensmith_link::engine::Reply;
use wrensmith_link::message::{
    Event, FolderFound, PathInProject, ReasonCode, Refusal, SaveScene, SceneFile, SceneState, Text,
};
use wrensmith_project::{ProjectRoot, SaveError, WrongFolder};
use wrensmith_scene::file::{Look, ReadError, SaveSceneError};
use wrensmith_scene::{Changes, ReadAgainError};

use crate::scene::{self, Files, Problems, Scenes, describe, explain_mistake, split_done};
use crate::trouble::Trouble;
use keep::Keeper;
pub(crate) use keep::{Came, look_for_work, name_of};
use watch::{Seen, Watch};
use worker::{Finished, Job, Worker};

/// How long the engine waits for the disk when it ends.
const LAST_WRITES: Duration = Duration::from_millis(400);

pub(crate) struct DiskPlugin;

impl Plugin for DiskPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Disk>();
    }
}

/// The two threads for the files of scenes.
#[derive(Default, Resource)]
pub(crate) struct Disk {
    worker: Worker,
    watch: Watch,
    keeper: Keeper,
    /// The scenes with a save on its way, once for each save.
    saving: Vec<PathInProject>,
}

impl Disk {
    /// Keeps unsaved edits in this folder from now on.
    pub(crate) fn keep_in(&mut self, folder: std::path::PathBuf) {
        self.keeper.folder = Some(folder);
    }

    pub(crate) const fn work_folder(&self) -> Option<&std::path::PathBuf> {
        self.keeper.folder.as_ref()
    }

    /// Returns something that waits until all is written that was asked for before.
    pub(crate) fn wait_for_writes(&mut self, files: &Files) -> worker::Wait {
        self.worker.wait(files)
    }

    /// Notes a scene that came, with what is known of its kept edits.
    pub(crate) fn opened(&mut self, path: &PathInProject, came: Came) {
        self.keeper.opened(path, came);
    }

    /// Throws away the kept edits of a scene that was closed.
    pub(crate) fn closed(&mut self, opened: &scene::Opened, files: &Files) {
        if let Some(job) = self.keeper.closed(opened) {
            self.start(job, files);
        }
    }

    /// Throws away the edits that a crash left of a scene. When it is open, `open` is its name, and
    /// its unsaved edits are kept again from now on.
    pub(crate) fn forget(&mut self, file: String, open: Option<&PathInProject>, files: &Files) {
        if let Some(folder) = self.keeper.folder.clone() {
            self.start(Job::Forget { folder, file }, files);
        }
        if let Some(open) = open {
            self.keeper.forgot(open);
        }
    }

    /// Whether a save of this scene is on its way, or of any scene when none is given.
    pub(crate) fn is_saving(&self, scene: Option<&PathInProject>) -> bool {
        match scene {
            Some(scene) => self.saving.contains(scene),
            None => !self.saving.is_empty(),
        }
    }

    /// Hands over a job. Returns it when nobody writes.
    fn start(&mut self, job: Job, files: &Files) -> Option<Job> {
        let refused = self.worker.start(job, files);
        if refused.is_some() {
            self.lost_the_worker();
        }
        refused
    }

    /// Whoever waits for its answers would wait for ever.
    fn lost_the_worker(&mut self) {
        self.saving.clear();
        self.keeper.lost();
    }

    fn take_finished(&mut self, world: &mut World) {
        while let Some(finished) = self.worker.take() {
            match finished {
                Finished::Saved {
                    path,
                    result,
                    reply,
                } => {
                    if let Some(at) = self.saving.iter().position(|scene| *scene == path) {
                        self.saving.swap_remove(at);
                    }
                    match is_saved(world, &path, result) {
                        Ok(state) => reply.give(state),
                        Err(refusal) => reply.refuse(refusal),
                    }
                }
                Finished::Kept { path, result } => {
                    if let Some(trouble) = self.keeper.is_kept(&path, result) {
                        scene::tell_problem(world, &path, trouble);
                    }
                }
            }
        }
        if !self.worker.is_running() {
            self.lost_the_worker();
        }
    }

    #[cfg(test)]
    pub(crate) fn is_idle(&self) -> bool {
        self.worker.is_idle()
    }

    /// Leaves it as after a panic of the thread that writes, with the kept edits on their way.
    #[cfg(test)]
    pub(crate) fn lose_the_thread(&mut self, scenes: &Scenes) {
        self.worker.lose_the_thread();
        drop(self.keeper.jobs(scenes, true));
    }
}

/// Starts to save a scene.
pub(crate) fn save(world: &mut World, question: &SaveScene, reply: Reply<SaveScene>) {
    let path = &question.scene;
    let taken = scene::edit(world, path, |opened| {
        let needs_none = !opened.scene.has_unsaved_edits() && opened.file == SceneFile::Known;
        let to_save = (!needs_none).then(|| (opened.scene.to_save(), opened.place.clone()));
        Ok::<_, ()>(((to_save, opened.state()), Changes::default()))
    });
    match taken {
        Some(Ok((Some((to_save, place)), _))) => {
            let job = Job::Save {
                path: path.clone(),
                place,
                to_save,
                reply,
            };
            let files = world.resource::<Files>().clone();
            world.resource_scope(|world, mut disk: Mut<Disk>| {
                let opened = world.resource::<Scenes>().get(path);
                if let Some(keep) = opened.and_then(|opened| disk.keeper.before_save(opened)) {
                    disk.start(keep, &files);
                }
                match disk.start(job, &files) {
                    Some(Job::Save { reply, .. }) => reply.refuse(Refusal::NotAnswered),
                    _ => disk.saving.push(path.clone()),
                }
            });
        }
        Some(Ok((None, state))) => reply.give(state),
        Some(Err(())) | None => reply.refuse(Refusal::SceneNotOpen),
    }
}

/// Takes what the threads found out, and gives them new work. Call it in each round.
pub(crate) fn work(world: &mut World) {
    world.resource_scope(|world, mut disk: Mut<Disk>| {
        disk.take_finished(world);
        while let Some(seen) = disk.watch.take() {
            take_look(world, seen);
        }
        let files = world.resource::<Files>().clone();
        let scenes = world.resource::<Scenes>();
        disk.watch.follow(scenes, &files);
        for job in disk.keeper.jobs(scenes, false) {
            disk.start(job, &files);
        }
    });
    // Any thread that opens a file can see that the folder is not in its place.
    let project = world.resource::<Files>().project();
    for wrong in project.iter().flat_map(ProjectRoot::take_seen) {
        let found = match wrong {
            WrongFolder::Away => FolderFound::Nothing,
            WrongFolder::Another => FolderFound::Another,
        };
        let event = Event::FolderMissing { found };
        world.resource_mut::<Problems>().push(event);
    }
}

/// Keeps all unsaved edits before the engine ends, and waits for the disk for a moment.
pub(crate) fn finish(world: &mut World) {
    world.resource_scope(|world, mut disk: Mut<Disk>| {
        let files = world.resource::<Files>().clone();
        // What a save on its way has is not unsaved any more.
        disk.worker.wait(&files).at_most(LAST_WRITES);
        disk.take_finished(world);
        for job in disk.keeper.jobs(world.resource::<Scenes>(), true) {
            disk.start(job, &files);
        }
        disk.worker.wait(&files).at_most(LAST_WRITES);
    });
}

fn is_saved(
    world: &mut World,
    path: &PathInProject,
    result: Result<wrensmith_scene::file::Saved, SaveSceneError>,
) -> Result<SceneState, Refusal> {
    let saved = result.map_err(|error| match error {
        SaveSceneError::ChangedOutside => Refusal::FileChanged,
        SaveSceneError::Unknown(ReadError::System { source, .. })
        | SaveSceneError::Save(SaveError::Lookup { source, .. })
            if let Some(wrong) = WrongFolder::of(&source) =>
        {
            scene::refuse_folder(wrong)
        }
        SaveSceneError::NotReadable(mistake) => {
            // The log has no words of the project.
            error!(line = mistake.line, "the new text of a scene is no scene");
            let why = describe(&mistake);
            let line = mistake.line.to_string();
            let trouble = Trouble::new(ReasonCode::TextNotReadable, why.clone()).with(&line);
            Refusal::NotSaved {
                problem: Text::shortened(&format!(
                    "Wrensmith made a mistake in line {line} of the new text: {why}. The file \
                     stays as it was."
                )),
                reason: Some(trouble.into_reason()),
            }
        }
        error => {
            let why = describe(&error);
            let trouble = Trouble::new(ReasonCode::FileRefused, why.clone()).with(&why);
            Refusal::NotSaved {
                problem: Text::shortened(&why),
                reason: Some(trouble.into_reason()),
            }
        }
    })?;
    let noted = scene::edit(world, path, |opened| {
        opened.scene.was_saved(saved);
        opened.file = SceneFile::Known;
        opened.came_back = opened.came_back && opened.scene.has_unsaved_edits();
        Ok::<_, ()>((opened.state(), Changes::default()))
    });
    match noted {
        Some(Ok(state)) => Ok(state),
        // Closing waits for the save, so this comes only when the project went another way.
        _ => Err(Refusal::SceneNotOpen),
    }
}

/// Does what belongs to a file that another program changed, or that is there again.
fn take_look(world: &mut World, seen: Seen) {
    let Seen { path, known, look } = seen;
    let mut refused = None;
    scene::edit(world, &path, |opened| {
        // The scene was saved meanwhile. The watch looks again.
        if opened.scene.known() != known {
            return Ok::<_, ()>(((), Changes::default()));
        }
        let (file, changes) = match look {
            Ok(Look::Same) => (SceneFile::Known, Changes::default()),
            Ok(Look::Gone) => {
                if opened.file != SceneFile::Gone {
                    opened.scene.file_is_gone();
                }
                (SceneFile::Gone, Changes::default())
            }
            Ok(Look::Changed(text)) => match opened.scene.read_again(&text) {
                Ok(done) => (SceneFile::Known, split_done(done).1),
                Err(ReadAgainError::InTheWay(_)) => (SceneFile::Changed, Changes::default()),
                Err(ReadAgainError::NoScene(mistake)) => {
                    let line = u32::try_from(mistake.line).ok();
                    (SceneFile::NoScene { line }, Changes::default())
                }
                Err(error) => {
                    refused = Some(describe(&error));
                    (SceneFile::NoScene { line: None }, Changes::default())
                }
            },
            Ok(Look::NoText { line, .. }) => {
                let line = u32::try_from(line).ok();
                (SceneFile::NoScene { line }, Changes::default())
            }
            Ok(Look::TooLarge(_)) => (SceneFile::NoScene { line: None }, Changes::default()),
            Err(_) => (SceneFile::Unknown, Changes::default()),
        };
        opened.file = file;
        Ok(((), changes))
    });
    if let Some(why) = refused {
        let trouble = Trouble::new(ReasonCode::SceneBroken, why.clone()).with(&why);
        scene::tell_problem(world, &path, trouble);
    }
}

/// Carries out what the person chose when the file and the scene differ. `now` is what the file has.
pub(crate) fn answer(
    world: &mut World,
    question: &wrensmith_link::message::AnswerFileChange,
    now: Look,
) -> Result<wrensmith_link::message::SceneEdited, Refusal> {
    use wrensmith_link::message::{FileAnswer, SceneEdited};
    use wrensmith_scene::file::Fingerprint;

    let done = scene::edit(world, &question.scene, |opened| {
        let taken = match (question.answer, now) {
            (_, Look::Same) => Ok(wrensmith_scene::Done::default()),
            (FileAnswer::TakeFile, Look::Changed(text)) => opened
                .scene
                .read_again_over_edits(&text)
                .map_err(|error| match error {
                    ReadAgainError::NoScene(mistake) => {
                        explain_mistake(&mistake).in_scene(u32::try_from(mistake.line).ok())
                    }
                    error => {
                        let why = describe(&error);
                        let trouble = Trouble::new(ReasonCode::SceneBroken, why.clone());
                        trouble.with(&why).in_scene(None)
                    }
                }),
            (FileAnswer::TakeFile, Look::NoText { line, .. }) => {
                let trouble = Trouble::new(ReasonCode::NotUtf8, "The file is not text in UTF-8.");
                Err(trouble.in_scene(u32::try_from(line).ok()))
            }
            (FileAnswer::TakeFile, Look::TooLarge(_)) => Err(scene::too_large().in_scene(None)),
            (FileAnswer::TakeFile, Look::Gone) => Err(Refusal::SceneNotFound),
            (FileAnswer::KeepScene, Look::Gone) => {
                opened.scene.file_is_gone();
                Ok(wrensmith_scene::Done::default())
            }
            (FileAnswer::KeepScene, Look::Changed(text)) => {
                opened.scene.keep_over(Fingerprint::of(text.as_bytes()));
                Ok(wrensmith_scene::Done::default())
            }
            (
                FileAnswer::KeepScene,
                Look::NoText { fingerprint, .. } | Look::TooLarge(fingerprint),
            ) => {
                opened.scene.keep_over(fingerprint);
                Ok(wrensmith_scene::Done::default())
            }
            // A newer app knows another answer.
            _ => Err(Refusal::NotUnderstood),
        };
        let (step, changes) = split_done(taken?);
        opened.file = SceneFile::Known;
        let mut edited = SceneEdited::default();
        edited.step = step;
        Ok((edited, changes))
    });
    done.unwrap_or(Err(Refusal::SceneNotOpen))
}
