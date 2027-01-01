// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::VecDeque;

use crate::message::{
    AnyQuestion, ForgetScene, InputNumber, PathInProject, Refusal, SceneBytes, ShowScene, ViewSize,
};

/// What the engine shows, as far as the app knows.
///
/// The app keeps it by itself while it asks things, so after a crash it says which scene can be the reason.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LastState {
    /// What the engine had before the first of `steps`.
    before: Shown,
    /// The questions since the oldest one without an answer, in the order in which the engine
    /// takes them.
    steps: VecDeque<Step>,
    /// What it has after all of them.
    after: Shown,
    view: Option<ViewSize>,
    /// The scenes that were shown a moment ago.
    fresh: Vec<Fresh>,
    /// The scene that the engine named as the reason for its end.
    blamed: Option<PathInProject>,
}

/// How a question ended in the engine.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Ended {
    Worked,
    /// The engine began with it, and it did not work.
    Failed,
    /// The app took it back while the engine worked on it.
    TakenBack,
    /// The engine never began, so nothing changed.
    NotBegun,
}

impl From<&Refusal> for Ended {
    fn from(refusal: &Refusal) -> Self {
        match refusal {
            Refusal::NotBegun | Refusal::NotUnderstood => Self::NotBegun,
            Refusal::Cancelled => Self::TakenBack,
            _ => Self::Failed,
        }
    }
}

/// The scene in the view, and those that take its place as soon as the engine is done with them. The newest is last.
#[derive(Clone, Debug, Default, PartialEq)]
struct Shown(Vec<Scene>);

#[derive(Clone, Debug, PartialEq)]
struct Scene {
    path: PathInProject,
    /// The engine gave no answer yet.
    is_loading: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct Step {
    number: u64,
    question: AnyQuestion,
    ended: Option<Ended>,
}

/// A scene that worked, and that no picture has shown yet.
#[derive(Clone, Debug, PartialEq)]
struct Fresh {
    question: u64,
    scene: PathInProject,
    /// A picture with this input shows it.
    proof: Option<InputNumber>,
}

impl LastState {
    /// Returns the last scene that the engine worked on, which is the one in its view or the one that it
    /// was loading. It worked on none before its project was open.
    #[must_use]
    pub fn reached(&self) -> Option<&PathInProject> {
        let scene = self.after.0.last();
        let scene = scene.filter(|_| !self.waits_for_the_project());
        scene.map(|scene| &scene.path)
    }

    /// Whether the engine did not say yet that a project is open.
    ///
    /// It then began with no scene, although the app can have asked for one already. The engine goes on
    /// after [`Reply::give`](crate::engine::Reply::give), which waits until this answer is here.
    fn waits_for_the_project(&self) -> bool {
        self.steps.iter().any(|step| {
            step.ended.is_none() && matches!(step.question, AnyQuestion::OpenProject(_))
        })
    }

    /// Returns the scenes that may be the reason when the engine crashed just now.
    ///
    /// These are the ones that it did not finish, and the ones that it finished without a
    /// picture since then, for at most 2 seconds. An engine that crashes takes its last answers
    /// with it, so after several questions at once there are innocent scenes in here.
    ///
    /// When the engine could still say which scene it was, that is the only one, also long after its
    /// first picture. Any other scene that crashes the engine later is not in here, and no scene is
    /// before the project is open.
    pub fn suspects(&self) -> impl Iterator<Item = &PathInProject> {
        let is_early = self.waits_for_the_project();
        let is_fresh = |path: &PathInProject| self.fresh.iter().any(|fresh| fresh.scene == *path);
        let scenes = self.after.0.iter().filter(move |scene| {
            self.blamed.is_none() && !is_early && (scene.is_loading || is_fresh(&scene.path))
        });
        self.blamed.iter().chain(scenes.map(|scene| &scene.path))
    }

    /// Returns the scene that the engine named as the reason for its end, when it could still do so.
    ///
    /// The other [`suspects`](Self::suspects) were only being opened at that moment, and the engine
    /// can also end for another reason.
    #[must_use]
    pub const fn blamed(&self) -> Option<&PathInProject> {
        self.blamed.as_ref()
    }

