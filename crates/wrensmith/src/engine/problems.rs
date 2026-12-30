// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the engine says about the open scenes and about itself.

use std::collections::{BTreeMap, BTreeSet};

use wrensmith_link::message::{PathInProject, Reason, ReasonCode, Text};

/// Something that a person can want to change.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Problem {
    pub(crate) file: Option<PathInProject>,
    /// In English, for a reason that this version does not know.
    pub(crate) text: Text,
    pub(crate) reason: Option<Reason>,
}

impl Problem {
    /// Whether the engine ended because of it.
    pub(super) fn is_fatal(&self) -> bool {
        let code = self.reason.as_ref().map(|reason| reason.code);
        matches!(
            code,
            Some(
                ReasonCode::FileNeverEnds
                    | ReasonCode::MemoryFull
                    | ReasonCode::GraphicsMemoryFull
                    | ReasonCode::GraphicsFailed
            )
        )
    }

    /// Whether something is missing in the picture or in the scene, or the engine ended. The
    /// others only say how the engine shows it.
    pub(crate) fn is_error(&self) -> bool {
        let code = self.reason.as_ref().map(|reason| reason.code);
        !matches!(
            code,
            Some(
                ReasonCode::FileTakesLong
                    | ReasonCode::WorldOfBevy
                    | ReasonCode::UnknownComponents
                    | ReasonCode::Templates
                    | ReasonCode::OtherScenes
                    | ReasonCode::TextTooLarge
                    | ReasonCode::OtherRelationships
                    | ReasonCode::WouldGetLost
                    | ReasonCode::MoreProblems
                    | ReasonCode::SecondWindow
                    | ReasonCode::DrawnByTheProcessor
            )
        )
    }
}

#[derive(Debug, Default)]
pub(super) struct Problems {
    scenes: BTreeMap<PathInProject, Vec<Problem>>,
    engine: Vec<Problem>,
}

impl Problems {
    /// Keeps a problem, and says whether it is a new one.
    pub(super) fn add(&mut self, scene: Option<PathInProject>, problem: Problem) -> bool {
        let list = match scene {
            Some(scene) => self.scenes.entry(scene).or_default(),
            None => &mut self.engine,
        };
        let is_new = !list.contains(&problem);
        if is_new {
            list.push(problem);
        }
        is_new
    }

    /// Forgets a scene that closed, or that opens anew and then says it again.
    pub(super) fn forget(&mut self, scene: &PathInProject) {
        self.scenes.remove(scene);
    }

    /// Forgets what an engine before this one said about itself.
    pub(super) fn forget_the_engine(&mut self) {
        self.engine.clear();
    }

    pub(super) fn of(&self, scene: &PathInProject) -> &[Problem] {
        self.scenes.get(scene).map_or(&[], Vec::as_slice)
    }

    /// Returns what belongs to the engine and to these scenes.
    pub(super) fn of_all(&self, open: &BTreeSet<PathInProject>) -> impl Iterator<Item = &Problem> {
        let scenes = self.scenes.iter().filter(|(scene, _)| open.contains(scene));
        self.engine.iter().chain(scenes.flat_map(|(_, list)| list))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use wrensmith_link::message::{PathInProject, Reason, ReasonCode, Text};

    use super::{Problem, Problems};

    fn missing(text: &str) -> Problem {
        Problem {
            file: None,
            text: Text::shortened(text),
            reason: Some(Reason::new(ReasonCode::FileMissing)),
        }
    }

    #[test]
    fn each_scene_keeps_its_own_problems_once() {
        let scene = |name: &str| PathInProject::try_from(name.to_owned()).unwrap();
        let (one, two) = (scene("a.bsn"), scene("b.bsn"));
        let mut all = Problems::default();
        assert!(all.add(Some(one.clone()), missing("a tree")));
        assert!(!all.add(Some(one.clone()), missing("a tree")));
        assert!(all.add(Some(two.clone()), missing("a tree")));
        assert!(all.add(None, missing("a card")));
        let open = BTreeSet::from([one.clone(), two.clone()]);
        assert_eq!(all.of_all(&open).count(), 3);
        assert_eq!(all.of_all(&BTreeSet::new()).count(), 1);
        all.forget(&one);
        assert_eq!((all.of(&one).len(), all.of(&two).len()), (0, 1));
        all.forget_the_engine();
        assert_eq!(all.of_all(&open).count(), 1);
    }
}
