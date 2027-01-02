// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Values that name a file of the game.

use std::fs;

use gpui_kit::{MouseButton, TestAppContext};

use super::*;

const SIGN: &str = "#Inn
village::Sign { picture: Some(\"gone.png\"), sound: \"step.ogg\" }
";

fn type_keys(typed: &str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    for key in typed.chars() {
        press(window, &key.to_string(), cx);
    }
}

/// Puts files in the game after the scene opened, as another program does.
fn add_files(scene: &Path) {
    let assets = scene.parent().unwrap();
    fs::create_dir_all(assets.join("walls")).unwrap();
    for (name, long) in [
        ("step.ogg", 10),
        ("walls/wood.png", 2_400),
        ("walls/rock.webp", 10),
    ] {
        fs::write(assets.join(name), vec![0; long]).unwrap();
    }
}

#[gpui_kit::test]
fn a_file_comes_from_the_list_of_its_kind(cx: &mut TestAppContext) {
    let (_desk, file, window) = open_with("sign.bsn", SIGN, cx);
    let before = fs::read_to_string(&file).unwrap();
    wait_words("Picture. This file is not there.", cx);
    wait_words("Sound. This file is not there.", cx);
    add_files(&file);
    click_field("Picture. This file is not there.", window, cx);
    wait_words("walls/wood.png", cx);
    wait_without("Looking for more files…", cx);
    // The same look says that the sound is there now.
    wait_without("Sound. This file is not there.", cx);
    type_keys("wood", window, cx);
    wait_without("walls/rock.webp", cx);
    press(window, "enter", cx);
    let has_focus = look(window, cx, |window| {
        let all = window.elements();
        // The menu bar in the window of Windows and Linux cannot say whether it has the keyboard.
        let named = |name: &str| name.starts_with("Picture");
        let mut fields = all.iter().filter(|it| it.label().is_some_and(named));
        fields.any(|it| it.focused() == Some(true))
    });
    assert_eq!(has_focus, Some(true), "the field has the keyboard again");
    let part = "picture: Some(\"walls/wood.png\")";
    holds_one_step(&file, &before, part, window, cx);

    click_field("Picture. This file is not there.", window, cx);
    wait_words("Nothing", cx);
    type_keys("nothing", window, cx);
    press(window, "enter", cx);
    holds_one_step(&file, &before, "picture: None", window, cx);
}

/// A person types before the look at the folder is done. The answer empties nothing, and Enter takes what they see.
#[gpui_kit::test]
fn new_files_leave_the_search_as_it_is(cx: &mut TestAppContext) {
    let (_desk, file, window) = open_with("sign.bsn", SIGN, cx);
    wait_words("Picture. This file is not there.", cx);
    add_files(&file);
    cx.update_window(window, |_, window, cx| {
        let field = window.find_by_label("Picture. This file is not there.");
        let place = field.bounds().center();
        window.pointer_down(place, MouseButton::Left, cx);
        window.pointer_up(place, MouseButton::Left, cx);
        window.render_frame(cx);
        window.input("wood", cx);
    })
    .unwrap();
    wait_words("walls/wood.png", cx);
    wait_without("walls/rock.webp", cx);
    step(cx);
    press(window, "enter", cx);
    wait_words(&not_saved(&file), cx);
    let text = save(&file, window, cx);
    assert!(text.contains("Some(\"walls/wood.png\")"), "{text}");
}

/// Nobody can say of these whether they are there, so they are not red, and another file can take their place.
#[gpui_kit::test]
fn a_file_of_the_program_and_a_part_of_a_file_stay_as_they_are(cx: &mut TestAppContext) {
    const INSIDE: &str = "#Inn
village::Sign { picture: Some(\"embedded://game/logo.png\"), sound: \"gone.ogg#loud\" }
";
    let (_desk, file, window) = open_with("sign-inside.bsn", INSIDE, cx);
    let before = fs::read_to_string(&file).unwrap();
    // The part behind "#" does not hide that the file is gone.
    wait_words("Sound. This file is not there.", cx);
    wait_words("gone.ogg#loud", cx);
    wait_words("embedded://game/logo.png", cx);
    wait_without("Picture. This file is not there.", cx);
    add_files(&file);
    click_field("Sound. This file is not there.", window, cx);
    wait_words("step.ogg", cx);
    type_keys("step", window, cx);
    press(window, "enter", cx);
    holds_one_step(&file, &before, "sound: \"step.ogg\"", window, cx);
}

/// A game reads only the kinds of files that its Bevy has.
#[gpui_kit::test]
fn a_file_that_the_game_cannot_read_asks_first(cx: &mut TestAppContext) {
    let (_desk, file, window) = open_with("sign.bsn", SIGN, cx);
    let game = file.ancestors().nth(2).unwrap().join("Cargo.toml");
    let (before, needs) = (
        fs::read_to_string(&file).unwrap(),
        fs::read_to_string(&game).unwrap(),
    );
    wait_words("Picture. This file is not there.", cx);
    add_files(&file);
    for answer in ["cancel", "add-it"] {
        click_field("Picture. This file is not there.", window, cx);
        wait_words("walls/rock.webp", cx);
        type_keys("rock", window, cx);
        press(window, "enter", cx);
        wait_words("Use “rock.webp”?", cx);
        wait_words("features = [\"webp\"]", cx);
        assert_eq!(fs::read_to_string(&file).unwrap(), before);
        assert_eq!(fs::read_to_string(&game).unwrap(), needs);
        click(answer, cx);
        wait_without("Use “rock.webp”?", cx);
    }
    wait_words(&not_saved(&file), cx);
    let text = save(&file, window, cx);
    assert!(text.contains("Some(\"walls/rock.webp\")"), "{text}");
    assert!(fs::read_to_string(&game).unwrap().contains("\"webp\""));
}
