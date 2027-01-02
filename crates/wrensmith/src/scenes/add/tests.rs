// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The window with a real field and real keys, and without an engine.

#![expect(
    clippy::disallowed_methods,
    reason = "windows have their size in pixels"
)]

use std::cell::RefCell;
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
use super::{Chosen, Missing, Thing, browse, lately};
use crate::MainWindow;
use crate::messages::tests::{click, has, live_words, nodes, settle};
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
    begin(cx);
    let (files, _) = show(around, lately, false, cx);
    (cx.windows()[0], files)
}

fn begin(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    cx.update(crate::start);
    // A dialog that moves stays until it is out of sight.
    cx.update(|cx| cx.set_reduce_motion(true));
    cx.update(MainWindow::open).detach();
    cx.run_until_parked();
}

type Added = Rc<RefCell<Vec<Chosen>>>;

/// Shows it, and keeps what was added.
fn show(
    around: &Path,
    lately: &[Chosen],
    is_flat: bool,
    cx: &mut TestAppContext,
) -> (Entity<Shelf>, Added) {
    let window = cx.windows()[0];
    let scene = PathInProject::try_from("assets/a.bsn".to_owned()).unwrap();
    let game = Some(around.to_owned());
    let files = cx.new(|_| Shelf::new(game, scene));
    let (shown, added) = (files.clone(), Added::default());
    let adds = added.clone();
    cx.update_window(window, |_, window, cx| {
        let then = Rc::new(move |chosen, _: &mut _, _: &mut _| adds.borrow_mut().push(chosen));
        let offer = browse::Offer {
            engine: gpui_kit::WeakEntity::new_invalid(),
            files: shown,
            lately: lately.to_vec(),
            is_flat,
            is_here: false,
        };
        browse::show(then, offer, window, cx);
    })
    .unwrap();
    (files, added)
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
    // The pictures stand below the button.
    keys("down", window, cx);
    assert!(focused("add-pictures", window, cx));
    assert_eq!(chosen(window, cx), ["Cube"]);
    keys("up", window, cx);
    assert!(focused("add-group", window, cx));
    activate(window, cx);
    settle(cx);
    keys("enter", window, cx);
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

/// Puts these files into the window, as the end of a look does.
fn find(paths: &[&str], around: &Path, files: &Entity<Shelf>, cx: &mut TestAppContext) {
    let root = ProjectRoot::open(around).unwrap();
    let scene = PathInProject::try_from("assets/a.bsn".to_owned()).unwrap();
    fs::create_dir_all(around.join("assets")).unwrap();
    let all = paths.iter().map(|path| {
        fs::write(around.join("assets").join(path), "").unwrap();
        File::there(path, &scene, &root).unwrap()
    });
    let all = all.collect();
    files.update(cx, |files, cx| {
        files.found = Some(Files { all, missing: None });
        cx.notify();
    });
    settle(cx);
}

/// What is blue is what Enter adds, whatever came before it.
#[gpui_kit::test]
fn enter_adds_the_blue_thing(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    begin(cx);
    let window = cx.windows()[0];
    let fixed = [
        ("c a down backspace", "Cube"),
        ("c a down escape c a", "Capsule"),
        ("a i r", "Sky"),
        ("c a up", "Camera"),
    ];
    for (pressed, name) in fixed {
        let (_files, added) = show(around.path(), &[], false, cx);
        keys(pressed, window, cx);
        assert_eq!(chosen(window, cx), [name], "{pressed}");
        keys("enter", window, cx);
        let added: Vec<_> = added.borrow().iter().map(Chosen::name).collect();
        assert_eq!(added, [name], "{pressed}");
    }
    let mut random = 7_usize;
    for _ in 0..40 {
        let (files, added) = show(around.path(), &[], false, cx);
        let mut pressed = vec!["l"];
        for step in 0..8 {
            random = random.wrapping_mul(75).wrapping_add(74) % 65_537;
            let all = ["c", "a", "l", "s", "down", "down", "up", "backspace", "o"];
            pressed.push(all[random % all.len()]);
            keys(pressed.last().unwrap(), window, cx);
            if step == 4 {
                find(&["tall_castle.glb", "sail.glb"], around.path(), &files, cx);
            }
        }
        let blue = chosen(window, cx);
        // Enter comes at once after a letter.
        keys("enter", window, cx);
        let added: Vec<_> = added.borrow().iter().map(Chosen::name).collect();
        if has("add", window, cx) {
            assert_eq!((blue.len(), added.len()), (0, 0), "{pressed:?}");
            keys("escape escape", window, cx);
        } else {
            // With an empty field the group is blue too.
            assert_eq!(
                blue.last(),
                added.first().map(ToString::to_string).as_ref(),
                "{pressed:?}"
            );
        }
    }
}

/// A row moves when the files of the project arrive, and the choice goes with it.
#[gpui_kit::test]
fn files_that_arrive_leave_the_choice_alone(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    begin(cx);
    let window = cx.windows()[0];
    let (files, added) = show(around.path(), &[], false, cx);
    keys("e m up", window, cx);
    let blue = chosen(window, cx);
    find(&["em.glb", "gem.glb"], around.path(), &files, cx);
    assert_eq!(chosen(window, cx), blue);
    // The mouse rests on another row, and a letter starts again at the best one.
    cx.update_window(window, |_, window, cx| {
        let rows = window.find_all_by_role(Role::ListBoxOption);
        let gem = rows.iter().find(|row| row.label().unwrap() == "gem.glb");
        let at = gem.unwrap().bounds().center();
        window.simulate_mouse_move(at, cx);
    })
    .unwrap();
    settle(cx);
    assert_eq!(chosen(window, cx), ["gem.glb"]);
    keys("backspace", window, cx);
    assert_ne!(chosen(window, cx), ["gem.glb"]);
    let blue = chosen(window, cx);
    keys("enter", window, cx);
    assert_eq!(added.borrow()[0].name(), blue[0]);
}

#[gpui_kit::test]
fn a_screen_reader_hears_the_choice(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let (window, _files) = open(around.path(), cx);
    settle(cx);
    for (pressed, heard) in [("", "Cube"), ("c a", "Capsule"), ("down", "Camera")] {
        keys(pressed, window, cx);
        let words = live_words(window, cx);
        assert!(words.iter().any(|it| it == heard), "{pressed}: {words:?}");
    }
}

#[gpui_kit::test]
fn space_chooses_a_picture_that_tab_reached(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    begin(cx);
    let window = cx.windows()[0];
    let (_files, added) = show(around.path(), &[], false, cx);
    // A window that just came to the front takes no Space on a button.
    activate(window, cx);
    settle(cx);
    keys("tab down space", window, cx);
    assert_eq!(chosen(window, cx), ["Lights", "Sun"]);
    keys("right space", window, cx);
    assert_eq!(*added.borrow(), [Chosen::Thing(Thing::Lamp)]);
}

/// A flat scene can have groups of things too.
#[gpui_kit::test]
fn a_flat_scene_gets_only_an_empty_thing(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    begin(cx);
    let window = cx.windows()[0];
    for (pressed, blue) in [
        ("", 1),
        ("down left right up", 1),
        ("c u b e", 0),
        ("e m", 1),
    ] {
        let (_files, added) = show(around.path(), &[], true, cx);
        keys(pressed, window, cx);
        let empty = vec!["Empty thing"; blue];
        assert_eq!(chosen(window, cx), empty, "{pressed}");
        keys("enter", window, cx);
        assert_eq!(*added.borrow(), vec![Chosen::Empty; blue], "{pressed}");
        keys("escape escape", window, cx);
    }
}
