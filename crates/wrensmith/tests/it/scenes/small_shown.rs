// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Small pictures of the models of a project, in the window "Add something". The program that stands for the engine
//! draws a red square.

use std::time::SystemTime;

use wrensmith_project::Stamp;

use super::*;

/// Opens a project with these models beside one scene, which is in the view. A file that changed just now is drawn and
/// not kept, because nobody knows whether it is whole. So this waits until they are old enough.
fn open_with(files: &[&str], cx: &mut TestAppContext) -> (Desk, PathBuf, AnyWindowHandle) {
    let (desk, folder) = prepare(&["island.bsn"]);
    let files = files.iter().map(|file| folder.join("assets").join(file));
    let files: Vec<_> = files.collect();
    for file in &files {
        write(file, "a model").unwrap();
    }
    let is_old = |file: &PathBuf| {
        let found = fs::metadata(file).unwrap();
        Stamp::at(file, &found).is_settled(SystemTime::now())
    };
    assert!(wait_until(SOON, || (), || files.iter().all(is_old)));
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("island.bsn", window, cx);
    wait_for("the picture", cx, draws("island.bsn"));
    (desk, folder, window)
}

/// Opens the window with the models of the project.
fn look_at_models(window: AnyWindowHandle, cx: &mut TestAppContext) {
    act(window, "scene::Add", cx);
    wait_id("add", cx);
    press(window, "left", cx);
    for _ in 0..4 {
        press(window, "down", cx);
    }
    wait_id(("picture", 0_usize), cx);
}

fn close(window: AnyWindowHandle, cx: &mut TestAppContext) {
    press(window, "escape", cx);
    wait_so("the end of the window", cx, |cx| {
        look(window, cx, |window| window.find_all("add").is_empty()) == Some(true)
    });
}

fn lines(desk: &Desk, name: &str) -> Vec<String> {
    let text = fs::read_to_string(desk.path("programs").join(name)).unwrap_or_default();
    text.lines().map(ToOwned::to_owned).collect()
}

#[gpui_kit::test]
fn a_picture_is_drawn_once_and_then_kept(cx: &mut TestAppContext) {
    let (desk, folder, window) = open_with(&["hut.glb"], cx);
    let before = |cx: &mut TestAppContext| {
        look(window, cx, |window| {
            window.find(("picture", 0_usize)).bounds()
        })
    };
    // Somebody who only passes by asks for nothing.
    act(window, "scene::Add", cx);
    wait_id("add", cx);
    for key in ["left", "down", "down", "down", "down", "up"] {
        press(window, key, cx);
    }
    for _ in 0..5 {
        step(cx);
    }
    assert_eq!(lines(&desk, "starts").len(), 1, "only the one of the view");
    close(window, cx);
    for _ in 0..3 {
        look_at_models(window, cx);
        let place = before(cx);
        wait_id(("drawn", 0_usize), cx);
        assert_eq!(before(cx), place, "nothing moves when a picture comes");
        close(window, cx);
    }
    assert_eq!(lines(&desk, "small"), ["assets/hut.glb"]);
    write(&folder.join("assets/hut.glb"), "another model").unwrap();
    look_at_models(window, cx);
    wait_id(("drawn", 0_usize), cx);
    assert_eq!(lines(&desk, "small").len(), 2, "the file changed");
}

/// A new engine says whether it was the file, and after that nobody tries it again. The view does not hear of it.
#[gpui_kit::test]
fn a_file_that_ends_the_engine_says_so(cx: &mut TestAppContext) {
    let (desk, _, window) = open_with(&["ends.glb", "hut.glb", "nothing.glb"], cx);
    for _ in 0..2 {
        look_at_models(window, cx);
        // The focus stays in the field, and the reason is said and stands at the bottom as soon as it is known.
        press(window, "right", cx);
        let places = |cx: &mut TestAppContext| {
            look(window, cx, |window| {
                let add = window.find("add").bounds();
                let pictures = [0_usize, 2].map(|at| window.find(("picture", at)).bounds());
                (add, pictures)
            })
        };
        let before = places(cx);
        let why = "This file has no picture, because the 3D engine stopped while it drew one.";
        wait_words(&format!("ends.glb. {why}"), cx);
        wait_id("no-picture", cx);
        assert_eq!(places(cx), before, "nothing moves for it");
        wait_id(("drawn", 1_usize), cx);
        press(window, "right", cx);
        wait_so("no reason any more", cx, |cx| {
            look(window, cx, |window| {
                window.find_all("no-picture").is_empty()
            }) == Some(true)
        });
        for (row, why) in [
            (0_usize, "the 3D engine stopped"),
            (2, "This model shows nothing"),
        ] {
            wait_so(why, cx, |cx| {
                let said = look(window, cx, |window| {
                    let picture = window.find(("picture", row));
                    picture.description().map(ToOwned::to_owned)
                });
                said.flatten().is_some_and(|said| said.contains(why))
            });
        }
        close(window, cx);
    }
    let drawn = lines(&desk, "small");
    let tries = drawn.iter().filter(|it| *it == "assets/ends.glb").count();
    assert_eq!(tries, 2, "{drawn:?}");
    // The one of the view, two that ended, and the next one for pictures.
    assert_eq!(lines(&desk, "starts").len(), 4);
}
