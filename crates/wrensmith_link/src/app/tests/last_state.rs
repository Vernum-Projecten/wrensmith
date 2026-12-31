// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use proptest::prelude::{Just, Strategy, prop, prop_assert, prop_assert_eq, prop_oneof, proptest};

use wrensmith_project::trust::FolderMark;

use crate::app::LastState;
use crate::app::last_state::Ended;
use crate::message::{
    AnyQuestion, CloseProject, CloseScene, ForgetScene, InputNumber, LoadScene, OpenProject,
    PathInProject, ProjectFolder, Question as _, Refusal, ShowScene, UnsavedEdits,
};

fn scene(name: &str) -> PathInProject {
    name.to_owned().try_into().expect("a path")
}

fn load(name: &str) -> AnyQuestion {
    LoadScene { scene: scene(name) }.into_any()
}

fn show(name: &str, more: u32) -> AnyQuestion {
    ShowScene {
        scene: scene(name),
        version: 1,
        at: 0,
        more,
        piece: vec![1, 2, 3].into(),
    }
    .into_any()
}

fn close(name: &str) -> AnyQuestion {
    CloseScene {
        scene: scene(name),
        unsaved: UnsavedEdits::Keep,
    }
    .into_any()
}

fn folder(name: &str) -> ProjectFolder {
    let root = if cfg!(windows) { r"C:\" } else { "/" };
    let mark = FolderMark::try_from("1-2".to_owned()).expect("a mark");
    ProjectFolder::new(format!("{root}{name}"), mark).expect("a complete path")
}

fn open(name: &str) -> AnyQuestion {
    let folder = folder(name);
    OpenProject {
        folder,
        unsaved: UnsavedEdits::Keep,
    }
    .into_any()
}

fn scenes(state: &LastState) -> Vec<&str> {
    state.scenes().map(PathInProject::as_str).collect()
}

fn suspects(state: &LastState) -> Vec<&str> {
    state.suspects().map(PathInProject::as_str).collect()
}

/// Notes an answer, and that nothing is new any more.
fn answered(state: &mut LastState, number: u64, how: Ended) {
    state.answered(number, how);
    state.settle(&[number]);
}

#[test]
fn the_last_loaded_scene_is_in_the_view_and_an_unfinished_one_is_known() {
    let mut state = LastState::default();
    state.asks(1, &open("game"));
    answered(&mut state, 1, Ended::Worked);
    state.asks(2, &load("a"));
    answered(&mut state, 2, Ended::Worked);
    state.asks(3, &load("b"));
    answered(&mut state, 3, Ended::Worked);
    state.asks(4, &load("a"));
    assert_eq!(
        (scenes(&state), suspects(&state)),
        (vec!["b", "a"], vec!["a"])
    );
    answered(&mut state, 4, Ended::Worked);
    state.asks(5, &load("broken"));
    assert_eq!(suspects(&state), ["broken"]);
    answered(&mut state, 5, Ended::Failed);
    assert_eq!((scenes(&state), suspects(&state)), (vec!["b", "a"], vec![]));
    state.asks(6, &close("b"));
    answered(&mut state, 6, Ended::Worked);
    assert_eq!(scenes(&state), ["a"]);
}

#[test]
fn a_project_that_does_not_open_leaves_nothing_open() {
    let mut state = LastState::default();
    state.asks(1, &open("one"));
    state.asks(2, &load("a"));
    answered(&mut state, 1, Ended::Worked);
    answered(&mut state, 2, Ended::Worked);
    state.asks(3, &open("two"));
    assert!(state.project().is_some());
    answered(&mut state, 3, Ended::Failed);
    assert_eq!((state.project(), scenes(&state)), (None, vec![]));
}

/// After a crash the project has to come back, so a question that changed nothing leaves it as it is.
#[test]
fn a_project_with_unsaved_edits_stays_open_when_another_is_refused() {
    let refusal = Refusal::HasUnsavedEdits {
        scenes: vec![scene("a")],
    };
    let mut state = LastState::default();
    state.asks(1, &open("one"));
    state.asks(2, &load("a"));
    answered(&mut state, 1, Ended::Worked);
    answered(&mut state, 2, Ended::Worked);
    state.asks(3, &open("two"));
    answered(&mut state, 3, Ended::from(&refusal));
    assert_eq!(
        (state.project(), scenes(&state)),
        (Some(&folder("one")), vec!["a"])
    );
}

#[test]
fn closing_does_not_touch_what_was_asked_for_later() {
    let mut state = LastState::default();
    state.asks(1, &CloseProject::default().into_any());
    state.asks(2, &open("game"));
    state.asks(3, &load("a"));
    answered(&mut state, 1, Ended::Worked);
    assert!(state.project().is_some());
    assert_eq!(scenes(&state), ["a"]);
    answered(&mut state, 2, Ended::Worked);
    answered(&mut state, 3, Ended::Worked);
    state.asks(4, &close("a"));
    state.asks(5, &load("a"));
    answered(&mut state, 4, Ended::Worked);
    assert_eq!(scenes(&state), ["a"]);
    answered(&mut state, 5, Ended::Worked);
    assert_eq!(scenes(&state), ["a"]);
}

#[test]
fn a_project_that_the_engine_never_began_to_open_leaves_the_old_one_open() {
    let mut state = LastState::default();
    state.asks(1, &open("one"));
    state.asks(2, &load("a"));
    state.asks(3, &open("two"));
    state.asks(4, &load("b"));
    // The answers to what was asked before still count for the old one.
    answered(&mut state, 1, Ended::Worked);
    answered(&mut state, 2, Ended::Worked);
    assert_eq!(scenes(&state), ["b"]);
    let old = |state: &LastState| {
        let AnyQuestion::OpenProject(question) = open("one") else {
            return false;
        };
        state.project() == Some(&question.folder)
    };
    assert!(!old(&state));
    answered(&mut state, 3, Ended::NotBegun);
    assert!(old(&state));
    assert_eq!(scenes(&state), ["a", "b"]);
    answered(&mut state, 4, Ended::Failed);
    assert_eq!(scenes(&state), ["a"]);
}

#[test]
fn a_scene_is_a_suspect_until_a_picture_shows_it_or_some_time_went_by() {
    let mut state = LastState::default();
    state.asks(1, &open("game"));
    state.answered(1, Ended::Worked);
    state.asks(2, &load("a"));
    state.asks(3, &load("b"));
    assert!(state.answered(2, Ended::Worked), "it loaded a scene");
    state.expects(2, InputNumber(7));
    assert_eq!(suspects(&state), ["a", "b"]);
    assert!(!state.shown(InputNumber(6)));
    assert_eq!(suspects(&state), ["a", "b"]);
    assert!(state.shown(InputNumber(8)));
    assert_eq!(suspects(&state), ["b"]);
    // No picture proves this one, because the engine has no size yet.
    assert!(state.answered(3, Ended::Worked));
    assert!(!state.shown(InputNumber(9)));
    assert!(state.is_fresh(3));
    state.settle(&[3]);
    assert!(suspects(&state).is_empty() && !state.is_fresh(3));
}

/// The app holds the scenes then, and the engine draws one of them.
#[test]
fn a_scene_in_pieces_is_a_suspect_from_its_first_piece() {
    let mut state = LastState::default();
    state.asks(1, &open("game"));
    answered(&mut state, 1, Ended::Worked);
    state.asks(2, &show("a", 1));
    state.asks(3, &show("a", 0));
    assert_eq!(suspects(&state), ["a"]);
    assert!(!state.answered(2, Ended::Worked), "one more has to come");
    assert_eq!(suspects(&state), ["a"]);
    assert!(state.answered(3, Ended::Worked));
    state.settle(&[3]);
    assert_eq!((scenes(&state), suspects(&state)), (vec!["a"], vec![]));
    state.asks(4, &show("b", 0));
    assert_eq!(suspects(&state), ["b"]);
    answered(&mut state, 4, Ended::Worked);
    assert_eq!(scenes(&state), ["b"], "it takes the place of the other one");
    state.asks(5, &ForgetScene { scene: scene("b") }.into_any());
    answered(&mut state, 5, Ended::Worked);
    assert_eq!(scenes(&state).len(), 0);
}

#[test]
fn scenes_that_are_planned_are_not_forgotten_and_are_no_suspects() {
    let mut state = LastState::default();
    state.plans(folder("game"), ["a", "b", "c"].map(scene).into());
    state.asks(1, &open("game"));
    answered(&mut state, 1, Ended::Worked);
    state.asks(2, &load("a"));
    answered(&mut state, 2, Ended::Worked);
    state.asks(3, &load("b"));
    assert_eq!(
        (scenes(&state), suspects(&state)),
        (vec!["a", "b", "c"], vec!["b"]),
        "the order stays, so the last one is in the view again"
    );
    assert!(state.is_planned(&scene("c")) && !state.is_planned(&scene("b")));
    answered(&mut state, 3, Ended::Failed);
    // Closing one that was never opened fails in the engine, and still means it.
    state.asks(4, &close("c"));
    answered(&mut state, 4, Ended::Failed);
    assert_eq!(scenes(&state), ["a"]);

    state.plans(folder("broken"), vec![scene("d")]);
    state.asks(5, &open("broken"));
    answered(&mut state, 5, Ended::Failed);
    assert!(state.project().is_none() && scenes(&state).is_empty());
}

/// An end before that says nothing about a scene that still waits.
#[test]
fn a_scene_is_reached_when_the_project_is_open() {
    let mut state = LastState::default();
    let reached = |state: &LastState| state.reached().map(|scene| scene.as_str().to_owned());
    // The app asks for the first scene before it knows that the project is open.
    state.asks(1, &open("game"));
    state.asks(2, &load("a"));
    assert_eq!((reached(&state), suspects(&state)), (None, vec![]));
    answered(&mut state, 1, Ended::Worked);
    assert_eq!(reached(&state).as_deref(), Some("a"));
    assert_eq!(suspects(&state), ["a"]);
    answered(&mut state, 2, Ended::Worked);
    assert_eq!(reached(&state).as_deref(), Some("a"));

    state.plans(folder("game"), ["a", "b"].map(scene).into());
    assert_eq!(reached(&state), None);
    state.asks(3, &open("game"));
    assert_eq!(reached(&state), None);
    answered(&mut state, 3, Ended::Worked);
    assert_eq!(reached(&state), None, "none was asked for");
    state.asks(4, &load("a"));
    assert_eq!(reached(&state).as_deref(), Some("a"), "b still waits");
}

#[test]
fn a_plan_stays_until_the_engine_says_that_it_does_not_work() {
    let plan = |how| {
        let mut state = LastState::default();
        state.plans(folder("game"), ["a", "b"].map(scene).into());
        state.asks(1, &open("game"));
        answered(&mut state, 1, how);
        state
    };
    for how in [Ended::NotBegun, Ended::TakenBack, Ended::Worked] {
        let mut state = plan(how);
        assert_eq!(state.project(), Some(&folder("game")), "{how:?}");
        assert_eq!(scenes(&state), ["a", "b"], "{how:?}");
        state.asks(2, &load("a"));
        answered(&mut state, 2, Ended::TakenBack);
        assert_eq!(scenes(&state), ["a", "b"], "{how:?}");
        // Another project is something else, and so is the same one a second time.
        state.asks(3, &open("other"));
        assert!(scenes(&state).is_empty(), "{how:?}");
    }
    let failed = plan(Ended::Failed);
    assert!(failed.project().is_none() && scenes(&failed).is_empty());
    let mut opened = plan(Ended::Worked);
    opened.asks(2, &open("game"));
    assert_eq!(scenes(&opened).len(), 0);
}

fn any_end() -> impl Strategy<Value = Ended> {
    prop_oneof![
        6 => Just(Ended::Worked),
        1 => Just(Ended::Failed),
        1 => Just(Ended::TakenBack),
        1 => Just(Ended::NotBegun),
    ]
}

fn any_question() -> impl Strategy<Value = AnyQuestion> {
    prop_oneof![
        prop::sample::select(vec!["a", "b", "c"]).prop_map(load),
        prop::sample::select(vec!["a", "b", "c"]).prop_map(close),
        prop::sample::select(vec!["one", "two"]).prop_map(open),
        Just(CloseProject::default().into_any()),
    ]
}

/// An engine that does everything at once, in its order.
#[derive(Default)]
struct Model {
    project: Option<ProjectFolder>,
    scenes: Vec<PathInProject>,
}

impl Model {
    fn does(&mut self, question: &AnyQuestion, how: Ended) -> Ended {
        if how == Ended::NotBegun {
            return how;
        }
        if self.tries(question, how == Ended::Worked) {
            Ended::Worked
        } else if how == Ended::TakenBack {
            how
        } else {
            Ended::Failed
        }
    }

    fn tries(&mut self, question: &AnyQuestion, works: bool) -> bool {
        match question {
            AnyQuestion::OpenProject(question) => {
                self.scenes.clear();
                self.project = works.then(|| question.folder.clone());
                return works;
            }
            AnyQuestion::CloseProject(_) => {
                self.scenes.clear();
                self.project = None;
            }
            AnyQuestion::LoadScene(LoadScene { scene }) => {
                if self.project.is_none() || !works {
                    return false;
                }
                self.scenes.retain(|other| other != scene);
                self.scenes.push(scene.clone());
            }
            AnyQuestion::CloseScene(CloseScene { scene, .. }) => {
                let before = self.scenes.len();
                self.scenes.retain(|other| other != scene);
                return self.scenes.len() < before;
            }
            _ => {}
        }
        true
    }
}

proptest! {
    /// The questions go out faster than the answers come back.
    #[test]
    fn it_agrees_with_the_engine_when_everything_is_answered(
        steps in prop::collection::vec((any_question(), any_end(), 0..4_usize), 0..30),
    ) {
        let (mut state, mut model) = (LastState::default(), Model::default());
        let mut answers = std::collections::VecDeque::new();
        for (number, (question, how, answers_now)) in (1..).zip(&steps) {
            state.asks(number, question);
            answers.push_back((number, model.does(question, *how)));
            for _ in 0..*answers_now {
                if let Some((number, how)) = answers.pop_front() {
                    answered(&mut state, number, how);
                }
            }
        }
        for (number, how) in answers {
            answered(&mut state, number, how);
        }
        prop_assert!(state.suspects().next().is_none());
        prop_assert_eq!(state.project(), model.project.as_ref());
        prop_assert_eq!(state.scenes().cloned().collect::<Vec<_>>(), model.scenes);
    }
}
