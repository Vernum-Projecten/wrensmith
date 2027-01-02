// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Finds out what a command needs to know about types, before it runs.

use std::cell::RefCell;
use std::collections::HashMap;

use super::OpenScene;
use crate::command::{Command, Edit};
use crate::edit::{EditError, MissingValue, Types, Work};

/// Whole values that somebody worked out, for [`OpenScene::run_knowing`].
#[derive(Clone, Debug, Default)]
pub struct FoundValues(HashMap<MissingValue, Option<String>>);

impl FoundValues {
    /// Adds the whole value, or nothing when nobody knows the type.
    pub fn add(&mut self, missing: MissingValue, whole: Option<String>) {
        self.0.insert(missing, whole);
    }
}

impl Types for FoundValues {
    fn whole_value(&self, missing: &MissingValue) -> Option<String> {
        self.0.get(missing).cloned().flatten()
    }
}

/// Notes each question that has no answer yet.
struct Asking<'f> {
    found: &'f FoundValues,
    missing: RefCell<Vec<MissingValue>>,
}

impl Types for Asking<'_> {
    fn whole_value(&self, missing: &MissingValue) -> Option<String> {
        if let Some(found) = self.found.0.get(missing) {
            return found.clone();
        }
        self.missing.borrow_mut().push(missing.clone());
        // Something has to stand there, so that the edits behind this one are looked at too.
        Some(if missing.outer == 0 {
            missing.part.clone()
        } else {
            "0".to_owned()
        })
    }
}

impl OpenScene {
    /// Returns the values that a command needs and that are not in `found`, each once. The scene stays
    /// as it is.
    ///
    /// Add them to `found` and ask again until nothing is missing, because an edit can stand on one
    /// before it. Then [`run_knowing`](Self::run_knowing) has all it needs.
    pub fn missing_values(&mut self, command: &Command, found: &FoundValues) -> Vec<MissingValue> {
        let asking = Asking {
            found,
            missing: RefCell::default(),
        };
        let mut work = Work::start(&mut self.document.tree).knowing(&asking);
        for edit in &command.edits {
            let done = match edit {
                // Nobody knows its rows yet, so only the list is asked for, and for all things at once.
                Edit::ChangeList {
                    things,
                    part,
                    field,
                    ..
                } => work.each(things, |work, thing| {
                    work.write_list(thing, part, field.steps()).map(drop)
                }),
                edit => work.run(edit),
            };
            if done.is_err() {
                break;
            }
        }
        // It only looked, so it always takes back what it did.
        let _is_as_before = work.finish::<()>(Err(EditError::Nothing));
        let mut seen = std::collections::HashSet::new();
        let mut missing = asking.missing.into_inner();
        missing.retain(|value| seen.insert(value.clone()));
        missing
    }
}
