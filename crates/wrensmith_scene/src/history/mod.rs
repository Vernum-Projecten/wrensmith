// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! An open scene with its list of undo.

mod keep_both;
#[cfg(feature = "saving")]
mod recovered;
mod step;
#[cfg(test)]
pub(crate) mod tests;
mod values;

use std::collections::VecDeque;
use std::sync::Arc;

use wrensmith_bsn::Mistake;

use crate::command::{Command, Gesture};
use crate::document::{Broken, Change, Changes, Document, Held, Seen, ThingId, Touched};
use crate::edit::{EditError, Types, Work};
use crate::file::{Fingerprint, Saved};
use crate::join::Start;
use crate::reload;
#[cfg(feature = "saving")]
pub(crate) use recovered::Steps;
pub(crate) use step::BeforeFile;
pub(crate) use step::Step;
pub use step::{StepId, StepView};
pub use values::FoundValues;

/// How much the list of undo may keep.
#[derive(Clone, Copy, Debug)]
struct Limits {
    steps: usize,
    /// About how many bytes all steps may take. The newest step always stays.
    bytes: usize,
}

const LIMITS: Limits = Limits {
    steps: 10_000,
    bytes: 64 << 20,
};

/// What the first edit of a gesture pushed out of the list of undo, while that gesture goes on. It
/// comes back when the gesture is cancelled.
#[derive(Debug)]
struct Aside {
    /// The step of the gesture.
    step: StepId,
    undone: Vec<Step>,
    saved: Option<usize>,
}

/// What a command, undo or a new look at the file did.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Done {
    /// The step in the list of undo, or nothing when all of it was so already.
    pub step: Option<StepId>,
    /// What the engine has to look at again.
    pub changes: Changes,
    /// What a copy of the scene has to hear.
    pub(crate) touched: Touched,
}

/// An edit of a command was refused. Nothing changed, also not by the other edits.
#[derive(Clone, Debug, Eq, PartialEq, thiserror::Error)]
#[error("edit {} of the command was refused", .edit.saturating_add(1))]
pub struct CommandError {
    /// Which edit it was, counted from 0.
    pub edit: usize,
    /// Why.
    #[source]
    pub reason: EditError,
}

/// Edits that are not in the file stand in the way of what is there now.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
#[error("{} unsaved edits are in the way", .edits.len())]
pub struct InTheWay {
    /// The steps that the file does not have. After undo behind a save, these are the steps that
    /// the file has and the scene does not.
    pub edits: Vec<StepView>,
    /// Whether there were more, which left the list of undo because it was full.
    pub and_older: bool,
}

/// A reason why a changed file was not taken. The scene is as it was.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum ReadAgainError {
    /// The file is no scene now. Another program may still be writing it.
    #[error("the file on the disk is no scene")]
    NoScene(#[from] Mistake),
    /// There are unsaved edits. The person decides.
    #[error(transparent)]
    InTheWay(#[from] InTheWay),
    /// The two scenes together are too large, or undo is broken.
    #[error("the file on the disk cannot take the place of this scene")]
    Refused(#[from] EditError),
}

/// A scene that people and AI work on.
///
/// Only commands change it, and each can be undone and done again.
///
/// ```
/// use wrensmith_scene::{Author, Command, Edit, OpenScene};
///
/// let mut scene = OpenScene::from_file("#Door\nSize(1)\n")?;
/// let door = scene.document().all_things()[0];
/// let edit = Edit::SetValue {
///     things: vec![door],
///     part: "Size".to_owned(),
///     field: "0".parse()?,
///     value: "2".to_owned(),
/// };
/// scene.run(&Command::new(Author::Person, vec![edit]))?;
/// assert_eq!(scene.document().write(), "#Door\nSize(2)\n");
/// scene.undo()?;
/// assert!(!scene.has_unsaved_edits());
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug)]
pub struct OpenScene {
    pub(crate) document: Document,
    /// The oldest step is the first.
    pub(crate) done: VecDeque<Step>,
    /// The step that is done again next is the last.
    pub(crate) undone: Vec<Step>,
    aside: Option<Aside>,
    pub(crate) next_step: u64,
    /// How many steps were done when the scene was last the same as its file. Nothing when no
    /// step leads there any more.
    pub(crate) saved: Option<usize>,
    /// The newest step with work of another program that the file has. Nothing when it has none, or when the person
    /// said that this scene goes over it.
    pub(crate) others_in_file: Option<StepId>,
    /// What was last read from the file or written to it.
    pub(crate) start: Arc<Start>,
    /// What the scene and the file both had, when the file has a step of another program that no redo leads to any more.
    pub(crate) left_at: Option<BeforeFile>,
    /// What the file had when it was last read or written. Nothing when there is no file.
    pub(crate) disk: Option<Fingerprint>,
    /// The saves that were taken and of which nobody told yet whether they worked.
    pub(crate) saving: Vec<Saved>,
    pub(crate) next_save: u64,
    /// The first save that can still tell something new.
    pub(crate) first_save: u64,
    pub(crate) forgot_unsaved: bool,
    /// The last step that the file had when it went away. Without an edit since then, it can come
    /// back with anything.
    pub(crate) went_at: Option<StepId>,
    /// The newest step that left the list because it was full.
    pub(crate) forgotten: StepId,
    limits: Limits,
    revision: u64,
}

