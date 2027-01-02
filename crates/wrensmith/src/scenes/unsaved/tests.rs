// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::cell::Cell;
use std::fs;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::test::TestWindowExt;
use gpui_kit::{AnyWindowHandle, AppContext, Entity, TestAppContext};
use wrensmith_desk::DeskError;
use wrensmith_link::message::{
    EditScene, SaveScene, SceneAuthor, SceneCommand, SceneEdit, Text, ThingHolder, ThingPlace,
};
use wrensmith_project::ProjectRoot;

use super::{Closes, ask};
use crate::MainWindow;
use crate::messages::tests::{live_words, settle};
use crate::project::Project;
use crate::scenes::open::OpenScenes;
use crate::scenes::open::tests::{agent, game, load, path};

fn wait(what: &str, cx: &mut TestAppContext, mut is_so: impl FnMut(&mut TestAppContext) -> bool) {
    let begun = Instant::now();
    while !is_so(cx) {
        assert!(
            begun.elapsed() < Duration::from_secs(60),
            "{what} never comes"
        );
        std::thread::sleep(Duration::from_millis(5));
        cx.run_until_parked();
    }
}

fn adds(name: &str, author: SceneAuthor) -> EditScene {
    EditScene {
        scene: path("a.bsn"),
        command: SceneCommand {
            name: None,
            author,
            edits: vec![SceneEdit::Add {
                place: ThingPlace::LastIn(ThingHolder::Top),
                things: name.into(),
            }],
            gesture: None,
        },
    }
}

/// Works as a person, also while the question is open.
fn work(scenes: &Entity<OpenScenes>, cx: &mut TestAppContext) {
    let edit = adds("#New", SceneAuthor::Person);
    let edited = scenes.read_with(cx, |scenes, _| scenes.ask(edit)).unwrap();
    edited.wait().unwrap();
}

/// The clock of a test stands still while the desk works. It only moves before the press, so that no wait of the question
/// ends too early on a busy computer.
fn click(id: &'static str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    cx.update_window(window, |_, window, _| window.activate_window())
        .unwrap();
    settle(cx);
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.click(id, cx);
    })
    .unwrap();
    cx.run_until_parked();
}

fn has(id: &'static str, window: AnyWindowHandle, cx: &mut TestAppContext) -> bool {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.try_find(id).is_some()
    })
    .unwrap()
}

fn says(words: &str, window: AnyWindowHandle, cx: &mut TestAppContext) -> bool {
    live_words(window, cx).iter().any(|one| one.contains(words))
}

/// The person decided about the work that they saw, and not about what came after it.
#[gpui_kit::test]
fn newer_work_is_never_thrown_away_without_a_question(cx: &mut TestAppContext) {
    let folder = game(&["a.bsn"]);
    cx.executor().allow_parking();
    cx.update(crate::start);
    cx.update(|cx| cx.set_reduce_motion(true));
    cx.update(MainWindow::open).detach();
    cx.run_until_parked();
    let window = cx.windows()[0];
    let root = ProjectRoot::open(folder.path()).unwrap();
    let project = cx.update(|cx| cx.new(|cx| Project::new(root, cx)));
    let scenes = project.read_with(cx, |project, cx| project.engine().read(cx).scenes().clone());
    load(&scenes, &folder, "a.bsn", cx).unwrap();
    work(&scenes, cx);

    let closed = Rc::new(Cell::new(false));
    let tells = Rc::clone(&closed);
    cx.update_window(window, |_, window, cx| {
        ask(&project, Closes::Project, window, cx, move |_, _| {
            tells.set(true);
        });
    })
    .unwrap();
    wait("the question", cx, |cx| has("unsaved-question", window, cx));
    work(&scenes, cx);
    click("close-without-saving", window, cx);
    let newer = "There is newer work now.";
    wait("the question again", cx, |cx| says(newer, window, cx));
    assert!(!closed.get());

    // A copy has only the work of its moment too.
    fs::write(folder.path().join("a.bsn"), "#Tree\n").unwrap();
    click("save-and-close", window, cx);
    wait("the button for a copy", cx, |cx| {
        has("save-copy", window, cx)
    });
    click("save-copy", window, cx);
    let elsewhere = tempfile::tempdir().unwrap();
    let copy = elsewhere.path().join("a.bsn");
    cx.simulate_new_path_selection(|_| Some(copy.clone()));
    let safe = "Everything is safe now.";
    wait("the copy", cx, |cx| says(safe, window, cx));
    assert_eq!(
        fs::read_to_string(&copy).unwrap().matches("#New").count(),
        2
    );
    assert!(!has("close-without-saving", window, cx));
    work(&scenes, cx);
    click("go-on", window, cx);
    wait("the question again", cx, |cx| says(newer, window, cx));
    assert!(has("close-without-saving", window, cx) && !closed.get());
    click("close-without-saving", window, cx);
    wait("the end", cx, |_| closed.get());
    assert_eq!(
        fs::read_to_string(folder.path().join("a.bsn")).unwrap(),
        "#Tree\n"
    );
}

