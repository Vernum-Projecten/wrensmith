// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! One step of the list of undo.

use std::collections::BTreeSet;
use std::sync::Arc;

use wrensmith_place::Foreign;

use crate::command::{Author, Command, CommandName, Edit, Gesture};
use crate::document::{Change, Held, ThingId, ThingView, Tree};
use crate::join::Start;

/// The most things that a step names. All of them would fill the list of a large scene.
const MOST_THINGS: usize = 1_000;

/// The identity of a step in the list of undo.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct StepId(pub(crate) u64);

impl StepId {
    /// Takes a number that another process sent.
    #[must_use]
    pub const fn from_number(number: u64) -> Self {
        Self(number)
    }

    /// Returns the number, to send it to another process.
    #[must_use]
    pub const fn number(self) -> u64 {
        self.0
    }
}

/// A step, for the list on the screen.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StepView {
    /// Its identity.
    pub id: StepId,
    /// What it is called.
    pub name: CommandName,
    /// Who made it.
    pub author: Author,
    /// The things that it is about, at most 1,000. Some can be gone now.
    pub things: Vec<ThingId>,
    /// How many things it is about.
    pub count: usize,
    /// The name of the first thing, right after the step or before it was removed.
    pub subject: Option<Foreign<String>>,
    /// The part or the value that it is about, such as `Transform.translation.x`.
    pub detail: Option<Foreign<String>>,
    /// False when it was taken back, and can be done again.
    pub is_done: bool,
}

/// What the scene and the file both had before a step that took the file in.
#[derive(Clone, Debug)]
pub(crate) struct BeforeFile {
    pub(crate) start: Arc<Start>,
    /// The newest step with work of another program that the file had then.
    pub(crate) others: Option<StepId>,
}

#[derive(Debug)]
pub(crate) struct Step {
    pub(crate) id: StepId,
    pub(crate) name: CommandName,
    pub(crate) author: Author,
    pub(crate) things: Vec<ThingId>,
    pub(crate) count: usize,
    pub(crate) subject: Option<Foreign<String>>,
    pub(crate) detail: Option<Foreign<String>>,
    pub(crate) gesture: Option<Gesture>,
    /// What takes it back, or does it again. The last one comes first.
    pub(crate) changes: Vec<Change>,
    /// What the scene and the file both had before the step, when it took work of another program in over unsaved edits.
    pub(crate) start: Option<Arc<Start>>,
    /// The newest step with work of another program that the file had before this one.
    pub(crate) file_had: Option<StepId>,
    /// What to go back to while the step is undone.
    pub(super) before_file: Option<BeforeFile>,
    /// What is not in the scene and only this step can bring back.
    held: BTreeSet<Held>,
    memory: usize,
    /// The parts whose old text is in the changes already, while a gesture goes on.
    simple: Option<BTreeSet<(ThingId, usize)>>,
}

impl Step {
    /// Whether it took in what another program wrote.
    pub(super) fn is_of_others(&self) -> bool {
        self.author == Author::AnotherProgram || self.name == CommandName::KeepBoth
    }

    pub(super) fn new(
        tree: &Tree,
        id: StepId,
        command: &Command,
        things: Vec<ThingId>,
        changes: Vec<Change>,
    ) -> Self {
        let first = things
            .first()
            .and_then(|thing| ThingView::new(tree, *thing));
        let details = command.edits.iter().filter_map(Edit::detail);
        let mut details: Vec<String> = details.collect();
        details.dedup();
        let detail = if details.len() == 1 {
            details.pop()
        } else {
            None
        };
        let mut step = Self {
            id,
            name: command.name,
            author: command.author.clone(),
            count: 0,
            things: Vec::new(),
            subject: first.and_then(|thing| thing.name()),
            detail: detail.map(Foreign::from),
            gesture: command.gesture,
            changes: Vec::new(),
            start: None,
            file_had: None,
            before_file: None,
            held: BTreeSet::new(),
            memory: 0,
            simple: Some(BTreeSet::new()),
        };
        step.add(tree, things, changes);
        step
    }

    /// Makes a step from recovery data. What it holds is found when it is tried.
    #[cfg(feature = "saving")]
    pub(crate) fn kept(
        id: StepId,
        name: CommandName,
        author: Author,
        (things, count): (Vec<ThingId>, usize),
        (subject, detail): (Option<Foreign<String>>, Option<Foreign<String>>),
        changes: Vec<Change>,
        (start, file_had): (Option<Arc<Start>>, Option<StepId>),
    ) -> Self {
        Self {
            id,
            name,
            author,
            things,
            count,
            subject,
            detail,
            gesture: None,
            changes,
            start,
            file_had,
            before_file: None,
            held: BTreeSet::new(),
            memory: 0,
            simple: None,
        }
    }

    /// Whether a command belongs to the same gesture.
    pub(super) fn goes_on(&self, command: &Command) -> bool {
        self.gesture.is_some() && self.gesture == command.gesture && self.author == command.author
    }

    /// Adds what a gesture did since the last time.
    pub(super) fn add(&mut self, tree: &Tree, things: Vec<ThingId>, changes: Vec<Change>) {
        if self.things != things {
            let mut known: BTreeSet<ThingId> = self.things.iter().copied().collect();
            let new = things.into_iter().filter(|thing| known.insert(*thing));
            let new: Vec<ThingId> = new.collect();
            self.count = self.count.saturating_add(new.len());
            self.things.extend(new);
            self.things.truncate(MOST_THINGS);
        }
        for change in changes {
            match (&mut self.simple, change.simple_slot()) {
                (Some(simple), Some(slot)) => {
                    if !simple.insert(slot) {
                        // An older change brings the first text back, so this one adds nothing.
                        continue;
                    }
                }
                (simple, _) => *simple = None,
            }
            self.count_change(tree, &change);
            self.changes.push(change);
        }
    }

    fn count_change(&mut self, tree: &Tree, change: &Change) {
        self.memory = self.memory.saturating_add(change.memory());
        for held in tree.held_by(change) {
            if self.held.insert(held) {
                self.memory = self.memory.saturating_add(tree.weigh_held(held));
            }
        }
    }

    /// Takes the opposites after the step was undone or done again.
    pub(crate) fn set_changes(&mut self, tree: &Tree, changes: Vec<Change>) {
        (self.held, self.memory, self.simple) = (BTreeSet::new(), 0, None);
        // A later command with the same number is another gesture.
        self.gesture = None;
        for change in &changes {
            self.count_change(tree, change);
        }
        self.changes = changes;
    }

    pub(super) fn memory(&self) -> usize {
        let start = self.start.as_ref().map_or(0, |start| start.memory());
        self.memory.saturating_add(start)
    }

    pub(super) fn held(&self) -> impl Iterator<Item = Held> + use<> {
        self.held.clone().into_iter()
    }

    pub(super) fn view(&self, is_done: bool) -> StepView {
        StepView {
            id: self.id,
            name: self.name,
            author: self.author.clone(),
            things: self.things.clone(),
            count: self.count,
            subject: self.subject.clone(),
            detail: self.detail.clone(),
            is_done,
        }
    }
}

impl Change {
    /// Returns the place of a part, when the change only puts another text there.
    fn simple_slot(&self) -> Option<(ThingId, usize)> {
        match self {
            Self::Parts {
                thing,
                at,
                take: 1,
                put,
            } if put.len() == 1 && put.iter().all(|part| part.list().is_none()) => {
                Some((*thing, *at))
            }
            _ => None,
        }
    }
}
