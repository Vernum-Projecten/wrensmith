// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Keys that come before the view said what a click chose.

use super::*;

/// The engine answers the choice of the tree only after the click, and the click counts.
#[gpui_kit::test]
fn a_click_in_the_view_counts_after_a_choice_in_the_tree(cx: &mut TestAppContext) {
    let (_desk, window) = open_as("island-gap.bsn", TEXT, cx);
    click_row("Sun", Modifiers::default(), window, cx);
    click("view", cx);
    wait_rows("island-gap.bsn *House Sun PointLight", cx);
}

#[gpui_kit::test]
fn a_key_right_after_a_click_is_for_what_the_click_chose(cx: &mut TestAppContext) {
    let (_desk, window) = open_as("island-lazy.bsn", TEXT, cx);
    // Nothing is chosen before.
    click("view", cx);
    press(window, keys("cmd-d", "ctrl-d"), cx);
    wait_rows("island-lazy.bsn House *House2 Sun PointLight", cx);
    undo(window, cx);
    wait_rows("island-lazy.bsn House Sun PointLight", cx);

    quick("delete", window, cx);
    wait_rows("island-lazy.bsn Sun PointLight", cx);
    undo(window, cx);
    wait_rows("island-lazy.bsn *House Sun PointLight", cx);

    quick(keys("cmd-d", "ctrl-d"), window, cx);
    wait_rows("island-lazy.bsn House *House2 Sun PointLight", cx);
    undo(window, cx);
    wait_rows("island-lazy.bsn House Sun PointLight", cx);

    quick(keys("cmd-c", "ctrl-c"), window, cx);
    wait_so("the copy", cx, |cx| cx.read_from_clipboard().is_some());
    quick(keys("cmd-v", "ctrl-v"), window, cx);
    wait_rows("island-lazy.bsn House *House2 Sun PointLight", cx);
    undo(window, cx);
    wait_rows("island-lazy.bsn House Sun PointLight", cx);
    quick(keys("cmd-x", "ctrl-x"), window, cx);
    wait_rows("island-lazy.bsn Sun PointLight", cx);
    undo(window, cx);
    wait_rows("island-lazy.bsn *House Sun PointLight", cx);

    // Undo comes behind what waits for the click. This copy leaves nothing to do again.
    quick(keys("cmd-d", "ctrl-d"), window, cx);
    wait_rows("island-lazy.bsn House *House2 Sun PointLight", cx);
    quick("delete", window, cx);
    undo(window, cx);
    wait_for_a_quick_key("the step to do again", window, cx, can_redo);
    let now = look(window, cx, rows).unwrap().replace('*', "");
    assert_eq!(now, "island-lazy.bsn House House2 Sun PointLight");
}

#[gpui_kit::test]
fn an_arrow_right_after_a_click_moves_what_the_click_chose(cx: &mut TestAppContext) {
    let (_desk, file, window) = open_with_its_file("island-lazy.bsn", TEXT, cx);
    click("view", cx);
    press(window, "w", cx);
    wait_for("move", cx, super::tools::is_chosen("move"));
    quick("right", window, cx);
    wait_for("the step", cx, can_undo);
    press(window, keys("cmd-s", "ctrl-s"), cx);
    wait_so("the file", cx, |_| {
        fs::read_to_string(&file).unwrap().contains("translation")
    });
    let text = fs::read_to_string(&file).unwrap();
    let (house, sun) = text.split_once("#Sun").unwrap();
    assert!(house.contains("translation"), "{text}");
    assert!(!sun.contains("translation"), "{text}");
}

/// What was pressed behind the key that did nothing does nothing either, but a save always saves.
#[gpui_kit::test]
fn nothing_goes_when_the_view_does_not_say_what_a_click_chose(cx: &mut TestAppContext) {
    let (_desk, file, window) = open_with_its_file("island-numb.bsn", TEXT, cx);
    click_row("Sun", Modifiers::default(), window, cx);
    press(window, keys("cmd-d", "ctrl-d"), cx);
    wait_rows("island-numb.bsn House Sun *Sun2 PointLight", cx);
    click("view", cx);
    press(window, "delete", cx);
    undo(window, cx);
    press(window, keys("cmd-s", "ctrl-s"), cx);
    wait_words("The 3D view was too busy to say what you clicked on", cx);
    wait_so("the save", cx, |_| {
        fs::read_to_string(&file).unwrap().contains("#Sun2")
    });
    let now = look(window, cx, rows).unwrap().replace('*', "");
    assert_eq!(now, "island-numb.bsn House Sun Sun2 PointLight");
}

