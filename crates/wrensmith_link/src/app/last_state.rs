// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::VecDeque;

use crate::message::{
    AnyQuestion, CloseScene, ForgetScene, InputNumber, LoadScene, PathInProject, ProjectFolder,
    Refusal, SceneBytes, ShowScene, ViewSize, WorkFolder,
};

/// What is open in the engine, as far as the app knows.
///
/// The app keeps it by itself while it asks things, so it is still there after a crash. The
/// unsaved edits of a scene are not in it. The engine keeps them in the folder of
/// [`KeepWork`](crate::message::KeepWork), and they come back when the scene opens again.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LastState {
    /// What was open before the first of `steps`.
    before: Open,
    /// The steps since the oldest one without an answer, in the order in which the engine
    /// takes them.
    steps: VecDeque<Step>,
    /// What is open after all of them.
    after: Open,
    view: Option<ViewSize>,
    work: Option<WorkFolder>,
    /// The scenes that were loaded a moment ago.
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
            Refusal::NotBegun | Refusal::NotUnderstood | Refusal::HasUnsavedEdits { .. } => {
                Self::NotBegun
            }
            Refusal::Cancelled => Self::TakenBack,
            _ => Self::Failed,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Open {
    project: Option<ProjectFolder>,
    /// The engine did not open the project yet, and the app wants it open.
    planned: bool,
    scenes: Vec<Scene>,
}

#[derive(Clone, Debug, PartialEq)]
struct Scene {
    path: PathInProject,
    /// It worked before.
    open: bool,
    /// The engine has to load it, and gave no answer yet.
    loading: bool,
}

impl Scene {
    const fn planned(path: PathInProject) -> Self {
        Self {
            path,
            open: false,
            loading: false,
        }
    }

