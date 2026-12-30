// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Finds out what a command needs to know about types, before it runs.

use std::cell::RefCell;
use std::collections::HashMap;

use super::OpenScene;
use crate::command::Command;
use crate::edit::{EditError, FieldPath, Step, Types, Work};

/// A value inside one that the file leaves out. Only somebody who knows the type can write the whole
/// one.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct MissingValue {
    /// The parts of the thing with this type, as they are written.
    pub parts: Vec<String>,
    /// The way to the value.
    pub field: FieldPath,
    /// How many steps of that way lead to the value that has to be whole.
    pub outer: usize,
    /// The value at the end of the way.
    pub value: String,
}

/// Whole values that somebody worked out, for [`OpenScene::run_knowing`].
#[derive(Clone, Debug, Default)]
pub struct FoundValues(HashMap<MissingValue, Option<String>>);

impl MissingValue {
    fn new(parts: &[&str], way: &[Step], inside: &[Step], value: &str) -> Self {
        Self {
            parts: parts.iter().map(|part| (*part).to_owned()).collect(),
            field: FieldPath::from_steps([way, inside].concat()),
            outer: way.len(),
            value: value.to_owned(),
        }
    }
}

impl FoundValues {
    /// Adds the whole value, or nothing when nobody knows the type.
    pub fn add(&mut self, missing: MissingValue, whole: Option<String>) {
        self.0.insert(missing, whole);
    }
}

impl Types for FoundValues {
    fn whole_value(
        &self,
        parts: &[&str],
        way: &[Step],
        inside: &[Step],
        value: &str,
    ) -> Option<String> {
        let missing = MissingValue::new(parts, way, inside, value);
        self.0.get(&missing).cloned().flatten()
    }
}

/// Notes each question that has no answer yet.
struct Asking<'f> {
    found: &'f FoundValues,
    missing: RefCell<Vec<MissingValue>>,
}

impl Types for Asking<'_> {
    fn whole_value(
        &self,
        parts: &[&str],
        way: &[Step],
        inside: &[Step],
        value: &str,
    ) -> Option<String> {
        let missing = MissingValue::new(parts, way, inside, value);
        if let Some(found) = self.found.0.get(&missing) {
            return found.clone();
        }
        self.missing.borrow_mut().push(missing);
        // Something has to stand there, so that the edits behind this one are looked at too.
        Some("0".to_owned())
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
            if work.run(edit).is_err() {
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
