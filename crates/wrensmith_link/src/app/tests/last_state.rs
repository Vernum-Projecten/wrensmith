// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use proptest::prelude::{Just, Strategy, prop, prop_assert, prop_assert_eq, prop_oneof, proptest};

use crate::app::LastState;
use crate::message::{
    AnyQuestion, CloseProject, CloseScene, LoadScene, OpenProject, PathInProject, ProjectFolder,
    Question as _,
};

fn scene(name: &str) -> PathInProject {
    name.to_owned().try_into().expect("a path")
}

fn load(name: &str) -> AnyQuestion {
    LoadScene { scene: scene(name) }.into_any()
}

fn close(name: &str) -> AnyQuestion {
    CloseScene { scene: scene(name) }.into_any()
}

fn open(name: &str) -> AnyQuestion {
    let root = if cfg!(windows) { r"C:\" } else { "/" };
    let folder = std::ffi::OsString::from(format!("{root}{name}"));
    let folder = ProjectFolder::try_from(folder).expect("a complete path");
    OpenProject { folder }.into_any()
}

fn scenes(state: &LastState) -> Vec<&str> {
    state.scenes().map(PathInProject::as_str).collect()
}

fn loading(state: &LastState) -> Vec<&str> {
    state.loading().map(PathInProject::as_str).collect()
}

#[test]
fn the_last_loaded_scene_is_in_the_view_and_an_unfinished_one_is_known() {
    let mut state = LastState::default();
    state.asks(1, &open("game"));
    state.answered(1, true);
    state.asks(2, &load("a"));
    state.answered(2, true);
    state.asks(3, &load("b"));
    state.answered(3, true);
    state.asks(4, &load("a"));
    assert_eq!(
        (scenes(&state), loading(&state)),
        (vec!["b", "a"], vec!["a"])
    );
    state.answered(4, true);
    state.asks(5, &load("broken"));
    assert_eq!(loading(&state), ["broken"]);
    state.answered(5, false);
    assert_eq!((scenes(&state), loading(&state)), (vec!["b", "a"], vec![]));
    state.asks(6, &close("b"));
    state.answered(6, true);
    assert_eq!(scenes(&state), ["a"]);
}

#[test]
fn a_project_that_does_not_open_leaves_nothing_open() {
    let mut state = LastState::default();
    state.asks(1, &open("one"));
    state.asks(2, &load("a"));
    state.answered(1, true);
    state.answered(2, true);
    state.asks(3, &open("two"));
    assert!(state.project().is_some());
    state.answered(3, false);
    assert_eq!((state.project(), scenes(&state)), (None, vec![]));
}

#[test]
fn closing_does_not_touch_what_was_asked_for_later() {
    let mut state = LastState::default();
    state.asks(1, &CloseProject {}.into_any());
    state.asks(2, &open("game"));
    state.asks(3, &load("a"));
    state.answered(1, true);
    assert!(state.project().is_some());
    assert_eq!(scenes(&state), ["a"]);
    state.answered(2, true);
    state.answered(3, true);
    state.asks(4, &close("a"));
    state.asks(5, &load("a"));
    state.answered(4, true);
    assert_eq!(scenes(&state), ["a"]);
    state.answered(5, true);
    assert_eq!(scenes(&state), ["a"]);
}

fn any_question() -> impl Strategy<Value = AnyQuestion> {
    prop_oneof![
        prop::sample::select(vec!["a", "b", "c"]).prop_map(load),
        prop::sample::select(vec!["a", "b", "c"]).prop_map(close),
        prop::sample::select(vec!["one", "two"]).prop_map(open),
        Just(CloseProject {}.into_any()),
    ]
}

/// An engine that does everything at once, in its order.
#[derive(Default)]
struct Model {
    project: Option<ProjectFolder>,
    scenes: Vec<PathInProject>,
}

impl Model {
    fn does(&mut self, question: &AnyQuestion, works: bool) -> bool {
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
            AnyQuestion::CloseScene(CloseScene { scene }) => {
                let before = self.scenes.len();
                self.scenes.retain(|other| other != scene);
                return self.scenes.len() < before;
            }
            AnyQuestion::End(_) => {}
        }
        true
    }
}

proptest! {
    /// The questions go out faster than the answers come back.
    #[test]
    fn it_agrees_with_the_engine_when_everything_is_answered(
        steps in prop::collection::vec((any_question(), prop::bool::weighted(0.8), 0..4_usize), 0..30),
    ) {
        let (mut state, mut model) = (LastState::default(), Model::default());
        let mut answers = std::collections::VecDeque::new();
        for (number, (question, works, answered)) in (1..).zip(&steps) {
            state.asks(number, question);
            answers.push_back((number, model.does(question, *works)));
            for _ in 0..*answered {
                if let Some((number, worked)) = answers.pop_front() {
                    state.answered(number, worked);
                }
            }
        }
        for (number, worked) in answers {
            state.answered(number, worked);
        }
        prop_assert!(state.loading().next().is_none());
        prop_assert_eq!(state.project(), model.project.as_ref());
        let mut open: Vec<_> = state.scenes().cloned().collect();
        let mut really: Vec<_> = model.scenes;
        open.sort();
        really.sort();
        prop_assert_eq!(open, really);
    }
}
