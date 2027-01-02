// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A colour of a shape, which needs a file in the game first.

use super::*;

const COLOUR: &str = "value-0bevy_pbr::mesh_material::MeshMaterial3d<\
                      bevy_pbr::pbr_material::StandardMaterial>";

#[gpui_kit::test]
fn a_shape_gets_its_own_colour(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("valued.bsn", cx);
    let materials = file.with_file_name("materials");
    choose_colour(COLOUR, "#CBCBCB", "#FF8800", window, cx);
    let line = "StandardMaterial>(\"materials/ff8800.gltf#Material0/std\")";
    holds_one_step(&file, INN, line, window, cx);
    let files: Vec<_> = fs::read_dir(&materials).unwrap().collect();
    assert_eq!(files.len(), 1, "{files:?}");

    // A person made something else of this one.
    fs::write(materials.join("0000ff.gltf"), "{}").unwrap();
    choose_colour(COLOUR, "#CBCBCB", "#0000FF", window, cx);
    wait_words("Somebody changed the file assets/materials/0000ff.gltf", cx);
    assert_eq!(fs::read_to_string(&file).unwrap(), INN);
    let other = fs::read_to_string(materials.join("0000ff.gltf")).unwrap();
    assert_eq!(other, "{}");
}

/// The field has the new colour at once and the shape does not, so the list says what goes on and what came of it.
#[gpui_kit::test]
fn a_colour_that_waits_for_its_file_stands_in_the_list(cx: &mut TestAppContext) {
    let (desk, file, window) = open("valued.bsn", cx);
    write(&file.with_file_name("materials/0000ff.gltf"), "{}").unwrap();
    for (colour, went) in [
        ("#FF8800", "valued.bsn is changed"),
        ("#0000FF", "valued.bsn was not changed"),
    ] {
        write(&desk.path("silent"), "").unwrap();
        type_code(colour, window, cx);
        beside(window, cx);
        act(window, "wrensmith::ShowBackgroundWork", cx);
        wait_words("Changing valued.bsn", cx);
        fs::remove_file(desk.path("silent")).unwrap();
        wait_words(went, cx);
        press(window, "escape", cx);
    }
    wait_words(NOT_SAVED, cx);
}

/// Opens the field with the colour of the shape.
fn open_picker(window: AnyWindowHandle, cx: &mut TestAppContext) {
    let at = look(window, cx, |window| {
        let all = window.elements();
        let is_it = |label: Option<&str>| label.is_some_and(|it| it.starts_with("Colour, #"));
        let field = all.iter().find(|it| is_it(it.label()));
        field.map(|it| it.bounds().center())
    });
    click_at(window, at.flatten().unwrap(), cx);
    wait_id("colour-parts", cx);
}

/// Types the code of a colour for the shape, and nobody presses Enter.
fn type_code(code: &str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    open_picker(window, cx);
    press(window, keys("cmd-a", "ctrl-a"), cx);
    cx.update_window(window, |_, window, cx| window.input(code, cx))
        .unwrap();
    cx.run_until_parked();
}

fn beside(window: AnyWindowHandle, cx: &mut TestAppContext) {
    click_at(window, point(px(3.), px(3.)), cx);
}

const ORANGE: &str = "materials/ff8800.gltf#Material0/std";

#[gpui_kit::test]
fn a_code_without_enter_counts_when_the_picker_closes(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("valued.bsn", cx);
    type_code("#FF8800", window, cx);
    beside(window, cx);
    holds_one_step(&file, INN, ORANGE, window, cx);

    type_code("#2040C0", window, cx);
    press(window, "backspace", cx);
    beside(window, cx);
    wait_words("This has to be the code of a colour", cx);
    assert_eq!(fs::read_to_string(&file).unwrap(), INN);
}

/// The pointer goes over the ready colours on its way, and that is no choice.
#[gpui_kit::test]
fn looking_at_colours_and_escape_change_nothing(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("valued.bsn", cx);
    open_picker(window, cx);
    let at = look(window, cx, |window| {
        window.find("colour-parts").bounds().center()
    });
    let mut person = VisualTestContext::from_window(window, cx);
    person.simulate_mouse_move(at.unwrap(), None, Modifiers::default());
    beside(window, cx);
    for _ in 0..20 {
        step(cx);
    }
    assert!(!words(window, cx).iter().any(|it| it == NOT_SAVED));
    type_code("#FF8800", window, cx);
    press(window, "escape", cx);
    for _ in 0..20 {
        step(cx);
    }
    assert!(!words(window, cx).iter().any(|it| it == NOT_SAVED));
    assert!(!file.with_file_name("materials").exists());
    assert!(words(window, cx).iter().any(|it| it == "Colour, #CBCBCB"));
}