    /// Returns the size of the view.
    pub(super) const fn view(&self) -> Option<ViewSize> {
        self.view
    }

    /// Notes that the engine ends because of this scene.
    pub(super) fn blame(&mut self, scene: PathInProject) {
        self.blamed = Some(scene);
    }

    pub(super) fn set_view(&mut self, view: ViewSize) {
        self.view = Some(view);
    }

    /// Notes a question that goes to the engine. The numbers come in their order.
    pub(super) fn asks(&mut self, number: u64, question: &AnyQuestion) {
        let question = match question {
            AnyQuestion::OpenProject(_)
            | AnyQuestion::CloseProject(_)
            | AnyQuestion::ForgetScene(_) => question.clone(),
            // The scene itself stays out, because it can be large.
            AnyQuestion::ShowScene(question) => AnyQuestion::ShowScene(ShowScene {
                scene: question.scene.clone(),
                piece: SceneBytes::default(),
                ..*question
            }),
            // These change nothing about what is shown.
            _ => return,
        };
        let step = Step {
            number,
            question,
            ended: None,
        };
        self.after.take(&step);
        self.steps.push_back(step);
    }

    /// Notes how a question ended. Returns whether a whole scene is in the view by it.
    pub(super) fn answered(&mut self, number: u64, how: Ended) -> bool {
        let Some(step) = self.steps.iter_mut().find(|step| step.number == number) else {
            return false;
        };
        step.ended = Some(how);
        let shown = match &step.question {
            AnyQuestion::ShowScene(question) if how == Ended::Worked && question.more == 0 => {
                Some(question.scene.clone())
            }
            _ => None,
        };
        // The steps up to the first one without an answer are behind us.
        while let Some(step) = self.steps.pop_front_if(|step| step.ended.is_some()) {
            self.before.take(&step);
        }
        self.after = self.before.clone();
        for step in &self.steps {
            self.after.take(step);
        }
        let Some(scene) = shown else { return false };
        self.fresh.push(Fresh {
            question: number,
            scene,
            proof: None,
        });
        true
    }

    /// Notes which input a picture shows when it shows the scene of this question.
    pub(super) fn expects(&mut self, question: u64, proof: InputNumber) {
        for fresh in &mut self.fresh {
            if fresh.question == question {
                fresh.proof = Some(proof);
            }
        }
    }

    /// Notes a picture. The scenes that it proves are no suspects any more.
    pub(super) fn shown(&mut self, input: InputNumber) {
        self.fresh
            .retain(|fresh| fresh.proof.is_none_or(|proof| input < proof));
    }

    /// Notes that enough time went by since these questions were answered.
    pub(super) fn settle(&mut self, questions: &[u64]) {
        self.fresh
            .retain(|fresh| !questions.contains(&fresh.question));
    }
}

impl Shown {
    /// Does what the engine does with a question. One without an answer counts as if the engine is in the middle of it.
    fn take(&mut self, step: &Step) {
        match (&step.question, step.ended) {
            (_, Some(Ended::NotBegun)) => {}
            (AnyQuestion::OpenProject(_), _)
            | (AnyQuestion::CloseProject(_), Some(Ended::Worked)) => self.0.clear(),
            // A crash in the middle of its pieces is also the reason of this scene.
            (AnyQuestion::ShowScene(question), None) => {
                self.forget(&question.scene);
                self.0.push(Scene {
                    path: question.scene.clone(),
                    is_loading: true,
                });
            }
            // The engine has one scene only.
            (AnyQuestion::ShowScene(question), Some(Ended::Worked)) if question.more == 0 => {
                self.0 = vec![Scene {
                    path: question.scene.clone(),
                    is_loading: false,
                }];
            }
            (AnyQuestion::ForgetScene(ForgetScene { scene }), Some(Ended::Worked)) => {
                self.forget(scene);
            }
            // What does not work or is taken back changes nothing. `asks` keeps no other question.
            _ => {}
        }
    }

    fn forget(&mut self, scene: &PathInProject) {
        self.0.retain(|other| other.path != *scene);
    }
}
