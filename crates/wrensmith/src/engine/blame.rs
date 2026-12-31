// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Which scene ends the engine, so that a person can leave it closed (Q-19).
//!
//! The system or a person can end the engine at any moment, also while it draws a good scene. So
//! one end proves nothing, unless the engine could still say what the reason was.

use std::collections::BTreeMap;
use std::time::Duration;

use wrensmith_link::message::PathInProject;

/// So many ends with the same scene open are no chance any more.
const MOST_ENDS: u32 = 3;

/// An engine that worked for so long had no trouble with its scene, so the counting begins anew.
const LONG_WORK: Duration = Duration::from_hours(1);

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
    /// Notes the end of an engine that worked for so long, and says whether the scene stays closed
    /// from now on.
    pub(super) fn add(&mut self, with: With<'_>, worked: Duration) -> bool {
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
        if worked >= LONG_WORK {
            *count = 0;
        }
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

/// Where the driver of the graphics card refused a shader. That can go away by itself, or belong to
/// what only one scene shows.
#[derive(Debug, Default)]
pub(super) struct Refusals {
    /// How often it came after the engine had worked for a while, with this scene or with none.
    late: BTreeMap<Option<PathInProject>, u32>,
    /// The scene that is closed because of it. No picture came since.
    closed: Option<PathInProject>,
}

impl Refusals {
    /// Notes one after so much work, and says whether it came too often to start again.
    pub(super) fn add_late(&mut self, scene: Option<&PathInProject>, worked: Duration) -> bool {
        let count = self.late.entry(scene.cloned()).or_default();
        if worked >= LONG_WORK {
            *count = 0;
        }
        *count = count.saturating_add(1);
        *count >= MOST_ENDS
    }

    /// Whether to close this scene when no try helped. When another one met the same just before, it
    /// belongs to none of them.
    pub(super) fn closes(&mut self, scene: &PathInProject) -> bool {
        let is_alone = self.closed.as_ref().is_none_or(|closed| closed == scene);
        if is_alone {
            self.closed = Some(scene.clone());
        }
        is_alone
    }

    /// Notes that the engine works, because a picture of any scene came.
    pub(super) fn works(&mut self) {
        self.closed = None;
    }

    /// Forgets a scene whose tab closed.
    pub(super) fn forget(&mut self, scene: &PathInProject) {
        self.late.remove(&Some(scene.clone()));
        self.closed.take_if(|closed| closed == scene);
    }
}

#[cfg(test)]
mod tests {
    use wrensmith_link::message::PathInProject;

    use std::time::Duration;

    use super::{Ends, LONG_WORK, Refusals, With};

    const SOON: Duration = Duration::from_secs(5);

    fn scenes() -> [PathInProject; 2] {
        ["a.bsn", "b.bsn"].map(|name| PathInProject::try_from(name.to_owned()).unwrap())
    }

    #[test]
    fn a_scene_that_never_opens_is_known_after_the_second_end() {
        let [a, b] = scenes();
        let mut ends = Ends::default();
        assert!(!ends.add(With::Opening(&a), SOON));
        assert!(!ends.add(With::Opening(&b), SOON), "that is another one");
        assert!(ends.add(With::Opening(&b), SOON));
        assert!(
            ends.add(With::Opening(&b), SOON),
            "a person gave it one more try"
        );
        assert!(ends.add(With::Named(&a), SOON), "the engine knows it");
    }

    #[test]
    fn two_ends_by_chance_blame_nobody() {
        let [a, _] = scenes();
        let mut ends = Ends::default();
        assert!(!ends.add(With::Opening(&a), SOON));
        ends.works();
        assert!(
            !ends.add(With::Opening(&a), SOON),
            "the engine worked since"
        );
        ends.forget(&a);
        assert!(!ends.add(With::Opening(&a), SOON), "its tab closed since");
    }

    #[test]
    fn a_scene_that_ends_the_engine_later_is_known_after_the_third_end() {
        let [a, b] = scenes();
        let mut ends = Ends::default();
        for _ in 0..2 {
            assert!(!ends.add(With::Drawing(&a), SOON));
            ends.works();
        }
        assert!(
            !ends.add(With::Drawing(&b), SOON),
            "each one has its own number"
        );
        ends.works();
        assert!(ends.add(With::Drawing(&a), SOON));
        ends.works();
        assert!(
            ends.add(With::Drawing(&a), SOON),
            "a person gave it one more try"
        );
        ends.forget(&a);
        assert!(!ends.add(With::Drawing(&a), SOON));
    }

    #[test]
    fn hours_of_work_forgive_a_scene() {
        let [a, _] = scenes();
        let mut ends = Ends::default();
        for worked in [SOON, SOON, LONG_WORK, SOON] {
            assert!(!ends.add(With::Drawing(&a), worked));
            ends.works();
        }
        assert!(ends.add(With::Drawing(&a), SOON));
    }

    #[test]
    fn a_shader_that_two_scenes_miss_belongs_to_none() {
        let [a, b] = scenes();
        let mut refusals = Refusals::default();
        assert!(refusals.closes(&a) && refusals.closes(&a));
        assert!(!refusals.closes(&b));
        refusals.works();
        assert!(refusals.closes(&b), "the other one was drawn since");
    }

    #[test]
    fn a_shader_that_is_refused_later_has_a_limit_too() {
        let [a, _] = scenes();
        let mut refusals = Refusals::default();
        let minutes = Duration::from_mins(2);
        for scene in [Some(&a), None] {
            for worked in [minutes, minutes, LONG_WORK, minutes] {
                assert!(!refusals.add_late(scene, worked));
            }
            assert!(refusals.add_late(scene, minutes));
        }
    }
}