/// A key waits for the click, and the scene closes meanwhile. Nothing closes before the person knows how it went.
#[gpui_kit::test]
fn closing_takes_along_what_waits_for_a_click(cx: &mut TestAppContext) {
    let (_desk, file, window) = open_with_its_file("island-lazy.bsn", TEXT, cx);
    click("view", cx);
    press(window, keys("cmd-d", "ctrl-d"), cx);
    act(window, "panel::CloseTab", cx);
    save_and_close(cx);
    assert!(fs::read_to_string(&file).unwrap().contains("#House2"));

    let mut cx = cx.new_app();
    let (_desk, _, window) = open_with_its_file("island-numb.bsn", TEXT, &mut cx);
    click("view", &mut cx);
    press(window, "delete", &mut cx);
    act(window, "panel::CloseTab", &mut cx);
    wait_id("unsaved-question", &mut cx);
    wait_for_the_reason(window, &mut cx);
    wait_words("3D view of island-numb.bsn", &mut cx);
}

/// The view has as long for the click as the question waits, so either can be first.
fn wait_for_the_reason(window: AnyWindowHandle, cx: &mut TestAppContext) {
    wait_so("the reason in the question", cx, |cx| {
        let (is_said, can_save) = look(window, cx, |it| {
            let save = it.try_find("save-and-close");
            (
                !it.find_all(("no-value", 0_usize)).is_empty(),
                save.is_some_and(|it| it.disabled() != Some(true)),
            )
        })
        .unwrap();
        if !is_said && can_save {
            click("save-and-close", cx);
        }
        is_said
    });
}

/// A copy changes nothing, but what stands behind it does, and goes with it.
#[gpui_kit::test]
fn closing_says_that_a_change_behind_a_copy_is_lost(cx: &mut TestAppContext) {
    let (_desk, _, window) = open_with_its_file("island-numb.bsn", TEXT, cx);
    click("view", cx);
    press(window, keys("cmd-c", "ctrl-c"), cx);
    press(window, "delete", cx);
    act(window, "panel::CloseTab", cx);
    wait_id("unsaved-question", cx);
    wait_for_the_reason(window, cx);
    wait_words("3D view of island-numb.bsn", cx);
}

/// The save shows that nothing waits any more.
#[gpui_kit::test]
fn a_key_long_after_an_unclear_click_takes_nothing_else(cx: &mut TestAppContext) {
    let (_desk, file, window) = open_with_its_file("island-lazy-numb.bsn", TEXT, cx);
    click_row("Sun", Modifiers::default(), window, cx);
    press(window, keys("cmd-d", "ctrl-d"), cx);
    wait_rows("island-lazy-numb.bsn House Sun *Sun2 PointLight", cx);
    click("view", cx);
    press(window, keys("cmd-s", "ctrl-s"), cx);
    wait_so("the save", cx, |_| {
        fs::read_to_string(&file).unwrap().contains("#Sun2")
    });
    press(window, "delete", cx);
    wait_words("The 3D view was too busy to say what you clicked on", cx);
    wait_rows("island-lazy-numb.bsn House Sun *Sun2 PointLight", cx);
    // A new choice counts again, also of the row that is blue already.
    click_row("Sun2", Modifiers::default(), window, cx);
    press(window, "delete", cx);
    wait_rows("island-lazy-numb.bsn House Sun *PointLight", cx);
}

/// The picture is an old one or not there, so nobody knows what is below the pointer.
#[gpui_kit::test]
fn a_click_on_a_dim_view_chooses_nothing_and_delete_says_so(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["other.bsn"]);
    write(&folder.join("assets/island-waits.bsn"), TEXT).unwrap();
    start(&desk, cx);
    let window = open_with_the_tree(&folder, cx);
    activate(window, cx);
    choose("island-waits.bsn", window, cx);
    wait_rows("island-waits.bsn House Sun PointLight", cx);
    click_row("Sun", Modifiers::default(), window, cx);
    wait_rows("island-waits.bsn House *Sun PointLight", cx);
    click("view", cx);
    press(window, "delete", cx);
    wait_words("The 3D view was too busy to say what you clicked on", cx);
    wait_rows("island-waits.bsn House *Sun PointLight", cx);
}