impl OpenScene {
    /// Opens the text of a file that was just read.
    ///
    /// # Errors
    ///
    /// Returns the first mistake with its line.
    pub fn from_file(text: &str) -> Result<Self, Mistake> {
        let mut scene = Self::new(text)?;
        scene.disk = Some(Fingerprint::of(text.as_bytes()));
        scene.saved = Some(0);
        scene.start = Arc::new(Start::of(&scene.document));
        Ok(scene)
    }

    /// Starts a scene that has no file yet, so it counts as unsaved.
    ///
    /// # Errors
    ///
    /// Returns the first mistake with its line.
    pub fn new(text: &str) -> Result<Self, Mistake> {
        Ok(Self {
            document: Document::read(text)?,
            done: VecDeque::new(),
            undone: Vec::new(),
            aside: None,
            next_step: 1,
            saved: None,
            others_in_file: None,
            start: Arc::default(),
            left_at: None,
            disk: None,
            saving: Vec::new(),
            next_save: 0,
            first_save: 0,
            forgot_unsaved: false,
            went_at: None,
            forgotten: StepId(0),
            limits: LIMITS,
            revision: 0,
        })
    }

    /// Returns the scene.
    #[must_use]
    pub const fn document(&self) -> &Document {
        &self.document
    }

    /// Returns a number that changes with every change of the scene or its list of undo. With it a
    /// caller knows whether the recovery data is still the newest.
    #[must_use]
    pub const fn revision(&self) -> u64 {
        self.revision
    }

    const fn count_revision(&mut self) {
        self.revision = self.revision.saturating_add(1);
    }

    /// Whether the scene differs from its file, or has none.
    ///
    /// Undo back to the last save makes this false again.
    #[must_use]
    pub fn has_unsaved_edits(&self) -> bool {
        self.saved != Some(self.done.len())
    }

    /// Whether the file has work of another program that the scene lacks, because somebody undid it. A save would throw
    /// that work away, so [`look`](crate::file::look) finds the file changed until the person chooses.
    #[must_use]
    pub fn lacks_work_of_others(&self) -> bool {
        self.lacks(self.others_in_file)
    }

    /// Whether a text has work of another program that the scene lacks. `others` is the newest step with such work in it.
    pub(crate) fn lacks(&self, others: Option<StepId>) -> bool {
        let place = |others| self.done.binary_search_by_key(&others, |step| step.id);
        others.is_some_and(|others| place(others).is_err())
    }

    /// Returns the newest step with work of another program that is done.
    pub(crate) fn newest_of_others(&self) -> Option<StepId> {
        let mut steps = self.done.iter().rev();
        steps.find(|step| step.is_of_others()).map(|step| step.id)
    }

    /// Keeps what [`OpenScene::lacks_work_of_others`] said before the steps went.
    fn lacks_without_steps(&mut self, lacks: bool) {
        self.others_in_file = self.others_in_file.filter(|_| lacks);
    }

    /// Carries out a command as one step.
    ///
    /// # Errors
    ///
    /// Returns the first edit that was refused. Then nothing changed.
    pub fn run(&mut self, command: &Command) -> Result<Done, CommandError> {
        self.carry_out(command, None)
    }

    /// Carries out a command with somebody who knows the types of the game.
    ///
    /// Then a value can also be set inside one that the file leaves out.
    ///
    /// # Errors
    ///
    /// The same as for [`OpenScene::run`].
    pub fn run_knowing(
        &mut self,
        command: &Command,
        types: &dyn Types,
    ) -> Result<Done, CommandError> {
        self.carry_out(command, Some(types))
    }

