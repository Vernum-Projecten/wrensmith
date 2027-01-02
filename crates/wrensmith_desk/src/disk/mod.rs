// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What happens on the disk with the scenes that are open.
//!
//! One thread writes: saves, and the unsaved edits for a crash. It does one thing after the other,
//! so an older save never comes after a newer one. Another thread looks whether a file of a scene
//! changed outside.

mod keep;
mod watch;
mod worker;

use std::io::ErrorKind;

use tracing::error;
use wrensmith_link::Trouble;
use wrensmith_link::message::{
    AnswerFileChange, FileAnswer, PathInProject, ReasonCode, Refusal, SaveScene, SceneEdited,
    SceneFile, SceneState, StepNumber, Text, UnixMillis,
};
use wrensmith_project::{SaveError, WrongFolder};
#[cfg(test)]
use wrensmith_scene::file::Known;
use wrensmith_scene::file::{Fingerprint, Look, ReadError, SaveSceneError, Saved, SceneName};
use wrensmith_scene::{Done, ReadAgainError};

use crate::ask::Reply;
use crate::bell::Bell;
use crate::closing::{NotWritten, Writes};
use crate::open::{Opened, Scenes};
use crate::questions::moment;
use crate::read::{describe, explain_mistake, refuse_folder, too_large};
use crate::room::Room;
use keep::Keeper;
pub(crate) use keep::{Came, look_for_work, name_of};
use watch::{Seen, Watch};
use worker::{Finished, Job, Worker};
pub(crate) use worker::{Wait, saved_at};

/// The two threads for the files of scenes.
pub(crate) struct Disk {
    worker: Worker,
    watch: Watch,
    keeper: Keeper,
    /// The scenes with a save on its way, once for each save.
    saving: Vec<PathInProject>,
    bell: Bell,
}

impl Disk {
    /// Keeps unsaved edits in a folder. Without one nothing is kept for a crash.
    pub(crate) fn new(folder: Option<std::path::PathBuf>, bell: Bell) -> Self {
        let mut keeper = Keeper::default();
        keeper.folder = folder;
        Self {
            worker: Worker::default(),
            watch: Watch::default(),
            keeper,
            saving: Vec::new(),
            bell,
        }
    }

    pub(crate) const fn work_folder(&self) -> Option<&std::path::PathBuf> {
        self.keeper.folder.as_ref()
    }

    /// Returns something that waits until all is written that was asked for before.
    pub(crate) fn wait_for_writes(&mut self) -> Wait {
        self.worker.wait(&self.bell)
    }

