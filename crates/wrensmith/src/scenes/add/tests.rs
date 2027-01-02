// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The window with a real field and real keys, and without an engine.

#![expect(
    clippy::disallowed_methods,
    reason = "windows have their size in pixels"
)]

use std::fs;
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::component::WindowExt;
use gpui_kit::test::{TestQueryExt, TestWindowExt};
use gpui_kit::{
    AnyWindowHandle, AppContext, ElementId, Entity, Role, SharedString, TestAppContext,
    VisualTestContext, px, size,
};
use wrensmith_link::message::PathInProject;
use wrensmith_project::ProjectRoot;
use wrensmith_project::{Build, Folders};

use super::files::{File, Files, Shelf};
use super::{Chosen, Ground, Height, Missing, Target, Thing, browse, lately};
use crate::MainWindow;
use crate::messages::tests::{click, has, live_words, nodes, settle};
use crate::project::Project;
use crate::theme::{InterfaceSize, Look, set_look};
use crate::window::questions::tests::activate;

fn wait(files: &Entity<Shelf>, cx: &mut TestAppContext) {
    let begun = Instant::now();
    while files.read_with(cx, |files, _| files.looks) {
        assert!(begun.elapsed() < Duration::from_secs(20), "it never ends");
        std::thread::sleep(Duration::from_millis(10));
        cx.run_until_parked();
    }
    cx.run_until_parked();
}

/// Opens the window for a scene of a game in this folder.
fn open(around: &Path, cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<Shelf>) {
    open_with(around, &[], cx)
}

/// Opens it for somebody who added these last.
fn open_with(
    around: &Path,
    lately: &[Chosen],
    cx: &mut TestAppContext,
) -> (AnyWindowHandle, Entity<Shelf>) {
    cx.executor().allow_parking();
    cx.update(crate::start);
    // A dialog that moves stays until it is out of sight.
    cx.update(|cx| cx.set_reduce_motion(true));
    cx.update(MainWindow::open).detach();
    cx.run_until_parked();
    let window = cx.windows()[0];
    let scene = PathInProject::try_from("assets/a.bsn".to_owned()).unwrap();
    let root = ProjectRoot::open(around).unwrap();
    let project = cx.update(|cx| cx.new(|cx| Project::new(root, cx)));
    let game = Some(around.to_owned());
    let files = cx.new(|_| Shelf::new(game, scene.clone()));
    let target = Target {
        project: project.downgrade(),
        scene,
        link: None,
        ground: Ground::default(),
        height: Height::default(),
    };
    let shown = files.clone();
    cx.update_window(window, |_, window, cx| {
        let (target, lately) = (Rc::new(target), lately.to_vec());
        browse::show(target, shown, lately, false, window, cx);
    })
    .unwrap();
    (window, files)
}

/// The table has the names as Bevy spells them, and words of other programs.
#[gpui_kit::test]
fn the_search_finds_each_thing_by_all_its_names(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let (window, _files) = open(around.path(), cx);
    settle(cx);
    let rows = |cx: &mut TestAppContext| {
        let nodes = nodes(window, cx);
        let rows = nodes.values().map(|node| &node["aria"]);
        let rows = rows.filter(|aria| aria["role"] == "ListBoxOption");
        let names = rows.filter_map(|aria| Some(aria["label"].as_str()?.to_owned()));
        names.collect::<Vec<_>>()
    };
    let all = Thing::ALL.len();
    for thing in Thing::ALL {
        let own = SharedString::from(thing.name());
        for name in thing.other_names() {
            let mut visual = VisualTestContext::from_window(window, cx);
            visual.simulate_keystrokes("secondary-a");
            visual.simulate_input(name);
            let found = rows(cx);
            assert!(found.iter().any(|it| *it == own), "{name}: {found:?}");
            assert!(found.len() < all, "{name} finds everything");
        }
    }
}