    fn carry_out(
        &mut self,
        command: &Command,
        types: Option<&dyn Types>,
    ) -> Result<Done, CommandError> {
        let mut work = Work::start(&mut self.document.tree);
        if let Some(types) = types {
            work = work.knowing(types);
        }
        let mut edit = 0;
        let mut run = || {
            let mut things: Vec<ThingId> = Vec::new();
            for (place, wanted) in command.edits.iter().enumerate() {
                edit = place;
                things.extend(work.run(wanted)?);
            }
            if command.edits.is_empty() {
                return Err(EditError::Nothing);
            }
            Ok(things)
        };
        let outcome = run();
        let (things, back, (changes, touched)) = work
            .finish(outcome)
            .map_err(|reason| CommandError { edit, reason })?;
        if back.is_empty() {
            return Ok(Done::default());
        }
        Ok(Done {
            step: Some(self.remember(command, things, back)),
            changes,
            touched,
        })
    }

    /// Puts a step into the list, or adds it to the gesture that goes on.
    fn remember(&mut self, command: &Command, things: Vec<ThingId>, back: Vec<Change>) -> StepId {
        self.count_revision();
        let is_saved = self.saved == Some(self.done.len());
        let tree = &self.document.tree;
        if let Some(last) = self.done.back_mut()
            && !is_saved
            // Undo ends a gesture too.
            && self.undone.is_empty()
            && last.goes_on(command)
        {
            last.add(tree, things, back);
            let id = last.id;
            self.forget_oldest();
            return id;
        }
        let id = StepId(self.next_step);
        self.next_step = self.next_step.saturating_add(1);
        self.forget_undone(command.gesture.map(|_| id));
        let tree = &self.document.tree;
        let step = Step::new(tree, id, command, things, back);
        self.done.push_back(step);
        self.forget_oldest();
        id
    }

    /// Takes the last step back. Nothing happens when there is none.
    ///
    /// # Errors
    ///
    /// Returns an error when the list does not fit the scene, which is a mistake in Wrensmith.
    /// The scene stays as it was, and the list is emptied.
    pub fn undo(&mut self) -> Result<Option<Done>, Broken> {
        self.forget_aside();
        let mut seen = Seen::default();
        let step = self.step_back(&mut seen)?;
        Ok(self.sum_up(step, seen))
    }

    /// Does the step again that was taken back last. Nothing happens when there is none.
    ///
    /// # Errors
    ///
    /// The same as for [`OpenScene::undo`].
    pub fn redo(&mut self) -> Result<Option<Done>, Broken> {
        self.forget_aside();
        let mut seen = Seen::default();
        let step = self.step_on(&mut seen)?;
        Ok(self.sum_up(step, seen))
    }

    /// Takes a gesture back as if it had never begun. Nobody can do it again, and what could be done
    /// again before it can be so now.
    ///
    /// Nothing happens when the gesture is over, for example because somebody else edited since, or
    /// because the scene was saved.
    ///
    /// # Errors
    ///
    /// The same as for [`OpenScene::undo`].
    pub fn cancel(&mut self, gesture: Gesture) -> Result<Option<Done>, Broken> {
        let last = self.done.back();
        let last = last.filter(|step| step.gesture == Some(gesture));
        let last = last.map(|step| step.id);
        if self.aside.as_ref().map(|aside| aside.step) != last || last.is_none() {
            return Ok(None);
        }
        let mut seen = Seen::default();
        let step = self.step_back(&mut seen)?;
        if let Some(gone) = self.undone.pop() {
            self.forget_step(&gone);
        }
        let now = self.done.len();
        self.saved = self.saved.filter(|saved| *saved <= now);
        if let Some(aside) = self.aside.take() {
            self.undone = aside.undone;
            self.saved = self.saved.or(aside.saved);
        }
        Ok(self.sum_up(step, seen))
    }

    /// Goes to the moment right after a step, or before the first one of the list.
    ///
    /// Nothing happens when the step is not in the list.
    ///
    /// # Errors
    ///
    /// Returns an error when a step does not fit, as [`OpenScene::undo`] does. The steps before that one are done
    /// then, and the list is empty.
    pub fn go_to(&mut self, step: Option<StepId>) -> Result<Option<Done>, Broken> {
        self.forget_aside();
        let mut seen = Seen::default();
        let is_it = |found: &Step| Some(found.id) == step;
        let back = match step {
            None => Some(self.done.len()),
            Some(_) => self.done.iter().rev().position(is_it),
        };
        let mut last = None;
        if let Some(count) = back {
            for _ in 0..count {
                last = self.step_back(&mut seen)?;
            }
        } else if let Some(count) = self.undone.iter().rev().position(is_it) {
            for _ in 0..=count {
                last = self.step_on(&mut seen)?;
            }
        }
        Ok(self.sum_up(last, seen))
    }