#[gpui_kit::test]
fn a_colour_in_an_open_picker_is_asked_about(cx: &mut TestAppContext) {
    let (desk, file, window) = open("valued.bsn", cx);
    open_picker(window, cx);
    shades::click_named(Role::Tab, "Sliders", window, cx);
    let slider = look(window, cx, |window| {
        let all = window.find_all_by_role(Role::Slider);
        let lightness = all.iter().find(|it| it.label() == Some("Lightness"));
        assert!(!all.iter().any(|it| it.label() == Some("Opacity")));
        lightness.map(|it| it.bounds().center())
    });
    click_at(window, slider.flatten().unwrap(), cx);
    wait_words("● valued.bsn", cx);
    write(&desk.path("silent"), "").unwrap();
    act(window, "wrensmith::CloseProject", cx);
    wait_words(COMING, cx);
    click("save-and-close", cx);
    wait_words(STILL_OPEN, cx);
    fs::remove_file(desk.path("silent")).unwrap();
    save_and_close(cx);
    wait_id("projects", cx);
    assert!(fs::read_to_string(&file).unwrap().contains("materials/"));
}

/// The file of the colour is not there yet when the project closes.
#[gpui_kit::test]
fn closing_and_saving_wait_for_a_colour(cx: &mut TestAppContext) {
    for how in ["wrensmith::CloseProject", "scene::Save"] {
        let (_desk, file, window) = open("valued.bsn", cx);
        type_code("#FF8800", window, cx);
        cx.update_window(window, |_, window, cx| {
            window.press("enter", cx);
            let close = cx.build_action(how, None).unwrap();
            window.dispatch_action(close, cx);
        })
        .unwrap();
        if how == "scene::Save" {
            wait_for_the_disk(ORANGE, cx, |_| {
                fs::read_to_string(&file).unwrap().contains(ORANGE)
            });
            return;
        }
        wait_for_the_disk("the question", cx, |cx| {
            all_words(cx).iter().any(|it| it == "Save and close")
        });
        save_and_close(cx);
        wait_id("projects", cx);
        assert!(fs::read_to_string(&file).unwrap().contains(ORANGE));
        act(wait_id("projects", cx), "wrensmith::CloseWindow", cx);
    }
}

const COMING: &str = "Without saving, the new colour in valued.bsn is lost.";

/// Chooses a colour while the disk gives no answer, and then closes something.
fn close_before_the_colour(how: &str, cx: &mut TestAppContext) -> (Desk, PathBuf, AnyWindowHandle) {
    let (desk, file, window) = open("valued.bsn", cx);
    write(&desk.path("silent"), "").unwrap();
    type_code("#FF8800", window, cx);
    press(window, "enter", cx);
    act(window, how, cx);
    wait_words(COMING, cx);
    (desk, file, window)
}

/// A change that waits for its file knows its scene by the old name.
#[gpui_kit::test]
fn a_rename_waits_for_a_colour(cx: &mut TestAppContext) {
    let (desk, file, window) = open("valued.bsn", cx);
    write(&desk.path("silent"), "").unwrap();
    type_code("#FF8800", window, cx);
    press(window, "enter", cx);
    let list = serde_json::json!({ "tab": "scenes" });
    act_with(window, "panel::Open", list, cx);
    wait_id("scenes", cx);
    manage::focus_the_list(window, cx);
    press(window, "f2", cx);
    wait_id("rename", cx);
    manage::type_text(window, "orange", cx);
    press(window, "enter", cx);
    step(cx);
    assert!(file.exists());
    fs::remove_file(desk.path("silent")).unwrap();
    let new = file.with_file_name("orange.bsn");
    wait_for_the_disk("the new name", cx, |_| new.exists());
    wait_words("● orange.bsn", cx);
    act(window, "scene::Save", cx);
    wait_for_the_disk(ORANGE, cx, |_| {
        fs::read_to_string(&new).unwrap().contains(ORANGE)
    });
}

