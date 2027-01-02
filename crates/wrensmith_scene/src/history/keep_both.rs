// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Comparing the scene with a file that another program changed, and keeping what both did.

use std::sync::Arc;

use super::{Done, OpenScene};
use crate::command::{Author, Command, CommandName};
use crate::document::Document;
use crate::edit::Work;
use crate::file::Fingerprint;
use crate::join::{Choices, Comparison, Join, JoinError};
use crate::reload;

impl OpenScene {
    /// Compares the scene with a new text of its file, from what both had last. Nothing changes.
    ///
    /// # Errors
    ///
    /// Returns an error when the text is no scene.
    pub fn compare(&self, text: &str, choices: &Choices) -> Result<Comparison, JoinError> {
        let common = self.common_start();
        let (start, file) = (Document::read(&common.text)?, Document::read(text)?);
        let join = Join::new(&start, &common.things, &self.document, &file, choices);
        Ok(Comparison {
            brings_back: self.lacks_work_of_others(),
            ..join.comparison()
        })
    }

    /// Takes the changes of the file beside those of the scene, as one step that can be undone. The scene is unsaved
    /// then, and the next save replaces this text of the file.
    ///
    /// # Errors
    ///
    /// Returns an error when the text is no scene, when a choice is missing, or when the joined scene is too large.
    /// Nothing changed then.
    pub fn keep_both(&mut self, text: &str, choices: &Choices) -> Result<Done, JoinError> {
        let (common, file_had) = (self.common_start(), self.others_before());
        let (start, file) = (Document::read(&common.text)?, Document::read(text)?);
        let join = Join::new(&start, &common.things, &self.document, &file, choices);
        let missing = join.missing();
        if missing > 0 {
            return Err(JoinError::NotChosen(missing));
        }
        let mut joined = join.write()?;
        let mut work = Work::start(&mut self.document.tree);
        let same = std::mem::take(&mut joined.same);
        let outcome = reload::follow_known(&mut work, &joined.document.tree, same);
        let (things, back, (changes, touched)) = work.finish(outcome)?;
        let now = self.document.write();
        let next = joined.start(text, &self.document);
        let mut done = Done::default();
        if !back.is_empty() {
            self.document.tree.learn_style(&now);
            let command = Command::new(Author::Person, Vec::new()).named(CommandName::KeepBoth);
            done.step = Some(self.remember(&command, things, back));
            (done.changes, done.touched) = (changes, touched);
            if let Some(step) = self.done.back_mut() {
                (step.start, step.file_had) = (Some(common), file_had);
            }
        }
        self.start = Arc::new(next);
        let fingerprint = Fingerprint::of(text.as_bytes());
        if now == text {
            self.is_saved_as(fingerprint);
        } else {
            self.keep_over(fingerprint);
            self.others_in_file = self.newest_of_others();
        }
        Ok(done)
    }
}