/// What the person decides about stays as they see it. An agent goes on when the person does.
#[gpui_kit::test]
fn an_agent_changes_and_saves_nothing_while_the_person_is_asked(cx: &mut TestAppContext) {
    let folder = game(&["a.bsn"]);
    cx.executor().allow_parking();
    cx.update(crate::start);
    cx.update(|cx| cx.set_reduce_motion(true));
    cx.update(MainWindow::open).detach();
    cx.run_until_parked();
    let window = cx.windows()[0];
    let root = ProjectRoot::open(folder.path()).unwrap();
    let project = cx.update(|cx| cx.new(|cx| Project::new(root, cx)));
    let scenes = project.read_with(cx, |project, cx| project.engine().read(cx).scenes().clone());
    load(&scenes, &folder, "a.bsn", cx).unwrap();
    work(&scenes, cx);
    let agent = agent(&scenes, cx);
    let add = || {
        let author = SceneAuthor::Agent {
            tool: Text::shortened("Claude Code"),
            task: Text::shortened("a fence"),
        };
        agent.ask(adds("#Fence", author))
    };
    let save = || {
        agent.ask(SaveScene {
            scene: path("a.bsn"),
        })
    };

    for closes in [Closes::Project, Closes::Tab(path("a.bsn"))] {
        cx.update_window(window, |_, window, cx| {
            ask(&project, closes, window, cx, |_, _| {
                panic!("nothing closes");
            });
        })
        .unwrap();
        wait("the question", cx, |cx| has("unsaved-question", window, cx));
        let (added, saved) = (add(), save());
        assert_eq!(added.wait().map(drop), Err(DeskError::PersonIsAsked));
        assert_eq!(saved.wait().map(drop), Err(DeskError::PersonIsAsked));
        let text = fs::read_to_string(folder.path().join("a.bsn")).unwrap();
        assert_eq!(text, "#Hut\n");
        click("stay", window, cx);
        wait("the end of the question", cx, |cx| {
            !has("unsaved-question", window, cx)
        });
    }
    add().wait().unwrap();
    save().wait().unwrap();
    let text = fs::read_to_string(folder.path().join("a.bsn")).unwrap();
    assert_eq!(text.matches("#Fence").count(), 1, "{text}");
}

/// Somebody asks for the end twice, and a change failed in between. The question that is open still has to say it.
#[gpui_kit::test]
fn a_second_question_takes_no_reason_from_the_first(cx: &mut TestAppContext) {
    let folder = game(&["a.bsn"]);
    cx.executor().allow_parking();
    cx.update(crate::start);
    cx.update(|cx| cx.set_reduce_motion(true));
    cx.update(MainWindow::open).detach();
    cx.run_until_parked();
    let window = cx.windows()[0];
    let root = ProjectRoot::open(folder.path()).unwrap();
    let project = cx.update(|cx| cx.new(|cx| Project::new(root, cx)));
    let scenes = project.read_with(cx, |project, cx| project.engine().read(cx).scenes().clone());
    load(&scenes, &folder, "a.bsn", cx).unwrap();
    let until = scenes.update(cx, |scenes, _| {
        scenes.comes_later(path("a.bsn"), "It waits.".into())
    });
    let asks = |cx: &mut TestAppContext| {
        cx.update_window(window, |_, window, cx| {
            ask(&project, Closes::Project, window, cx, |_, _| {
                panic!("it closed")
            });
        })
        .unwrap();
        cx.run_until_parked();
    };
    asks(cx);
    cx.executor().advance_clock(Duration::from_secs(3));
    wait("the question", cx, |cx| has("unsaved-question", window, cx));
    scenes.update(cx, |scenes, _| {
        scenes.did_not_take(path("a.bsn"), "It failed.".into());
    });
    asks(cx);
    drop(until);
    click("save-and-close", window, cx);
    wait("the reason", cx, |cx| {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.try_find(("no-value", 0_usize)).is_some()
        })
        .unwrap()
    });
}