/// The change is part of what goes to the trash.
#[gpui_kit::test]
fn a_delete_waits_for_a_colour(cx: &mut TestAppContext) {
    let (desk, file, window) = open("valued.bsn", cx);
    fs::create_dir_all(desk.path("trash")).unwrap();
    write(&desk.path("silent"), "").unwrap();
    type_code("#FF8800", window, cx);
    press(window, "enter", cx);
    let list = serde_json::json!({ "tab": "scenes" });
    act_with(window, "panel::Open", list, cx);
    wait_id("scenes", cx);
    manage::focus_the_list(window, cx);
    act(window, "scene::Delete", cx);
    step(cx);
    fs::remove_file(desk.path("silent")).unwrap();
    wait_for_the_question("unsaved-question", window, cx);
    save_and_close(cx);
    let trashed = desk.path("trash/valued.bsn");
    wait_for_the_disk("the file in the trash", cx, |_| trashed.exists());
    assert!(!file.exists());
    assert!(fs::read_to_string(&trashed).unwrap().contains(ORANGE));
}

/// The file comes later than the question waits. Each way out asks the same question.
#[gpui_kit::test]
fn no_way_out_forgets_a_colour_on_a_slow_disk(cx: &mut TestAppContext) {
    for how in [
        "panel::CloseTab",
        "wrensmith::CloseProject",
        "wrensmith::CloseWindow",
        "wrensmith::Quit",
    ] {
        let mut cx = cx.new_app();
        let (desk, file, _) = close_before_the_colour(how, &mut cx);
        click("save-and-close", &mut cx);
        wait_words(STILL_OPEN, &mut cx);
        assert!(!fs::read_to_string(&file).unwrap().contains(ORANGE));
        fs::remove_file(desk.path("silent")).unwrap();
        save_and_close(&mut cx);
        assert!(fs::read_to_string(&file).unwrap().contains(ORANGE));
    }
}

/// A save does not wait for ever, and then the colour comes into the scene as work that is not saved yet.
#[gpui_kit::test]
fn a_save_that_is_done_before_the_colour_leaves_it_unsaved(cx: &mut TestAppContext) {
    let (desk, file, window) = open("valued.bsn", cx);
    write(&desk.path("silent"), "").unwrap();
    type_code("#FF8800", window, cx);
    press(window, "enter", cx);
    act(window, "scene::Save", cx);
    wait_words("valued.bsn is saved", cx);
    assert_eq!(fs::read_to_string(&file).unwrap(), INN);
    fs::remove_file(desk.path("silent")).unwrap();
    wait_words(NOT_SAVED, cx);
    act(window, "scene::Save", cx);
    wait_in_file(ORANGE, &file, cx);
}

/// The colour belongs to another scene, and that one stays open.
#[gpui_kit::test]
fn a_tab_closes_while_a_colour_of_another_scene_waits(cx: &mut TestAppContext) {
    let (desk, file, window) = open("valued.bsn", cx);
    write(&file.with_file_name("other.bsn"), HUT).unwrap();
    go_to("other.bsn", window, cx);
    wait_for("the picture", cx, draws("other.bsn"));
    go_to("valued.bsn", window, cx);
    wait_words("Colour, #", cx);
    write(&desk.path("silent"), "").unwrap();
    type_code("#FF8800", window, cx);
    press(window, "enter", cx);
    go_to("other.bsn", window, cx);
    wait_words("3D view of other.bsn", cx);
    act(window, "panel::CloseTab", cx);
    wait_so("the end of the tab", cx, |cx| {
        let asks = look(window, cx, |it| it.try_find("unsaved-question").is_some());
        assert_eq!(asks, Some(false), "nothing of it gets lost");
        !words(window, cx)
            .iter()
            .any(|it| it == "3D view of other.bsn")
    });
    fs::remove_file(desk.path("silent")).unwrap();
    wait_words(NOT_SAVED, cx);
}

/// The disk never answers, and the person can leave all the same.
#[gpui_kit::test]
fn a_colour_that_never_comes_holds_nobody(cx: &mut TestAppContext) {
    let (desk, file, _) = close_before_the_colour("wrensmith::CloseProject", cx);
    click("close-without-saving", cx);
    wait_id("projects", cx);
    assert_eq!(fs::read_to_string(&file).unwrap(), INN);
    fs::remove_file(desk.path("silent")).unwrap();
}

