// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use wrensmith_project::trust::FolderMark;

use crate::app::LastState;
use crate::app::last_state::Ended;
use crate::message::{
    AnyQuestion, CloseProject, ForgetScene, InputNumber, OpenProject, PathInProject, ProjectFolder,
    Question as _, ShowScene,
};

fn scene(name: &str) -> PathInProject {
    name.to_owned().try_into().expect("a path")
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

fn open() -> AnyQuestion {
    let root = if cfg!(windows) { r"C:\" } else { "/" };
    let mark = FolderMark::try_from("1-2".to_owned()).expect("a mark");
    let folder = ProjectFolder::new(format!("{root}game"), mark).expect("a complete path");
    OpenProject { folder }.into_any()
}

fn reached(state: &LastState) -> Option<&str> {
    state.reached().map(PathInProject::as_str)
}

fn suspects(state: &LastState) -> Vec<&str> {
    state.suspects().map(PathInProject::as_str).collect()
}

/// Notes an answer, and that nothing is new any more.
fn answered(state: &mut LastState, number: u64, how: Ended) {
    state.answered(number, how);
    state.settle(&[number]);
}

/// A project is open, and this scene is in the view.
fn showing(name: &str) -> LastState {
    let mut state = LastState::default();
    state.asks(1, &open());
    state.asks(2, &show(name, 0));
    answered(&mut state, 1, Ended::Worked);
    answered(&mut state, 2, Ended::Worked);
    state
}

#[test]
fn a_scene_that_does_not_work_leaves_the_one_before_in_the_view() {
    for how in [Ended::Failed, Ended::TakenBack, Ended::NotBegun] {
        let mut state = showing("a");
        state.asks(3, &show("broken", 0));
        assert_eq!(reached(&state), Some("broken"));
        assert_eq!(suspects(&state), ["broken"]);
        answered(&mut state, 3, how);
        assert_eq!(reached(&state), Some("a"), "{how:?}");
        assert_eq!(suspects(&state), [""; 0], "{how:?}");
    }
}

#[test]
fn a_project_that_closes_or_does_not_open_takes_its_scene_along() {
    for (question, how) in [
        (CloseProject::default().into_any(), Ended::Worked),
        (open(), Ended::Worked),
        (open(), Ended::Failed),
    ] {
        let mut state = showing("a");
        state.asks(3, &question);
        answered(&mut state, 3, how);
        assert_eq!(reached(&state), None, "{question:?}");
    }
}

/// The app does not wait for one answer before it asks the next thing.
#[test]
fn an_answer_does_not_touch_what_was_asked_for_later() {
    let mut state = showing("a");
    state.asks(3, &open());
    state.asks(4, &show("b", 0));
    answered(&mut state, 3, Ended::NotBegun);
    assert_eq!(suspects(&state), ["b"]);
    answered(&mut state, 4, Ended::Failed);
    assert_eq!(reached(&state), Some("a"), "the old project is still open");
    state.asks(5, &CloseProject::default().into_any());
    state.asks(6, &open());
    state.asks(7, &show("c", 0));
    answered(&mut state, 5, Ended::Worked);
    answered(&mut state, 6, Ended::Worked);
    assert_eq!(reached(&state), Some("c"));
}

#[test]
fn a_scene_is_a_suspect_until_a_picture_shows_it_or_some_time_went_by() {
    let mut state = LastState::default();
    state.asks(1, &open());
    state.answered(1, Ended::Worked);
    state.asks(2, &show("a", 0));
    assert!(state.answered(2, Ended::Worked), "it is in the view");
    state.expects(2, InputNumber(7));
    state.shown(InputNumber(6));
    assert_eq!(suspects(&state), ["a"]);
    state.shown(InputNumber(8));
    assert_eq!(suspects(&state), [""; 0]);
    // No picture proves this one, because the engine has no size yet.
    state.asks(3, &show("b", 0));
    assert!(state.answered(3, Ended::Worked));
    state.shown(InputNumber(9));
    assert_eq!(suspects(&state), ["b"]);
    state.settle(&[3]);
    assert_eq!(suspects(&state), [""; 0]);
}

#[test]
fn a_scene_in_pieces_is_a_suspect_from_its_first_piece() {
    let mut state = showing("a");
    state.asks(3, &show("b", 1));
    state.asks(4, &show("b", 0));
    assert!(!state.answered(3, Ended::Worked), "one more has to come");
    assert_eq!(suspects(&state), ["b"]);
    answered(&mut state, 4, Ended::Worked);
    assert_eq!(
        reached(&state),
        Some("b"),
        "it takes the place of the other one"
    );
    assert_eq!(suspects(&state), [""; 0]);
    state.asks(5, &ForgetScene { scene: scene("b") }.into_any());
    answered(&mut state, 5, Ended::Worked);
    assert_eq!(reached(&state), None);
}

/// An end before that says nothing about a scene that still waits.
#[test]
fn a_scene_is_reached_when_the_project_is_open() {
    let mut state = LastState::default();
    // The app asks for the first scene before it knows that the project is open.
    state.asks(1, &open());
    state.asks(2, &show("a", 0));
    assert_eq!((reached(&state), suspects(&state)), (None, vec![]));
    answered(&mut state, 1, Ended::Worked);
    assert_eq!((reached(&state), suspects(&state)), (Some("a"), vec!["a"]));
}