/// A busy desk answers late that nothing is unsaved. The question says so, and only the person closes something.
#[gpui_kit::test]
fn a_question_without_anything_in_it_waits_for_the_person(cx: &mut TestAppContext) {
    let folder = game(&["a.bsn"]);
    cx.executor().allow_parking();
    cx.update(crate::start);
    cx.update(|cx| cx.set_reduce_motion(true));
    cx.update(MainWindow::open).detach();
    cx.run_until_parked();
    let window = cx.windows()[0];
    let root = ProjectRoot::open(folder.path()).unwrap();
    let project = cx.update(|cx| cx.new(|cx| Project::new(root, cx)));
    let scenes = project.read_with(cx, |project, cx| project.engine().read(cx).scenes().clone());
    load(&scenes, &folder, "a.bsn", cx).unwrap();
    let until = scenes.update(cx, |scenes, _| {
        scenes.comes_later(path("a.bsn"), "It waits.".into())
    });
    let closed = Rc::new(Cell::new(false));
    let tells = Rc::clone(&closed);
    cx.update_window(window, |_, window, cx| {
        ask(&project, Closes::Project, window, cx, move |_, _| {
            tells.set(true);
        });
    })
    .unwrap();
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_secs(3));
    wait("the question", cx, |cx| has("unsaved-question", window, cx));
    drop(until);
    wait("the sentence", cx, |cx| {
        says("There is nothing to save now.", window, cx)
    });
    assert!(!closed.get());
    assert!(!has("close-without-saving", window, cx) && !has("save-and-close", window, cx));
    click("go-on", window, cx);
    wait("the end", cx, |_| closed.get());
}

/// An older failure in a scene that stays open has a name. One without a name in the scene that closes still has to be said.
#[gpui_kit::test]
fn a_failure_of_another_scene_hides_none_of_this_one(cx: &mut TestAppContext) {
    let folder = game(&["a.bsn", "b.bsn"]);
    cx.executor().allow_parking();
    cx.update(crate::start);
    cx.update(|cx| cx.set_reduce_motion(true));
    cx.update(MainWindow::open).detach();
    cx.run_until_parked();
    let window = cx.windows()[0];
    let root = ProjectRoot::open(folder.path()).unwrap();
    let project = cx.update(|cx| cx.new(|cx| Project::new(root, cx)));
    let scenes = project.read_with(cx, |project, cx| project.engine().read(cx).scenes().clone());
    for name in ["a.bsn", "b.bsn"] {
        load(&scenes, &folder, name, cx).unwrap();
    }
    let until = scenes.update(cx, |scenes, _| {
        scenes.did_not_take(path("a.bsn"), "It failed.".into());
        scenes.comes_later(path("b.bsn"), "It waits.".into())
    });
    let closes = Closes::Tab(path("b.bsn"));
    cx.update_window(window, |_, window, cx| {
        ask(&project, closes, window, cx, |_, _| panic!("it closed"));
    })
    .unwrap();
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_secs(3));
    wait("the question", cx, |cx| has("unsaved-question", window, cx));
    let edit = EditScene {
        scene: path("b.bsn"),
        command: SceneCommand {
            name: None,
            author: SceneAuthor::Person,
            edits: vec![SceneEdit::Add {
                place: ThingPlace::LastIn(ThingHolder::Top),
                things: "#".into(),
            }],
            gesture: None,
        },
    };
    let edited = scenes.read_with(cx, |scenes, _| scenes.ask(edit)).unwrap();
    edited.wait().unwrap_err();
    drop(until);
    click("save-and-close", window, cx);
    wait("the reason", cx, |cx| {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.try_find(("no-value", 0_usize)).is_some()
        })
        .unwrap()
    });
}