    fn sum_up(&mut self, step: Option<StepId>, seen: Seen) -> Option<Done> {
        step?;
        self.count_revision();
        let (changes, touched) = seen.sum_up(&self.document.tree);
        Some(Done {
            step,
            changes,
            touched,
        })
    }

    fn step_back(&mut self, seen: &mut Seen) -> Result<Option<StepId>, Broken> {
        let Some(step) = self.done.pop_back() else {
            return Ok(None);
        };
        let mut step = self.turn(step, seen)?;
        let id = step.id;
        if step.is_of_others() {
            // When nothing was unsaved before it, the file had what the scene has now.
            let start = step.start.clone().unwrap_or_else(|| self.start_here());
            let others = step.file_had;
            step.before_file = Some(BeforeFile { start, others });
        }
        self.undone.push(step);
        Ok(Some(id))
    }

    fn step_on(&mut self, seen: &mut Seen) -> Result<Option<StepId>, Broken> {
        let Some(step) = self.undone.pop() else {
            return Ok(None);
        };
        let mut step = self.turn(step, seen)?;
        let id = step.id;
        step.before_file = None;
        self.done.push_back(step);
        Ok(Some(id))
    }

    /// Returns what the scene and the file both had last. While the file has a step that somebody undid, that is what both
    /// had before the step.
    ///
    /// Without any knowledge of it there is no start. Then nothing counts as deleted, and nothing is lost.
    pub(crate) fn common_start(&self) -> Arc<Start> {
        if self.lacks_work_of_others() {
            let before = self.before_the_undone();
            before.map(|before| before.start).unwrap_or_default()
        } else {
            Arc::clone(&self.start)
        }
    }

    /// Goes back from the newest step that the file has, over all that somebody undid. Each one knows which step the file had
    /// before it, because a step in the list can also be one that the file lacks.
    fn before_the_undone(&self) -> Option<BeforeFile> {
        let mut left = self.left_at.as_ref();
        let mut found: Option<BeforeFile> = None;
        let mut next = self.others_in_file;
        while let Some(id) = next.filter(|id| self.lacks(Some(*id))) {
            let undone = self.undone.iter().find(|step| step.id == id);
            let Some(before) = undone.map_or_else(|| left.take(), |step| step.before_file.as_ref())
            else {
                break;
            };
            next = before.others;
            found = Some(before.clone());
        }
        found
    }

    /// Keeps the common start before the steps go that know it.
    fn keep_common_start(&mut self) {
        self.left_at = self.before_the_undone();
    }

    /// Returns what a step has to know that takes the file in. Without unsaved edits, the start is taken when somebody
    /// undoes the step, because it is as large as the scene.
    pub(super) fn before_file(&self) -> (Option<Arc<Start>>, Option<StepId>) {
        let start = self.has_unsaved_edits().then(|| self.common_start());
        (start, self.others_before())
    }

    /// Returns the step that the next one that takes the file in goes back to. An undone one is out of the scene for good
    /// then, so it is the one before that.
    pub(super) fn others_before(&self) -> Option<StepId> {
        if self.lacks_work_of_others() {
            self.before_the_undone().and_then(|before| before.others)
        } else {
            self.others_in_file
        }
    }

    fn start_here(&self) -> Arc<Start> {
        Arc::new(Start::of(&self.document))
    }

    /// Applies the changes of a step, and gives it their opposites.
    fn turn(&mut self, mut step: Step, seen: &mut Seen) -> Result<Step, Broken> {
        let tree = &mut self.document.tree;
        let mut back = Vec::with_capacity(step.changes.len());
        for change in std::mem::take(&mut step.changes).into_iter().rev() {
            match tree.apply(change, seen) {
                Ok(change) => back.push(change),
                Err(broken) => {
                    for change in back.into_iter().rev() {
                        tree.apply(change, seen)?;
                    }
                    self.forget_all();
                    return Err(broken);
                }
            }
        }
        if step.is_of_others() {
            // The two files can have different line ends.
            let text = self.document.write();
            self.document.tree.learn_style(&text);
        }
        step.set_changes(&self.document.tree, back);
        Ok(step)
    }