/// The reason stands in the question, before and after the person wants to save.
#[gpui_kit::test]
fn a_colour_that_fails_while_something_closes_is_said(cx: &mut TestAppContext) {
    const WHY: &str = "Somebody changed the file assets/materials/ff8800.gltf";
    for is_slow in [false, true] {
        let mut cx = cx.new_app();
        let (desk, file, window) = open("valued.bsn", &mut cx);
        write(&file.with_file_name("materials/ff8800.gltf"), "{}").unwrap();
        if is_slow {
            write(&desk.path("silent"), "").unwrap();
        }
        type_code("#FF8800", window, &mut cx);
        cx.update_window(window, |_, window, cx| {
            window.press("enter", cx);
            let close = cx.build_action("wrensmith::CloseProject", None).unwrap();
            window.dispatch_action(close, cx);
        })
        .unwrap();
        if is_slow {
            wait_words(COMING, &mut cx);
            fs::remove_file(desk.path("silent")).unwrap();
            click("save-and-close", &mut cx);
            wait_for_the_disk("the end of the wait", &mut cx, |cx| {
                let says = "Nothing closed, because a change did not work.";
                all_words(cx).iter().any(|it| it == says)
            });
        } else {
            wait_for_the_disk("the question", &mut cx, |cx| {
                all_words(cx).iter().any(|it| it == "Save and close")
            });
        }
        wait_words(WHY, &mut cx);
        wait_words(
            "Choose Cancel to try it again. It is lost when this closes.",
            &mut cx,
        );
        click("stay", &mut cx);
        wait_words("3D view of valued.bsn", &mut cx);
    }
}

#[gpui_kit::test]
fn a_file_that_is_gone_is_said_and_made_again(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("coloured.bsn", cx);
    let gone = "The file assets/materials/ff8800.gltf is not there";
    wait_words(gone, cx);
    let made = file.with_file_name("materials").join("ff8800.gltf");
    type_code("#FF880080", window, cx);
    wait_words("The opacity does not count for a shape.", cx);
    press(window, "escape", cx);
    // The same colour, with Enter and with a click beside.
    for with_enter in [true, false] {
        type_code("#FF8800", window, cx);
        if with_enter {
            press(window, "enter", cx);
        } else {
            beside(window, cx);
        }
        wait_so("the file", cx, |_| made.exists());
        wait_without(gone, cx);
        fs::remove_file(&made).unwrap();
        // The app looks again when the colours open.
        open_picker(window, cx);
        wait_words(gone, cx);
        press(window, "escape", cx);
    }
    write(&made, "{}").unwrap();
    open_picker(window, cx);
    wait_words("Somebody changed the file assets/materials/ff8800.gltf", cx);
    press(window, "escape", cx);
    type_code("#F80", window, cx);
    beside(window, cx);
    wait_words("Wrensmith does not replace it", cx);
    assert!(
        !words(window, cx)
            .iter()
            .any(|it| it.contains("can look different"))
    );
    assert_eq!(fs::read_to_string(&made).unwrap(), "{}");
}

/// Types one colour after another in the open picker.
fn type_colours(window: AnyWindowHandle, cx: &mut TestAppContext) {
    for colour in ["#00FF00", "#0000FF"] {
        press(window, keys("cmd-a", "ctrl-a"), cx);
        cx.update_window(window, |_, window, cx| window.input(colour, cx))
            .unwrap();
        step(cx);
    }
}

/// The picker is still open, so the scene follows the colours in it.
#[gpui_kit::test]
fn a_colour_changes_the_scene_while_its_picker_is_open(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("valued.bsn", cx);
    for ends in ["beside", "escape", "save", "save and escape"] {
        click("value-paint", cx);
        wait_id("colour-parts", cx);
        type_colours(window, cx);
        wait_words(NOT_SAVED, cx);
        match ends {
            "beside" => {
                beside(window, cx);
                holds_one_step(&file, INN, "blue: 1.0", window, cx);
            }
            "escape" => {
                press(window, "escape", cx);
                wait_without(NOT_SAVED, cx);
                assert!(words(window, cx).iter().any(|it| it == "Paint, #FF0000"));
            }
            "save and escape" => {
                assert!(save(&file, window, cx).contains("blue: 1.0"));
                press(window, "escape", cx);
                wait_words(NOT_SAVED, cx);
                assert!(words(window, cx).iter().any(|it| it == "Paint, #FF0000"));
                assert_eq!(save(&file, window, cx), INN);
            }
            _ => {
                assert!(save(&file, window, cx).contains("blue: 1.0"));
                beside(window, cx);
                click("bar-undo", cx);
                wait_words(NOT_SAVED, cx);
                assert_eq!(save(&file, window, cx), INN, "one step");
            }
        }
    }
}
