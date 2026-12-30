// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Which scene ends the engine, so that a person can leave it closed (Q-19).
//!
//! The system or a person can end the engine at any moment, also while it draws a good scene. So
//! one end proves nothing, unless the engine could still say what the reason was.

use std::collections::BTreeMap;

use wrensmith_link::message::PathInProject;

/// So many ends with the same scene open are no chance any more, however much time is between them.
const MOST_ENDS: u32 = 3;

/// What was open when the engine ended.
#[derive(Clone, Copy, Debug)]
pub(super) enum With<'a> {
    /// The engine named this scene as the reason.
    Named(&'a PathInProject),
    /// It was opening this scene, and no picture showed it yet.
    Opening(&'a PathInProject),
    /// It drew this scene.
    Drawing(&'a PathInProject),
}

/// The ends of the engine that nobody asked for.
#[derive(Debug, Default)]
pub(super) struct Ends {
    /// The scene that the last engine was opening when it ended. No picture came since.
    opening: Option<PathInProject>,
    counts: BTreeMap<PathInProject, u32>,
}

impl Ends {
    /// Notes an end, and says whether the scene stays closed from now on.
    pub(super) fn add(&mut self, with: With<'_>) -> bool {
        let (scene, is_clear) = match with {
            With::Named(scene) => (scene, true),
            With::Opening(scene) => (scene, self.opening.as_ref() == Some(scene)),
            With::Drawing(scene) => (scene, false),
        };
        // A scene that a person opens once more gets only one more try, also after this.
        self.opening = match with {
            With::Named(scene) | With::Opening(scene) => Some(scene.clone()),
            With::Drawing(_) => None,
        };
        let count = self.counts.entry(scene.clone()).or_default();
        *count = count.saturating_add(1);
        is_clear || *count >= MOST_ENDS
    }

    /// Notes that the engine works, because a picture of any scene came.
    pub(super) fn works(&mut self) {
        self.opening = None;
    }

    /// Forgets a scene whose tab closed.
    pub(super) fn forget(&mut self, scene: &PathInProject) {
        self.counts.remove(scene);
        self.opening.take_if(|opening| opening == scene);
    }
}

#[cfg(test)]
mod tests {
    use wrensmith_link::message::PathInProject;

    use super::{Ends, With};

    fn scenes() -> [PathInProject; 2] {
        ["a.bsn", "b.bsn"].map(|name| PathInProject::try_from(name.to_owned()).unwrap())
    }

    #[test]
    fn a_scene_that_never_opens_is_known_after_the_second_end() {
        let [a, b] = scenes();
        let mut ends = Ends::default();
        assert!(!ends.add(With::Opening(&a)));
        assert!(!ends.add(With::Opening(&b)), "that is another one");
        assert!(ends.add(With::Opening(&b)));
        assert!(ends.add(With::Opening(&b)), "a person gave it one more try");
        assert!(ends.add(With::Named(&a)), "the engine knows it");
    }

    #[test]
    fn two_ends_by_chance_blame_nobody() {
        let [a, _] = scenes();
        let mut ends = Ends::default();
        assert!(!ends.add(With::Opening(&a)));
        ends.works();
        assert!(!ends.add(With::Opening(&a)), "the engine worked since");
        ends.forget(&a);
        assert!(!ends.add(With::Opening(&a)), "its tab closed since");
    }

    #[test]
    fn a_scene_that_ends_the_engine_later_is_known_after_the_third_end() {
        let [a, b] = scenes();
        let mut ends = Ends::default();
        for _ in 0..2 {
            assert!(!ends.add(With::Drawing(&a)));
            ends.works();
        }
        assert!(!ends.add(With::Drawing(&b)), "each one has its own number");
        ends.works();
        assert!(ends.add(With::Drawing(&a)));
        ends.works();
        assert!(ends.add(With::Drawing(&a)), "a person gave it one more try");
        ends.forget(&a);
        assert!(!ends.add(With::Drawing(&a)));
    }
}