    /// Returns the step that undo would take back.
    #[must_use]
    pub fn next_undo(&self) -> Option<StepId> {
        self.done.back().map(|step| step.id)
    }

    /// Returns the step that redo would do again.
    #[must_use]
    pub fn next_redo(&self) -> Option<StepId> {
        self.undone.last().map(|step| step.id)
    }

    /// Returns a step of the list.
    #[must_use]
    pub fn step(&self, step: StepId) -> Option<StepView> {
        let done = self.done.iter().rev().map(|step| (step, true));
        let mut all = done.chain(self.undone.iter().map(|step| (step, false)));
        let (step, is_done) = all.find(|(found, _)| found.id == step)?;
        Some(step.view(is_done))
    }

    /// Returns the steps, from the oldest to the newest. Those that were taken back come last.
    pub fn steps(&self) -> impl Iterator<Item = StepView> + '_ {
        let done = self.done.iter().map(|step| step.view(true));
        let undone = self.undone.iter().rev().map(|step| step.view(false));
        done.chain(undone)
    }

    /// Returns the steps between the file and the scene.
    #[must_use]
    pub fn unsaved_edits(&self) -> InTheWay {
        let now = self.done.len();
        let edits = match self.saved {
            Some(saved) if saved > now => {
                let missing = self.undone.iter().rev().take(saved.saturating_sub(now));
                missing.map(|step| step.view(false)).collect()
            }
            saved => {
                let new = self.done.iter().skip(saved.unwrap_or_default());
                new.map(|step| step.view(true)).collect()
            }
        };
        InTheWay {
            edits,
            and_older: self.saved.is_none() && self.forgot_unsaved,
        }
    }

    /// Takes a new text of the file when nothing is unsaved, as one step that can be undone.
    ///
    /// A file that went away and comes back is taken too when nobody edited the scene in between,
    /// as when somebody changes the branch in Git and goes back.
    ///
    /// A thing that is the same in both keeps its identity, also when it moved or changed a
    /// little. When the file has what the scene has, the unsaved edits are in it already.
    ///
    /// # Errors
    ///
    /// Returns an error when the text is no scene, or when unsaved edits are in the way.
    pub fn read_again(&mut self, text: &str) -> Result<Done, ReadAgainError> {
        // A broken file stands in the way of nothing.
        let other = Document::read(text)?;
        let is_untouched = !self.has_unsaved_edits() || self.went_at == Some(self.moment());
        if !is_untouched && self.document.write() != text {
            return Err(self.unsaved_edits().into());
        }
        self.take_other(text, &other)
    }

    /// Takes a new text of the file also over unsaved edits. Undo brings them back.
    ///
    /// # Errors
    ///
    /// Returns an error when the text is no scene.
    pub fn read_again_over_edits(&mut self, text: &str) -> Result<Done, ReadAgainError> {
        let other = Document::read(text)?;
        self.take_other(text, &other)
    }

    fn take_other(&mut self, text: &str, other: &Document) -> Result<Done, ReadAgainError> {
        let before = self.before_file();
        let mut work = Work::start(&mut self.document.tree);
        let outcome = reload::follow(&mut work, &other.tree);
        let (things, back, (changes, touched)) = work.finish(outcome)?;
        let mut done = Done::default();
        if !back.is_empty() {
            self.document.tree.learn_style(text);
            let command = Command::new(crate::Author::AnotherProgram, Vec::new())
                .named(crate::CommandName::ReadAgain);
            done.step = Some(self.remember(&command, things, back));
            (done.changes, done.touched) = (changes, touched);
            // Without edits, undo leads back to what both had.
            if let Some(step) = self.done.back_mut() {
                (step.start, step.file_had) = before;
            }
        }
        self.start = self.start_here();
        self.is_saved_as(Fingerprint::of(text.as_bytes()));
        Ok(done)
    }

    /// Notes that the scene, as it is now, is what the file has.
    pub(crate) fn is_saved_as(&mut self, disk: Fingerprint) {
        self.saved = Some(self.done.len());
        self.others_in_file = self.newest_of_others();
        self.left_at = None;
        self.disk = Some(disk);
        self.forget_where_saved();
        self.forget_saves();
        (self.forgot_unsaved, self.went_at) = (false, None);
        self.count_revision();
    }

    /// Returns the last step that is done, also when it left the list.
    pub(crate) fn moment(&self) -> StepId {
        self.done.back().map_or(self.forgotten, |step| step.id)
    }

    /// Notes that the file has the scene as it was right after a step, with what it had of another program then.
    pub(crate) fn is_saved_at(&mut self, saved: &Saved) {
        let moment = saved.moment;
        let steps = self.done.iter().chain(self.undone.iter().rev());
        let place = steps.map(|step| step.id).position(|id| id == moment);
        self.saved = match place {
            Some(place) => Some(place.saturating_add(1)),
            None => (moment == self.forgotten).then_some(0),
        };
        self.start = Arc::clone(&saved.start);
        if self.others_in_file != saved.others {
            self.left_at = None;
        }
        self.others_in_file = saved.others;
        self.disk = Some(saved.fingerprint);
        self.forget_where_saved();
        (self.forgot_unsaved, self.went_at) = (false, None);
        self.count_revision();
    }

    /// Returns the last step that the file has, when a step leads there.
    fn saved_moment(&self) -> Option<StepId> {
        let Some(last) = self.saved?.checked_sub(1) else {
            return Some(self.forgotten);
        };
        let mut steps = self.done.iter().chain(self.undone.iter().rev());
        steps.nth(last).map(|step| step.id)
    }

    /// Notes that no file has any state of this scene.
    pub(crate) fn is_nowhere(&mut self) {
        self.went_at = self.saved_moment().or(self.went_at);
        (self.saved, self.disk) = (None, None);
        (self.others_in_file, self.left_at) = (None, None);
        self.forget_where_saved();
        self.forget_saves();
        self.count_revision();
    }

    /// Notes that something else is known about the file than what the saves on their way tell.
    fn forget_saves(&mut self) {
        self.saving.clear();
        self.first_save = self.next_save;
    }

    /// The file has something else now than before the gesture.
    const fn forget_where_saved(&mut self) {
        if let Some(aside) = &mut self.aside {
            aside.saved = None;
        }
    }

    fn forget_step(&mut self, step: &Step) {
        for held in step.held() {
            self.document.tree.forget_held(held);
        }
    }

    /// Forgets the steps that could be done again. A new edit goes another way. When it begins a
    /// gesture, they are put aside.
    fn forget_undone(&mut self, gesture: Option<StepId>) {
        self.forget_aside();
        self.keep_common_start();
        let undone = std::mem::take(&mut self.undone);
        let saved = self.saved;
        let now = self.done.len();
        self.saved = saved.filter(|saved| *saved <= now);
        if let Some(step) = gesture {
            self.aside = Some(Aside {
                step,
                undone,
                saved,
            });
        } else {
            for step in undone {
                self.forget_step(&step);
            }
        }
    }

    /// Forgets what a gesture put aside, because it is over.
    fn forget_aside(&mut self) {
        for step in self.aside.take().into_iter().flat_map(|aside| aside.undone) {
            self.forget_step(&step);
        }
    }

    fn forget_oldest(&mut self) {
        let mut memory: usize = self.done.iter().map(Step::memory).sum();
        while self.done.len() > 1
            && (self.done.len() > self.limits.steps || memory > self.limits.bytes)
        {
            let Some(step) = self.done.pop_front() else {
                break;
            };
            memory = memory.saturating_sub(step.memory());
            self.forget_step(&step);
            self.forgotten = step.id;
            // Undo cannot take that work out of the scene any more.
            let in_saves = self.saving.iter_mut().map(|save| &mut save.others);
            for others in in_saves.chain([&mut self.others_in_file]) {
                *others = others.filter(|others| *others != step.id);
            }
            self.saved = self.saved.and_then(|saved| saved.checked_sub(1));
            if let Some(aside) = &mut self.aside {
                aside.saved = aside.saved.and_then(|saved| saved.checked_sub(1));
            }
            if self.saved.is_none() {
                self.forgot_unsaved = true;
            }
        }
    }

    /// Empties the list when it cannot be trusted.
    fn forget_all(&mut self) {
        let lacks = self.lacks_work_of_others();
        self.keep_common_start();
        let aside = self.aside.take().into_iter().flat_map(|aside| aside.undone);
        let steps = self.done.drain(..).chain(self.undone.drain(..));
        let steps: Vec<Step> = steps.chain(aside).collect();
        for held in steps.iter().flat_map(Step::held) {
            if let Held::Thing(thing) = held
                && self.document.tree.is_here(thing)
            {
                continue;
            }
            self.document.tree.forget_held(held);
        }
        self.forgotten = StepId(self.next_step);
        self.next_step = self.next_step.saturating_add(1);
        self.saved = None;
        self.forgot_unsaved = true;
        self.lacks_without_steps(lacks);
        self.count_revision();
    }
}