    /// Hands over a job. Returns it when nobody writes.
    fn start(&mut self, job: Job) -> Option<Job> {
        let refused = self.worker.start(job, &self.bell);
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

    /// Notes a scene that came, with what is known of its kept edits.
    pub(crate) fn opened(&mut self, path: &PathInProject, came: Came) {
        self.keeper.opened(path, came);
    }

    /// Throws away the kept edits of a scene that was closed.
    pub(crate) fn closed(&mut self, opened: &Opened) {
        if let Some(job) = self.keeper.closed(opened) {
            self.start(job);
        }
    }

    /// Lets what is kept of an open scene follow its new name. `old` is what it was kept under.
    pub(crate) fn renamed(&mut self, from: &PathInProject, opened: &Opened, old: SceneName) {
        if let Some(job) = self.keeper.renamed(from, opened, old) {
            self.start(job);
        }
    }

    /// Throws away the edits that a crash left of a scene. When it is open, `open` is its name, and
    /// its unsaved edits are kept again from now on.
    pub(crate) fn forget(&mut self, name: SceneName, open: Option<&PathInProject>) {
        if let Some(folder) = self.keeper.folder.clone() {
            let claims = true;
            self.start(Job::Forget {
                folder,
                name,
                claims,
            });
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

    /// Starts to save a scene.
    pub(crate) fn save(
        &mut self,
        scenes: &mut Scenes,
        question: &SaveScene,
        reply: Reply<SceneState>,
    ) {
        let path = &question.scene;
        let Some(opened) = scenes.get_mut(path) else {
            return reply.refuse(Refusal::SceneNotOpen);
        };
        if !opened.scene.has_unsaved_edits() && opened.file == SceneFile::Known {
            return reply.give(opened.state());
        }
        let job = Job::Save {
            path: path.clone(),
            place: opened.place.clone(),
            to_save: opened.scene.to_save(),
            reply,
        };
        if let Some(keep) = self.keeper.before_save(opened) {
            self.start(keep);
        }
        match self.start(job) {
            Some(Job::Save { reply, .. }) => reply.refuse(Refusal::NotAnswered),
            _ => self.saving.push(path.clone()),
        }
    }

    fn finished(&mut self) -> Option<Finished> {
        let finished = self.worker.take();
        if let Some(Finished::Saved { path, .. }) = &finished
            && let Some(at) = self.saving.iter().position(|scene| scene == path)
        {
            self.saving.swap_remove(at);
        }
        if finished.is_none() && !self.worker.is_running() {
            self.lost_the_worker();
        }
        finished
    }

    #[cfg(test)]
    pub(crate) const fn is_idle(&self) -> bool {
        self.worker.is_idle()
    }

    /// Leaves it as after a panic of the thread that writes.
    #[cfg(test)]
    pub(crate) fn lose_the_thread(&mut self, saving: PathInProject, scenes: &Scenes) {
        self.worker.lose_the_thread();
        self.saving.push(saving);
        drop(self.keeper.jobs(scenes, true));
    }

    #[cfg(test)]
    pub(crate) fn may_try_again(&mut self) -> bool {
        self.keeper.may_try_again()
    }

    #[cfg(test)]
    pub(crate) fn is_missing(&self, opened: &Opened) -> bool {
        self.keeper.is_missing(opened).is_some()
    }

    /// Keeps edits only before a save from now on.
    #[cfg(test)]
    pub(crate) const fn keep_only_before_saves(&mut self) {
        self.keeper.rests = true;
    }

    #[cfg(test)]
    pub(crate) fn rest(&mut self, time: std::time::Duration) {
        self.start(Job::Rest(time));
    }
}

impl std::fmt::Debug for Disk {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Disk")
            .field("saving", &self.saving)
            .finish_non_exhaustive()
    }
}

impl Room {
    /// Takes what the threads found out, and gives them new work. Call it in each round.
    pub(crate) fn work_with_the_disk(&mut self) {
        self.take_finished();
        while let Some(seen) = self.disk.watch.take() {
            self.take_look(seen);
        }
        let disk = &mut self.disk;
        for job in disk.keeper.jobs(&self.scenes, false) {
            disk.start(job);
        }
        self.tell_about_the_folder();
    }

    /// Watches the files of the scenes that are open now. Call it at the end of a round, because the desk can rest for
    /// long after it.
    pub(crate) fn watch_the_files(&mut self) {
        self.disk.watch.follow(&self.scenes, &self.disk.bell);
    }

    /// Keeps all unsaved edits before the desk closes, and says which ones are not on the disk then.
    pub(crate) fn finish_with_the_disk(&mut self, writes: Writes) {
        writes.are_left(self.unsaved_scenes());
        // What a save on its way has is not unsaved any more.
        self.disk.wait_for_writes().until_done();
        self.take_finished();
        writes.are_left(self.unsaved_scenes());
        writes.can_be_copied(self.scenes.iter().filter_map(Opened::copy).collect());
        for job in self.disk.keeper.jobs(&self.scenes, true) {
            self.disk.start(job);
        }
        self.disk.wait_for_writes().until_done();
        self.take_finished();
        let missing = self.scenes.iter().filter_map(|opened| {
            let trouble = self.disk.keeper.is_missing(opened)?;
            Some(NotWritten {
                scene: opened.path.clone(),
                reason: trouble.into_reason(),
            })
        });
        writes.are_done(missing.collect());
    }

    pub(crate) fn unsaved_scenes(&self) -> Vec<PathInProject> {
        let scenes = self.scenes.iter();
        let unsaved = scenes.filter(|opened| opened.scene.has_unsaved_edits());
        unsaved.map(|opened| opened.path.clone()).collect()
    }

    fn take_finished(&mut self) {
        while let Some(finished) = self.disk.finished() {
            match finished {
                Finished::Saved {
                    path,
                    result,
                    reply,
                } => match self.is_saved(&path, result) {
                    Ok(state) => reply.give(state),
                    Err(refusal) => reply.refuse(refusal),
                },
                Finished::Kept { path, result } => {
                    if let Some(trouble) = self.disk.keeper.is_kept(&path, result) {
                        self.tell_problem(&path, trouble);
                    }
                }
            }
        }
    }

    /// Takes note of a save, and says what the person hears of it.
    pub(crate) fn is_saved(
        &mut self,
        path: &PathInProject,
        result: Result<(Saved, Option<UnixMillis>), SaveSceneError>,
    ) -> Result<SceneState, Refusal> {
        let (saved, saved_at) = result.map_err(|error| match error {
            SaveSceneError::ChangedOutside => Refusal::FileChanged,
            SaveSceneError::Unknown(ReadError::System { source, .. })
            | SaveSceneError::Save(SaveError::Lookup { source, .. })
                if let Some(wrong) = WrongFolder::of(&source) =>
            {
                refuse_folder(wrong)
            }
            error => not_saved(&error),
        })?;
        let noted = self.edit(path, |opened| {
            opened.scene.was_saved(saved);
            opened.saved_at = saved_at;
            opened.file = SceneFile::Known;
            opened.came_back = opened.came_back && opened.scene.has_unsaved_edits();
            Ok::<_, ()>((opened.state(), Done::default()))
        });
        match noted {
            Some(Ok(state)) => Ok(state),
            // Closing waits for the save, so this comes only when the project went another way.
            _ => Err(Refusal::SceneNotOpen),
        }
    }

    /// Hears of a look that began earlier, perhaps at another scene or when it knew something else of its file.
    #[cfg(test)]
    pub(crate) fn hear_late(
        &mut self,
        (path, number, known): (PathInProject, u64, Known),
        text: String,
    ) {
        let look = Ok(Look::Changed(text));
        self.take_look(Seen {
            path,
            number,
            known,
            look,
            saved_at: None,
        });
    }

    /// Does what belongs to a file that another program changed, or that is there again.
    fn take_look(&mut self, seen: Seen) {
        let Seen {
            path,
            number,
            known,
            look,
            saved_at,
        } = seen;
        // It was found under a name that it loses now.
        if self.is_renamed_now(&path) {
            return;
        }
        let mut refused = None;
        self.edit(&path, |opened| {
            // The scene was saved meanwhile, or this one is of another project. The watch looks again.
            if opened.number != number || opened.scene.known() != known {
                return Ok::<_, ()>(((), Done::default()));
            }
            // Without an answer of the disk, what it said last is the best that anybody knows.
            if look.is_ok() {
                opened.saved_at = saved_at;
            }
            let (file, done) = match look {
                Ok(Look::Same) => (SceneFile::Known, Done::default()),
                Ok(Look::Gone) => {
                    if opened.file != SceneFile::Gone {
                        opened.scene.file_is_gone();
                    }
                    (SceneFile::Gone, Done::default())
                }
                Ok(Look::Changed(text)) => match opened.scene.read_again(&text) {
                    Ok(done) => (SceneFile::Known, done),
                    Err(ReadAgainError::InTheWay(_)) => (SceneFile::Changed, Done::default()),
                    Err(ReadAgainError::NoScene(mistake)) => {
                        let line = u32::try_from(mistake.line).ok();
                        (SceneFile::NoScene { line }, Done::default())
                    }
                    Err(error) => {
                        refused = Some(describe(&error));
                        (SceneFile::NoScene { line: None }, Done::default())
                    }
                },
                Ok(Look::NoText { line, .. }) => {
                    let line = u32::try_from(line).ok();
                    (SceneFile::NoScene { line }, Done::default())
                }
                Ok(Look::TooLarge(_)) => (SceneFile::NoScene { line: None }, Done::default()),
                Err(_) => (SceneFile::Unknown, Done::default()),
            };
            opened.file = file;
            Ok(((), done))
        });
        if let Some(why) = refused {
            let trouble = Trouble::new(ReasonCode::SceneBroken, why.clone()).with(&why);
            self.tell_problem(&path, trouble);
        }
    }

    /// Carries out what the person chose when the file and the scene differ. `now` is what the file has.
    pub(crate) fn answer_file_change(
        &mut self,
        question: &AnswerFileChange,
        now: Look,
    ) -> Result<SceneEdited, Refusal> {
        let done = self.edit(&question.scene, |opened| {
            if let Some(seen) = &question.seen {
                let is_it = match &now {
                    Look::Same => true,
                    Look::Changed(text) => moment(opened, text) == *seen,
                    _ => false,
                };
                if !is_it {
                    return Err(Refusal::CompareAgain);
                }
            }
            let taken = match (question.answer, now) {
                (_, Look::Same) => Ok(Done::default()),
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
                    let trouble =
                        Trouble::new(ReasonCode::NotUtf8, "The file is not text in UTF-8.");
                    Err(trouble.in_scene(u32::try_from(line).ok()))
                }
                (FileAnswer::TakeFile, Look::TooLarge(_)) => Err(too_large().in_scene(None)),
                (FileAnswer::TakeFile, Look::Gone) => Err(Refusal::SceneNotFound),
                (FileAnswer::KeepScene, Look::Gone) => {
                    opened.scene.file_is_gone();
                    Ok(Done::default())
                }
                (FileAnswer::KeepScene, Look::Changed(text)) => {
                    opened.scene.keep_over(Fingerprint::of(text.as_bytes()));
                    Ok(Done::default())
                }
                (
                    FileAnswer::KeepScene,
                    Look::NoText { fingerprint, .. } | Look::TooLarge(fingerprint),
                ) => {
                    opened.scene.keep_over(fingerprint);
                    Ok(Done::default())
                }
                // A newer app knows another answer.
                _ => Err(Refusal::NotUnderstood),
            };
            let taken = taken?;
            opened.file = SceneFile::Known;
            let mut edited = SceneEdited::default();
            edited.step = taken.step.map(|step| StepNumber(step.number()));
            Ok((edited, taken))
        });
        done.unwrap_or(Err(Refusal::SceneNotOpen))
    }
}

/// Says why a scene is not written.
pub(crate) fn not_saved(error: &SaveSceneError) -> Refusal {
    if let SaveSceneError::NotReadable(mistake) = error {
        // The log has no words of the project.
        error!(line = mistake.line, "the new text of a scene is no scene");
        let why = describe(mistake);
        let line = mistake.line.to_string();
        let trouble = Trouble::new(ReasonCode::TextNotReadable, why.clone()).with(&line);
        return Refusal::NotSaved {
            problem: Text::shortened(&format!(
                "Wrensmith made a mistake in line {line} of the new text: {why}. The file stays as it was."
            )),
            reason: Some(trouble.into_reason()),
        };
    }
    let why = describe(error);
    let code = why_not_written(error);
    let trouble = Trouble::new(code, why.clone());
    let trouble = match code {
        ReasonCode::NotWritten => trouble.with(&why),
        _ => trouble,
    };
    Refusal::NotSaved {
        problem: Text::shortened(&why),
        reason: Some(trouble.into_reason()),
    }
}

/// Names what a person can do something about, when the system says it clearly enough.
fn why_not_written(error: &SaveSceneError) -> ReasonCode {
    let SaveSceneError::Save(error) = error else {
        return ReasonCode::NotWritten;
    };
    let source = match error {
        SaveError::ReadOnly(_) => return ReasonCode::MayNotWrite,
        SaveError::Folder { source, .. }
        | SaveError::Lookup { source, .. }
        | SaveError::Write { source, .. }
        | SaveError::Replace { source, .. } => source,
        _ => return ReasonCode::NotWritten,
    };
    match source.kind() {
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => ReasonCode::DiskFull,
        ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => ReasonCode::MayNotWrite,
        _ => ReasonCode::NotWritten,
    }
}
