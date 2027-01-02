// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What saving and recovery data need of the list of undo. Only the app has that.

use std::collections::{BTreeSet, VecDeque};
use std::sync::Arc;

use super::{OpenScene, Step};
use crate::document::{Broken, Document, Held, ListId, Part, Seen, ThingId};
use crate::join::Start;

/// The steps of a list of undo, as recovery data holds them.
pub(crate) struct Steps {
    /// The oldest step is the first.
    pub(crate) done: Vec<Step>,
    /// The step that is done again next is the last.
    pub(crate) undone: Vec<Step>,
    /// One of them leads to what was last read from the file or written to it, and it was left out.
    pub(crate) leads_to_start: bool,
}

impl OpenScene {
    /// Makes the next command a step of its own.
    pub(crate) fn end_gesture(&mut self) {
        self.forget_aside();
        if let Some(step) = self.done.back_mut() {
            step.gesture = None;
        }
    }

    /// Returns the things and lists that only a cancelled gesture can bring back.
    pub(crate) fn put_aside(&self) -> (BTreeSet<ThingId>, BTreeSet<ListId>) {
        let tree = &self.document.tree;
        let (mut things, mut lists) = (BTreeSet::new(), BTreeSet::new());
        let steps = self.aside.iter().flat_map(|aside| &aside.undone);
        for held in steps.flat_map(Step::held) {
            match held {
                Held::Thing(thing) => things.extend(tree.with_all_in_it(thing)),
                Held::List(list) => {
                    lists.insert(list);
                    things.extend(tree.all_of(list));
                }
            }
        }
        let found = things.iter().filter_map(|thing| tree.things.get(thing));
        lists.extend(found.flat_map(|thing| thing.parts.iter().filter_map(Part::list)));
        (things, lists)
    }

    /// Takes steps from recovery data, and tries all of them. Returns false when they do not fit,
    /// and then keeps none, as after [`OpenScene::lose_steps`].
    pub(crate) fn take_steps(
        &mut self,
        Steps {
            done,
            undone,
            leads_to_start,
        }: Steps,
    ) -> bool {
        let text = self.document.write();
        let (back, all) = (done.len(), done.len().saturating_add(undone.len()));
        let saved = self.saved;
        let mut start = Arc::clone(&self.start);
        (self.done, self.undone) = (done.into(), undone);
        let lacks = self.lacks_work_of_others();
        let mut seen = Seen::default();
        let mut try_all = || {
            for _ in 0..back {
                self.step_back(&mut seen)?;
            }
            for place in 0..=all {
                if leads_to_start && saved == Some(place) {
                    start = self.start_here();
                }
                self.step_on(&mut seen)?;
            }
            for _ in back..all {
                self.step_back(&mut seen)?;
            }
            Ok::<_, Broken>(())
        };
        let fits = try_all().is_ok() && self.document.write() == text;
        self.start = start;
        if fits {
            self.saved = saved;
            return true;
        }
        self.lose_steps(&text);
        self.lacks_without_steps(lacks);
        false
    }

    /// Keeps only the text of the scene, when the steps are damaged. Nobody knows any more whether
    /// the file has it, so the scene is unsaved.
    pub(crate) fn lose_steps(&mut self, text: &str) {
        if let Ok(document) = Document::read(text) {
            self.document = document;
        }
        // The things have other numbers now.
        let matched = |start: &Start| {
            let start = Start::matched(&start.text, &self.document.tree);
            start.map_or_else(|_mistake| Arc::default(), Arc::new)
        };
        self.start = matched(&self.start);
        if let Some(left) = &mut self.left_at {
            left.start = matched(&left.start);
        }
        (self.done, self.undone, self.saved) = (VecDeque::new(), Vec::new(), None);
        self.aside = None;
        (self.forgot_unsaved, self.went_at) = (true, None);
    }
}