/// A busy computer is no folder that cannot be read, and the next look finds the rest.
#[gpui_kit::test]
fn a_look_for_files_that_took_too_long_says_so_and_looks_again(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    fs::create_dir_all(around.path().join("assets")).unwrap();
    fs::write(around.path().join("assets/stone.glb"), "").unwrap();
    let (window, files) = open(around.path(), cx);
    // Among the shapes, nobody asks for the files.
    assert!(!has("about-files", window, cx));
    keys("s t o n e", window, cx);
    for (missing, says) in [
        (Missing::NotRead, "A folder could not be read"),
        (Missing::TooMuch, "There is too much in the folder assets"),
    ] {
        files.update(cx, |files, cx| {
            files.found = Some(Files {
                all: Vec::new(),
                missing: Some(missing),
            });
            cx.notify();
        });
        assert!(!has("look-again", window, cx));
        let words = format!("{:?}", nodes(window, cx));
        assert!(words.contains(says), "{says}: {words}");
        let is_unread = words.contains("could not be read");
        assert_eq!(is_unread, missing == Missing::NotRead, "{words}");
    }
    files.update(cx, |files, cx| {
        files.found = None;
        files.patience.first = Duration::ZERO;
        files.look(cx);
    });
    wait(&files, cx);
    let too_long = "Wrensmith did not finish its look at the files";
    let words = format!("{:?}", nodes(window, cx));
    assert!(words.contains(too_long), "{words}");
    assert!(!words.contains("could not be read"), "{words}");
    let heard = |cx: &mut TestAppContext| live_words(window, cx).join(" ");
    assert!(!heard(cx).contains(too_long), "nobody asked for it");
    click("look-again", window, cx);
    wait(&files, cx);
    assert!(heard(cx).contains(too_long));
    files.update(cx, |files, _| {
        files.patience.first = Duration::from_secs(60);
    });
    // The button has the focus, and Enter is for it and not for the chosen row.
    let mut visual = VisualTestContext::from_window(window, cx);
    let has_focus = |visual: &mut VisualTestContext| {
        visual.update(|window, cx| {
            window.render_frame(cx);
            window.find("look-again").focused() == Some(true)
        })
    };
    let tabs = (0..20).find(|_| {
        visual.simulate_keystrokes("tab");
        has_focus(&mut visual)
    });
    assert!(tabs.is_some(), "the keyboard does not reach the button");
    visual.simulate_keystrokes("enter");
    wait(&files, cx);
    assert!(has("add", window, cx), "Enter added the chosen thing");
    files.read_with(cx, |files, _| {
        let found = files.found.as_ref().unwrap();
        assert_eq!((found.missing, found.all.len()), (None, 1));
    });
    assert!(!has("look-again", window, cx));
    assert!(heard(cx).contains("found all files"));
    // A look ends when its list is gone, so nothing holds the files any longer.
    let held = files.downgrade();
    drop(files);
    cx.update_window(window, |_, window, cx| window.close_dialog(cx))
        .unwrap();
    settle(cx);
    cx.update_window(window, |_, window, cx| window.render_frame(cx))
        .unwrap();
    cx.run_until_parked();
    held.assert_released();
}

/// Presses the keys and lets them go, one after the other.
fn keys(keys: &str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    for key in keys.split_whitespace() {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.press(key, cx);
        })
        .unwrap();
        cx.run_until_parked();
    }
    settle(cx);
}

/// Returns the group and the picture that are chosen, in the order of the window.
fn chosen(window: AnyWindowHandle, cx: &mut TestAppContext) -> Vec<String> {
    let found = cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        let rows = window.find_all_by_role(Role::ListBoxOption);
        let rows = rows.iter().filter(|row| row.selected() == Some(true));
        let mut rows: Vec<_> = rows
            .map(|row| (row.bounds().left(), row.label().unwrap().to_string()))
            .collect();
        rows.sort_by(|one, other| one.0.partial_cmp(&other.0).unwrap());
        rows.into_iter().map(|(_, name)| name).collect::<Vec<_>>()
    });
    found.unwrap()
}

fn focused(id: &'static str, window: AnyWindowHandle, cx: &mut TestAppContext) -> bool {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.find(id).focused() == Some(true)
    })
    .unwrap()
}

#[gpui_kit::test]
fn the_arrow_keys_go_through_the_groups_and_their_pictures(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let (window, _files) = open(around.path(), cx);
    settle(cx);
    for (pressed, group, picture) in [
        ("", "Shapes", Some("Cube")),
        ("left right right", "Shapes", Some("Ball")),
        ("down", "Shapes", Some("Ring")),
        // The edges stop it.
        ("right right right down", "Shapes", Some("Stairs")),
        ("up up", "Shapes", Some("Cylinder")),
        ("home", "Shapes", Some("Cube")),
        ("left", "Shapes", None),
        ("down", "Lights", None),
        ("enter", "Lights", Some("Sun")),
        ("end", "Lights", Some("Spotlight")),
        ("home left down down", "Sky", None),
        ("down down down", "Empty thing", None),
        ("right", "Empty thing", None),
        ("up up up up up right", "Shapes", Some("Cube")),
    ] {
        keys(pressed, window, cx);
        let expected: Vec<_> = [Some(group), picture].into_iter().flatten().collect();
        assert_eq!(chosen(window, cx), expected, "{pressed}");
    }
    // While something stands in the field, these keys belong to its text.
    keys("c a left", window, cx);
    assert_eq!(chosen(window, cx), ["Capsule"]);
    keys("down", window, cx);
    assert_eq!(chosen(window, cx), ["Camera"]);
    keys("escape", window, cx);
    assert_eq!(chosen(window, cx), ["Shapes", "Cube"]);
    keys("escape", window, cx);
    assert!(!has("add", window, cx));
}