    /// Whether the app only means to ask for it later.
    const fn is_planned(&self) -> bool {
        !self.open && !self.loading
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Step {
    Asked {
        number: u64,
        question: AnyQuestion,
        ended: Option<Ended>,
    },
    Planned(ProjectFolder, Vec<PathInProject>),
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
    /// Returns the project that is open, or still to be opened again.
    #[must_use]
    pub const fn project(&self) -> Option<&ProjectFolder> {
        self.after.project.as_ref()
    }

    /// Returns the scenes that are open, being loaded, or still to be opened again. The last
    /// one is in the view.
    pub fn scenes(&self) -> impl Iterator<Item = &PathInProject> {
        self.after.scenes.iter().map(|scene| &scene.path)
    }

    /// Returns the last scene that the engine worked on, which is the one in its view or the one that it
    /// was loading. It worked on none before its project was open.
    #[must_use]
    pub fn reached(&self) -> Option<&PathInProject> {
        let mut scenes = self.after.scenes.iter().rev();
        let scene = scenes.find(|scene| !scene.is_planned());
        let scene = scene.filter(|_| !self.waits_for_the_project());
        scene.map(|scene| &scene.path)
    }

    /// Whether the engine did not say yet that a project is open.
    ///
    /// It then began with no scene, although the app can have asked for one already. The engine goes on
    /// after [`Reply::give`](crate::engine::Reply::give), which waits until this answer is here.
    fn waits_for_the_project(&self) -> bool {
        self.steps.iter().any(|step| {
            let Step::Asked {
                question,
                ended: None,
                ..
            } = step
            else {
                return false;
            };
            matches!(question, AnyQuestion::OpenProject(_))
        })
    }

    /// Returns the scenes that may be the reason when the engine crashed just now.
    ///
    /// These are the ones that it did not finish, and the ones that it finished without a
    /// picture since then, for at most 2 seconds. An engine that crashes takes its last answers
    /// with it, so after several questions at once there are innocent scenes in here.
    /// [`Engine::open_again`](super::Engine::open_again) asks for one after the other, and after
    /// a crash in there only one is left.
    ///
    /// When the engine could still say which scene it was, that is the only one, also long after its
    /// first picture. Any other scene that crashes the engine later is not in here, and no scene is
    /// before the project is open.
    pub fn suspects(&self) -> impl Iterator<Item = &PathInProject> {
        let is_early = self.waits_for_the_project();
        let is_fresh = |path: &PathInProject| self.fresh.iter().any(|fresh| fresh.scene == *path);
        self.after
            .scenes
            .iter()
            .filter(move |scene| match &self.blamed {
                Some(blamed) => scene.path == *blamed,
                None => !is_early && (scene.loading || is_fresh(&scene.path)),
            })
            .map(|scene| &scene.path)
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
    #[must_use]
    pub const fn view(&self) -> Option<ViewSize> {
        self.view
    }

    /// Returns the folder where the engine keeps unsaved edits.
    #[must_use]
    pub const fn work(&self) -> Option<&WorkFolder> {
        self.work.as_ref()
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
        match question {
            AnyQuestion::KeepWork(question) => self.work = Some(question.folder.clone()),
            AnyQuestion::OpenProject(_)
            | AnyQuestion::CloseProject(_)
            | AnyQuestion::LoadScene(_)
            | AnyQuestion::CloseScene(_)
            | AnyQuestion::ForgetScene(_) => self.add(Step::Asked {
                number,
                question: question.clone(),
                ended: None,
            }),
            // The scene itself stays out, because it can be large.
            AnyQuestion::ShowScene(question) => self.add(Step::Asked {
                number,
                question: AnyQuestion::ShowScene(ShowScene {
                    scene: question.scene.clone(),
                    piece: SceneBytes::default(),
                    ..*question
                }),
                ended: None,
            }),
            // These change nothing about what is open.
            _ => {}
        }
    }

    /// Notes what the app is going to open, so nothing is forgotten whatever happens before.
    pub(super) fn plans(&mut self, project: ProjectFolder, scenes: Vec<PathInProject>) {
        self.add(Step::Planned(project, scenes));
    }

    /// Returns whether a scene still waits to be asked for.
    pub(super) fn is_planned(&self, scene: &PathInProject) -> bool {
        let mut scenes = self.after.scenes.iter();
        scenes.any(|other| other.path == *scene && other.is_planned())
    }

    fn add(&mut self, step: Step) {
        self.after.take(&step);
        self.steps.push_back(step);
        self.forget_what_is_over();
    }

    /// Notes how a question ended. Returns whether it loaded a scene.
    pub(super) fn answered(&mut self, number: u64, how: Ended) -> bool {
        let found = self.steps.iter_mut().find_map(|step| match step {
            Step::Asked {
                number: other,
                question,
                ended,
            } if *other == number => {
                *ended = Some(how);
                Some(question.clone())
            }
            _ => None,
        });
        let Some(question) = found else {
            return false;
        };
        self.forget_what_is_over();
        self.after = self.before.clone();
        for step in &self.steps {
            self.after.take(step);
        }
        let scene = match (question, how) {
            (AnyQuestion::LoadScene(question), Ended::Worked) => question.scene,
            (AnyQuestion::ShowScene(question), Ended::Worked) if question.more == 0 => {
                question.scene
            }
            _ => return false,
        };
        self.fresh.push(Fresh {
            question: number,
            scene,
            proof: None,
        });
        true
    }

    /// Puts the steps up to the first one without an answer behind us.
    fn forget_what_is_over(&mut self) {
        while let Some(step) = self.steps.pop_front_if(|step| step.is_over()) {
            self.before.take(&step);
        }
    }

    /// Notes which input a picture shows when it shows the scene of this question.
    pub(super) fn expects(&mut self, question: u64, proof: InputNumber) {
        for fresh in &mut self.fresh {
            if fresh.question == question {
                fresh.proof = Some(proof);
            }
        }
    }

    /// Notes a picture. Returns whether it is the first one of a scene.
    pub(super) fn shown(&mut self, input: InputNumber) -> bool {
        let before = self.fresh.len();
        self.fresh
            .retain(|fresh| fresh.proof.is_none_or(|proof| input < proof));
        self.fresh.len() < before
    }

    /// Notes that enough time went by since these questions were answered.
    pub(super) fn settle(&mut self, questions: &[u64]) {
        self.fresh
            .retain(|fresh| !questions.contains(&fresh.question));
    }

    /// Whether the scene of this question worked a moment ago, and no picture shows it yet.
    pub(super) fn is_fresh(&self, question: u64) -> bool {
        self.fresh.iter().any(|fresh| fresh.question == question)
    }
}

impl Step {
    const fn is_over(&self) -> bool {
        match self {
            Self::Asked { ended, .. } => ended.is_some(),
            Self::Planned(..) => true,
        }
    }
}

impl Open {
    /// Does what the engine does with a step. One without an answer counts as far as a crash
    /// in the middle of it has to be tried again.
    fn take(&mut self, step: &Step) {
        let (question, ended) = match step {
            Step::Planned(project, scenes) => return self.plan(project, scenes),
            Step::Asked {
                question, ended, ..
            } => (question, *ended),
        };
        match (question, ended) {
            (_, Some(Ended::NotBegun)) => {}
            (AnyQuestion::OpenProject(question), _) => self.open(&question.folder, ended),
            (AnyQuestion::CloseProject(_), Some(Ended::Worked)) => *self = Self::default(),
            (AnyQuestion::LoadScene(question), None) => self.load(&question.scene).loading = true,
            (AnyQuestion::LoadScene(question), Some(Ended::Worked)) => {
                self.load(&question.scene).open = true;
            }
            // A crash in the middle of its pieces is also the reason of this scene.
            (AnyQuestion::ShowScene(question), None) => self.load(&question.scene).loading = true,
            (AnyQuestion::ShowScene(question), Some(Ended::Worked)) if question.more == 0 => {
                // The engine has a copy of one scene only.
                self.load(&question.scene).open = true;
                self.scenes.retain(|scene| scene.path == question.scene);
            }
            (
                AnyQuestion::ForgetScene(ForgetScene { scene })
                | AnyQuestion::CloseScene(CloseScene { scene, .. }),
                Some(Ended::Worked),
            ) => self.scenes.retain(|other| other.path != *scene),
            (
                AnyQuestion::LoadScene(LoadScene { scene })
                | AnyQuestion::CloseScene(CloseScene { scene, .. }),
                Some(Ended::Failed),
            ) => {
                self.scenes
                    .retain(|other| other.path != *scene || !other.is_planned());
            }
            // Taking one back changes nothing, so what was planned or open stays that. `asks` keeps
            // no other question.
            _ => {}
        }
    }

    fn open(&mut self, folder: &ProjectFolder, ended: Option<Ended>) {
        let was_planned = self.planned && self.project.as_ref() == Some(folder);
        match ended {
            None | Some(Ended::TakenBack) if was_planned => {}
            Some(Ended::Worked) if was_planned => self.planned = false,
            Some(Ended::Failed | Ended::TakenBack) => *self = Self::default(),
            _ => {
                *self = Self {
                    project: Some(folder.clone()),
                    ..Self::default()
                }
            }
        }
    }

    fn plan(&mut self, project: &ProjectFolder, scenes: &[PathInProject]) {
        *self = Self {
            project: Some(project.clone()),
            planned: true,
            scenes: scenes.iter().cloned().map(Scene::planned).collect(),
        };
    }

    /// Returns the scene, which is in the view now. The ones that are planned come after it.
    fn load(&mut self, path: &PathInProject) -> &mut Scene {
        let at = self.scenes.iter().position(|scene| scene.path == *path);
        let scene = at.map_or_else(|| Scene::planned(path.clone()), |at| self.scenes.remove(at));
        let planned = self
            .scenes
            .iter()
            .rev()
            .take_while(|scene| scene.is_planned());
        let place = self.scenes.len().saturating_sub(planned.count());
        self.scenes.insert_mut(place, scene)
    }
}