/// All of these wait for the click, and go together.
#[gpui_kit::test]
fn quick_keys_each_count_for_what_the_one_before_left(cx: &mut TestAppContext) {
    let (_desk, window) = open_as("island-lazy.bsn", TEXT, cx);
    click("view", cx);
    press(window, keys("cmd-d", "ctrl-d"), cx);
    press(window, keys("cmd-d", "ctrl-d"), cx);
    press(window, "delete", cx);
    press(window, "delete", cx);
    undo(window, cx);
    wait_rows_for_a_quick_key(
        "island-lazy.bsn House House2 *House3 Sun PointLight",
        window,
        cx,
    );
    click("view", cx);
    press(window, keys("cmd-x", "ctrl-x"), cx);
    press(window, keys("cmd-v", "ctrl-v"), cx);
    press(window, keys("cmd-d", "ctrl-d"), cx);
    press(window, "delete", cx);
    wait_rows_for_a_quick_key(
        "island-lazy.bsn House2 House3 Sun PointLight House",
        window,
        cx,
    );
}

/// The step makes the desk slower than the view, so the copy comes after the answer about the click.
#[gpui_kit::test]
fn a_click_counts_more_than_a_copy_from_before_it(cx: &mut TestAppContext) {
    let (_desk, window) = open_as("island-lazy-behind.bsn", TEXT, cx);
    step_and_copy(window, cx);
    click("view", cx);
    press(window, "delete", cx);
    wait_for_a_quick_key("the copy alone", window, cx, |window| {
        rows(window).replace('*', "") == "island-lazy-behind.bsn House2 Sun PointLight"
    });
}

/// Chooses the house, moves it with a key and makes a copy.
fn step_and_copy(window: AnyWindowHandle, cx: &mut TestAppContext) {
    click("view", cx);
    press(window, keys("cmd-c", "ctrl-c"), cx);
    wait_so("the answer about the click", cx, |cx| {
        cx.read_from_clipboard().is_some()
    });
    press(window, "w", cx);
    wait_for("move", cx, super::tools::is_chosen("move"));
    press(window, "right", cx);
    press(window, keys("cmd-d", "ctrl-d"), cx);
}

/// The desk waits ten seconds for the step, and Delete would take the original meanwhile.
#[gpui_kit::test]
fn delete_behind_a_copy_that_takes_too_long_says_so(cx: &mut TestAppContext) {
    let (_desk, window) = open_as("island-stuck.bsn", TEXT, cx);
    step_and_copy(window, cx);
    press(window, keys("cmd-v", "ctrl-v"), cx);
    press(window, "delete", cx);
    wait_words("The scene did not take it. Try again.", cx);
    let now = look(window, cx, rows).unwrap();
    assert!(now.contains("House"), "{now}");
}

/// The view says nothing about the group for ten seconds, and every key in that time is refused.
#[gpui_kit::test]
fn each_key_behind_a_group_that_takes_too_long_says_so(cx: &mut TestAppContext) {
    let (_desk, window) = open_as("island-stuck.bsn", TEXT, cx);
    click_row("Sun", Modifiers::default(), window, cx);
    press(window, keys("cmd-g", "ctrl-g"), cx);
    for _ in 0..2 {
        press(window, "delete", cx);
        wait_words("The scene did not take it. Try again.", cx);
        press(window, "escape", cx);
    }
    wait_rows("island-stuck.bsn House *Sun PointLight", cx);
}

/// The group comes after all, and the person still has to hear that their Delete did nothing.
#[gpui_kit::test]
fn the_word_about_a_refused_key_stays_when_the_answer_comes(cx: &mut TestAppContext) {
    let (_desk, window) = open_as("island-stuck.bsn", TEXT, cx);
    click_row("Sun", Modifiers::default(), window, cx);
    press(window, keys("cmd-g", "ctrl-g"), cx);
    press(window, "delete", cx);
    wait_words("The scene did not take it. Try again.", cx);
    click("view", cx);
    wait_for("the group", cx, |window| rows(window).contains("Group"));
    wait_for("the step", cx, can_undo);
    let words = all_words(cx);
    let says = |it: &String| it.contains("The scene did not take it. Try again.");
    assert!(words.iter().any(says), "{words:?}");
}

#[gpui_kit::test]
fn undo_behind_cut_takes_only_the_cut_back(cx: &mut TestAppContext) {
    let (_desk, window) = open_as("island-lazy.bsn", TEXT, cx);
    click_row("Sun", Modifiers::default(), window, cx);
    press(window, keys("cmd-d", "ctrl-d"), cx);
    wait_rows("island-lazy.bsn House Sun *Sun2 PointLight", cx);
    undo(window, cx);
    wait_for("no copy", cx, |window| !rows(window).contains("Sun2"));
    press(window, keys("cmd-shift-z", "ctrl-shift-z"), cx);
    wait_for("the copy", cx, |window| rows(window).contains("Sun2"));
    click("view", cx);
    press(window, keys("cmd-x", "ctrl-x"), cx);
    undo(window, cx);
    wait_for_a_quick_key("the step to do again", window, cx, can_redo);
    let now = |cx: &mut TestAppContext| look(window, cx, rows).unwrap().replace('*', "");
    assert_eq!(now(cx), "island-lazy.bsn House Sun Sun2 PointLight");
    undo(window, cx);
    wait_for("no copy", cx, |window| !rows(window).contains("Sun2"));
    press(window, keys("cmd-shift-z", "ctrl-shift-z"), cx);
    wait_for("the copy", cx, |window| rows(window).contains("Sun2"));
}