/// Somebody can go through it with Tab, and a letter searches from everywhere.
#[gpui_kit::test]
fn tab_reaches_the_groups_and_the_pictures(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let (window, _files) = open(around.path(), cx);
    settle(cx);
    keys("tab", window, cx);
    assert!(focused("add-groups", window, cx));
    keys("down", window, cx);
    assert_eq!(chosen(window, cx), ["Lights"]);
    keys("tab", window, cx);
    assert!(focused("add-pictures", window, cx));
    keys("right", window, cx);
    assert_eq!(chosen(window, cx), ["Lights", "Lamp"]);
    keys("c o n", window, cx);
    assert_eq!(chosen(window, cx), ["Cone"]);
}

/// In the smallest window with large text, a button has the groups.
#[gpui_kit::test]
fn one_button_has_the_groups_in_a_small_window(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let (window, _files) = open(around.path(), cx);
    let large = Look {
        size: InterfaceSize::new(200),
        ..Look::default()
    };
    cx.update(|cx| set_look(large, cx));
    cx.simulate_window_resize(window, size(px(800.), px(500.)));
    settle(cx);
    assert_eq!(chosen(window, cx), ["Cube"]);
    // All eight shapes are in sight, in two rows of four.
    let [first, last, whole] =
        [("picture", 0_usize), ("picture", 7), ("add", 0)].map(|(id, row)| {
            let id: ElementId = if id == "add" {
                id.into()
            } else {
                (id, row).into()
            };
            cx.update_window(window, |_, window, _| window.find(id).bounds())
                .unwrap()
        });
    assert!(first.top() < last.top() && last.bottom() <= whole.bottom());
    assert!(last.right() <= whole.right());
    keys("down up up", window, cx);
    assert!(focused("add-group", window, cx));
    keys("down", window, cx);
    keys("escape", window, cx);
    assert!(has("add", window, cx), "only the menu closes");
    assert!(focused("add-group", window, cx));
    // A window that just came to the front takes no Enter on a button.
    activate(window, cx);
    settle(cx);
    keys("enter down enter", window, cx);
    assert_eq!(chosen(window, cx), ["Sun"]);
    // The field has the keyboard again.
    keys("right", window, cx);
    assert_eq!(chosen(window, cx), ["Lamp"]);
    keys("c u b", window, cx);
    assert_eq!(chosen(window, cx), ["Cube"]);
    keys("escape escape", window, cx);
    assert!(!has("add", window, cx));
}

#[gpui_kit::test]
fn what_was_used_lately_stands_first_and_a_file_only_in_its_project(cx: &mut TestAppContext) {
    let (around, data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let [mine, other] = ["mine", "other"].map(|name| around.path().join(name));
    for game in [&mine, &other] {
        fs::create_dir_all(game.join("assets")).unwrap();
        fs::write(game.join("assets/stone.glb"), "").unwrap();
        fs::write(game.join("assets/a.bsn"), "").unwrap();
    }
    cx.executor().allow_parking();
    let folders = Folders::inside(data.path(), Build::Release);
    let scene = PathInProject::try_from("assets/a.bsn".to_owned()).unwrap();
    let root = ProjectRoot::open(&mine).unwrap();
    let file = |path| File::there(path, &scene, &root).map(Chosen::File);
    let stone = file("stone.glb").unwrap();
    assert_eq!(file("a.bsn"), None, "a scene inside itself");
    assert_eq!(file("gone.glb"), None);
    for chosen in [&Chosen::Thing(Thing::Lamp), &Chosen::Empty, &stone] {
        lately::keep(chosen, Some(mine.clone()), &folders);
    }
    let read = |game: &Path| lately::look(Some(game.to_owned()), &scene, &folders);
    let lamp = Chosen::Thing(Thing::Lamp);
    assert_eq!(read(&mine), [stone, Chosen::Empty, lamp.clone()]);
    assert_eq!(read(&other), [Chosen::Empty, lamp]);
    let (window, _files) = open_with(&mine, &read(&mine), cx);
    settle(cx);
    assert_eq!(chosen(window, cx), ["Used lately", "stone.glb"]);
}
