// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the engine says about the open scenes and about itself.

use std::collections::{BTreeMap, BTreeSet};

use wrensmith_link::message::{PathInProject, Reason, ReasonCode, Text};

/// Something that a person can want to change.
#[derive(Clone, Debug, Eq, PartialEq)]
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
        ) || !self.can_be_the_scene()
    }

    /// Whether a scene can have caused it. The others are a fault of the engine, the graphics card
    /// or the system, and end the engine too.
    pub(super) fn can_be_the_scene(&self) -> bool {
        let code = self.reason.as_ref().map(|reason| reason.code);
        !matches!(
            code,
            Some(
                ReasonCode::GraphicsLost
                    | ReasonCode::GraphicsHang
                    | ReasonCode::ShaderRefused
                    | ReasonCode::GraphicsNotOpened
                    | ReasonCode::SystemRefused
                    | ReasonCode::EngineBroke
            )
        )
    }

    /// Whether the graphics card or its driver failed, which can go away by itself.
    fn is_of_the_card(&self) -> bool {
        let code = self.reason.as_ref().map(|reason| reason.code);
        matches!(
            code,
            Some(ReasonCode::GraphicsNotOpened | ReasonCode::ShaderRefused)
        )
    }

    /// Whether a scene is inside itself, perhaps through others.
    pub(super) fn is_circle(&self) -> bool {
        let code = self.reason.as_ref().map(|reason| reason.code);
        code == Some(ReasonCode::ScenesInCircle)
    }

    /// Whether the driver refused a shader, which can be one that only one scene needs.
    pub(super) fn is_a_refused_shader(&self) -> bool {
        let code = self.reason.as_ref().map(|reason| reason.code);
        code == Some(ReasonCode::ShaderRefused)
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
                    | ReasonCode::OwnRelationships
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

    /// Forgets what is over, and says whether there was any.
    pub(super) fn is_over(&mut self, scene: Option<&PathInProject>, code: ReasonCode) -> bool {
        // Two that this version does not know can be different ones.
        if code == ReasonCode::Unknown {
            return false;
        }
        let list = match scene {
            Some(scene) => self.scenes.get_mut(scene),
            None => Some(&mut self.engine),
        };
        list.is_some_and(|list| {
            let before = list.len();
            list.retain(|problem| problem.reason.as_ref().is_none_or(|it| it.code != code));
            list.len() < before
        })
    }

    /// Forgets a scene that closed, or that opens anew and then says it again.
    pub(super) fn forget(&mut self, scene: &PathInProject) {
        self.scenes.remove(scene);
    }

    /// Forgets what an engine before this one said about itself.
    pub(super) fn forget_the_engine(&mut self) {
        self.engine.clear();
    }

    /// Returns what the engine named as the reason for its end while this scene was open.
    pub(super) fn why_it_ended(&self, scene: &PathInProject) -> Option<&Problem> {
        let of_scene = self.scenes.get(scene).into_iter().flatten();
        let mut all = of_scene.chain(&self.engine);
        all.rfind(|problem| problem.is_fatal())
    }

    /// Returns what was said about the circle that a scene is in.
    pub(super) fn circle(&self, scene: &PathInProject) -> Option<&Reason> {
        let mut of_scene = self.scenes.get(scene)?.iter();
        of_scene.find(|one| one.is_circle())?.reason.as_ref()
    }

    pub(super) fn has_circle(&self) -> bool {
        self.scenes.values().flatten().any(Problem::is_circle)
    }

    /// Returns the fault of the graphics card that ended the engine, which names no scene.
    pub(super) fn of_the_card(&self) -> Option<&Problem> {
        self.engine.iter().find(|problem| problem.is_of_the_card())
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
    fn a_driver_that_builds_no_shader_ends_the_engine_and_blames_no_scene() {
        let problem = |code| Problem {
            reason: Some(Reason::new(code)),
            ..missing("a shader")
        };
        for (code, blames) in [
            (ReasonCode::ShaderRefused, false),
            (ReasonCode::GraphicsNotOpened, false),
            (ReasonCode::GraphicsMemoryFull, true),
        ] {
            let problem = problem(code);
            assert!(problem.is_fatal());
            assert_eq!(problem.can_be_the_scene(), blames, "{code:?}");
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
        let of = |scene| all.of_all(&BTreeSet::from([scene])).count();
        assert_eq!((of(one), of(two)), (1, 2));
        all.forget_the_engine();
        assert_eq!(all.of_all(&open).count(), 1);
    }

    #[test]
    fn only_the_kind_that_is_over_goes_and_only_in_its_scene() {
        let scene = |name: &str| PathInProject::try_from(name.to_owned()).unwrap();
        let (one, two) = (scene("a.bsn"), scene("b.bsn"));
        let of = |code| Problem {
            reason: Some(Reason::new(code)),
            ..missing("a thing")
        };
        let mut all = Problems::default();
        for scene in [&one, &two] {
            for code in [
                ReasonCode::WrongWithDirectX12,
                ReasonCode::FileMissing,
                ReasonCode::Unknown,
            ] {
                all.add(Some(scene.clone()), of(code));
            }
        }
        assert!(all.is_over(Some(&one), ReasonCode::WrongWithDirectX12));
        assert!(!all.is_over(Some(&one), ReasonCode::WrongWithDirectX12));
        assert!(!all.is_over(Some(&one), ReasonCode::Unknown));
        assert!(!all.is_over(None, ReasonCode::FileMissing));
        let count = |scene| all.of_all(&BTreeSet::from([scene])).count();
        assert_eq!((count(one), count(two)), (2, 3));
    }
}