#[gpui_kit::test]
fn paste_right_behind_copy_has_the_new_text(cx: &mut TestAppContext) {
    let (_desk, window) = open_as("island-lazy.bsn", TEXT, cx);
    click_row("Sun", Modifiers::default(), window, cx);
    press(window, keys("cmd-c", "ctrl-c"), cx);
    wait_so("the sun", cx, |cx| cx.read_from_clipboard().is_some());
    click("view", cx);
    press(window, keys("cmd-c", "ctrl-c"), cx);
    press(window, keys("cmd-v", "ctrl-v"), cx);
    wait_rows_for_a_quick_key("island-lazy.bsn House *House2 Sun PointLight", window, cx);
}

/// The person does not wait for the key before they go to another tab.
#[gpui_kit::test]
fn a_key_works_in_its_scene_also_when_another_tab_comes(cx: &mut TestAppContext) {
    let (_desk, window) = open_as("island-lazy.bsn", TEXT, cx);
    quick("delete", window, cx);
    go_to("other.bsn", window, cx);
    wait_rows("other.bsn Hut", cx);
    go_to("island-lazy.bsn", window, cx);
    wait_rows("island-lazy.bsn Sun PointLight", cx);
}

#[gpui_kit::test]
fn closing_asks_about_a_key_that_waits_for_a_click(cx: &mut TestAppContext) {
    let (_desk, window) = open_as("island-lazy.bsn", TEXT, cx);
    quick("delete", window, cx);
    act(window, "panel::CloseTab", cx);
    wait_id("unsaved-question", cx);
}

#[gpui_kit::test]
fn undo_is_heard_behind_the_very_first_edit(cx: &mut TestAppContext) {
    let (_desk, window) = open_as("island-lazy.bsn", TEXT, cx);
    click("view", cx);
    press(window, keys("cmd-d", "ctrl-d"), cx);
    undo(window, cx);
    wait_for_a_quick_key("the step to do again", window, cx, can_redo);
    wait_for("no copy", cx, |window| !rows(window).contains("House2"));
}

#[gpui_kit::test]
fn a_row_chosen_right_behind_a_click_counts(cx: &mut TestAppContext) {
    let (_desk, window) = open_as("island-lazy.bsn", TEXT, cx);
    click("view", cx);
    click_row("Sun", Modifiers::default(), window, cx);
    press(window, "delete", cx);
    wait_rows("island-lazy.bsn House *PointLight", cx);
}

/// The news about the click can overtake the answer to the choice that the app made itself before.
#[gpui_kit::test]
fn a_click_counts_after_a_choice_that_the_app_made(cx: &mut TestAppContext) {
    let (_desk, window) = open_as("island-hush.bsn", TEXT, cx);
    click("view", cx);
    wait_rows("island-hush.bsn *House Sun PointLight", cx);
    press(window, keys("cmd-d", "ctrl-d"), cx);
    wait_rows("island-hush.bsn House *House2 Sun PointLight", cx);
    undo(window, cx);
    wait_rows("island-hush.bsn House Sun PointLight", cx);
    click("view", cx);
    wait_rows("island-hush.bsn *House Sun PointLight", cx);
}

/// The letters in the tree are commands, so a name that somebody types there goes nowhere.
#[gpui_kit::test]
fn letters_in_the_tree_go_to_no_name(cx: &mut TestAppContext) {
    let (_desk, window) = open("#Sun\n--\n#chair\n--\n#lamp\n", cx);
    click_row("Sun", Modifiers::default(), window, cx);
    wait_rows("island.bsn *Sun chair lamp", cx);
    for (word, after) in [
        ("chair", "island.bsn *Sun, hidden chair lamp"),
        ("lamp", "island.bsn *Sun, hidden and locked chair lamp"),
    ] {
        for letter in word.chars() {
            press(window, &letter.to_string(), cx);
        }
        // H and L are for the Sun, and the other letters do nothing.
        wait_rows(after, cx);
    }
    press(window, "h", cx);
    wait_rows("island.bsn *Sun, locked chair lamp", cx);
}
