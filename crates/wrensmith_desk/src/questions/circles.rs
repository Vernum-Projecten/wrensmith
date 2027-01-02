// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Says when an open scene is inside itself. An edit cannot do that, and undo can: it always brings a person back to their own
//! earlier state. A file written by hand can have it too.

use std::collections::{BTreeMap, BTreeSet};

use wrensmith_bsn::PartKind;
use wrensmith_link::Trouble;
use wrensmith_link::message::{PathInProject, ReasonCode};
use wrensmith_scene::{Changes, Document};

use super::inside::{Circle, Uses};
use super::reading::{Read, Reading};
use crate::News;
use crate::ask::{Pending, Reply};
use crate::room::Room;

/// So many things are named at most. When there are more, the same problem comes again for the rest.
const MOST: usize = 1000;

/// What the desk knows about scenes that are inside themselves.
#[derive(Debug, Default)]
pub(crate) struct Circles {
    /// Something changed since the last look began.
    is_due: bool,
    look: Option<Look>,
    told: BTreeMap<PathInProject, Trouble>,
    /// The app opened these anew, and forgot what it heard of them.
    again: BTreeSet<PathInProject>,
}

/// A look into the files on another thread.
#[derive(Debug)]
struct Look {
    reading: Reading<(), (), Vec<(PathInProject, Circle)>>,
    /// The look ends when nobody has this.
    wanted: Pending<()>,
}

impl Circles {
    /// Takes note of an edit, which mostly has nothing to do with other scenes.
    pub(crate) fn hear(&mut self, changes: &Changes) {
        let mut keys = changes.parts.iter().flat_map(|parts| &parts.keys);
        let can_be_over = !self.told.is_empty() || self.look.is_some();
        self.is_due |= !changes.added.is_empty()
            || (!changes.removed.is_empty() && can_be_over)
            // Only another scene has a file in quotes there.
            || keys.any(|key| key.contains('"'));
    }

    /// Takes note of something that can have changed more than one edit does.
    pub(crate) const fn look_again(&mut self) {
        self.is_due = true;
    }

    /// Takes note of a scene that somebody opens, also one that is open.
    pub(super) fn opened(&mut self, scene: &PathInProject) {
        self.again.insert(scene.clone());
        self.is_due = true;
    }

    pub(super) fn closed(&mut self, scene: &PathInProject) {
        self.told.remove(scene);
        self.again.remove(scene);
        // From now on its file counts for the others.
        self.is_due = true;
    }
}

impl Room {
    /// Looks for open scenes that are inside themselves, when something changed, and tells the app what is new.
    pub(crate) fn look_for_circles(&mut self) {
        if let Some(Look { reading, wanted }) = self.circles.look.take() {
            match reading.look() {
                Read::Open(reading) => {
                    self.circles.look = Some(Look { reading, wanted });
                    return;
                }
                Read::Done((), _, found) if !self.circles.is_due => self.tell_circles(found),
                // It is about scenes that are different by now, or it did not work.
                Read::Done(..) | Read::Answered => {}
            }
        }
        if !std::mem::take(&mut self.circles.is_due) {
            return;
        }
        let Some(project) = self.folder().cloned() else {
            return;
        };
        let uses = Uses::new(project, &self.scenes);
        if uses.is_empty() {
            self.tell_circles(Vec::new());
            return;
        }
        let (reply, wanted) = Reply::new();
        let reading = Reading::start((), reply, &self.bell, move || Ok(uses.circles()));
        self.circles.look = reading.map(|reading| Look { reading, wanted });
    }

    fn tell_circles(&mut self, found: Vec<(PathInProject, Circle)>) {
        let mut found: BTreeMap<_, _> = found.into_iter().collect();
        let scenes: Vec<_> = self.scenes.iter().map(|it| it.path.clone()).collect();
        for scene in scenes {
            let circle = found.remove(&scene);
            let opened = self.scenes.get(&scene);
            let new = circle
                .zip(opened)
                .and_then(|(circle, opened)| describe(&circle, opened.scene.document()));
            let is_again = self.circles.again.remove(&scene);
            let old = self.circles.told.remove(&scene);
            if let Some(old) = old.as_ref().filter(|old| Some(*old) != new.as_ref()) {
                self.tell(News::Event(old.is_gone(Some(scene.clone()))));
            }
            let Some(new) = new else { continue };
            if is_again || old.as_ref() != Some(&new) {
                self.tell_problem(&scene, new.clone());
            }
            self.circles.told.insert(scene, new);
        }
    }
}

/// Names the two scenes, and the part of this scene that leads to them with its things.
fn describe(circle: &Circle, document: &Document) -> Option<Trouble> {
    let things = document.all_things().into_iter();
    let mut key = None;
    let named: Vec<_> = things
        .filter(|thing| {
            let mut parts = document.thing(*thing).into_iter().flat_map(|it| it.parts());
            parts.any(|part| {
                let is_it = matches!(
                    part.read().map(|part| part.kind),
                    Some(PartKind::Scene { file, .. }) if *file == circle.through
                );
                is_it && *key.get_or_insert_with(|| part.key().into_raw()) == part.key().into_raw()
            })
        })
        .take(MOST)
        .collect();
    let [first, second] = [&circle.holder, &circle.held].map(PathInProject::as_str);
    let text = format!(
        "The scenes {first} and {second} are inside each other. A game shows nothing of this scene \
         until one of them is taken out."
    );
    let trouble = Trouble::new(ReasonCode::ScenesInCircle, text);
    let trouble = trouble.with(first).with(second).with(&key?);
    let numbers = named.iter().map(|thing| thing.number().to_string());
    Some(numbers.fold(trouble, |trouble, number| trouble.with(&number)))
}
