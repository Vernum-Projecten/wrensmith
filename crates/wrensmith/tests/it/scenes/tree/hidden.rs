// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a person hides or locks while they work.

use super::*;

/// Returns how many rows say that they are hidden and that they are locked.
fn marks(window: &Window) -> [usize; 2] {
    let buttons = window.find_all_by_role(Role::Button);
    let count = |says: &str| {
        let says = |label: &str| label.contains(says);
        let said = buttons.iter().filter_map(|button| button.label());
        said.filter(|label| says(label)).count()
    };
    [count(" is hidden here"), count(" is locked")]
}

/// Clicks on the first mark that says this.
fn click_mark(says: &str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    let at = look(window, cx, |window| {
        let buttons = window.find_all_by_role(Role::Button);
        let mut marks = buttons.iter().filter(|button| {
            let label = button.label();
            label.is_some_and(|label| label.contains(says))
        });
        marks.next().map(|mark| mark.bounds().center())
    });
    click_at(window, at.flatten().unwrap(), cx);
}

#[gpui_kit::test]
fn what_is_hidden_or_locked_is_so_again_after_a_restart(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["other.bsn"]);
    let file = folder.join("assets/island.bsn");
    write(&file, TEXT).unwrap();
    start(&desk, cx);
    let window = open_with_the_tree(&folder, cx);
    activate(window, cx);
    choose("island.bsn", window, cx);
    wait_for_things(cx);
    click_row("House", Modifiers::default(), window, cx);
    press(window, "h", cx);
    wait_for("one that is hidden", cx, |window| marks(window) == [1, 0]);
    press(window, "right", cx);
    // What is inside is hidden along with it, and the eye stays where a click shows it all again.
    let says = |window: &Window, says: &str| {
        let rows = window.find_all_by_role(Role::TreeItem);
        rows.iter().any(|row| row.label() == Some(says))
    };
    wait_for("what is in it", cx, |window| says(window, "Window, hidden"));
    click_row("Sun", Modifiers::default(), window, cx);
    press(window, "l", cx);
    wait_for("one that is locked", cx, |window| marks(window) == [1, 1]);
    click_mark("House is hidden here", window, cx);
    wait_for("nothing that is hidden", cx, |window| {
        marks(window) == [0, 1] && says(window, "Window")
    });
    // The name of the other one still fits after an edit before it.
    click_row("Window", Modifiers::default(), window, cx);
    press(window, "h", cx);
    wait_for("the other one", cx, |window| marks(window) == [1, 1]);
    click_row("Door", Modifiers::default(), window, cx);
    press(window, "delete", cx);
    wait_for("the edit", cx, |window| !rows(window).contains("Door"));
    press(window, keys("cmd-s", "ctrl-s"), cx);
    wait_so("the file", cx, |_| {
        !fs::read_to_string(&file).unwrap().contains("Door")
    });
    wait_so("the list", cx, |_| {
        closed_scenes(&desk).contains("[[0, \"House\", 0, \"Window\"]]")
    });
    // The engine can still be on its start.
    wait_so("the engine hears it", cx, |_| {
        desk.path("programs/inputs").exists()
    });
    cx.quit();

    fs::remove_file(desk.path("programs/inputs")).unwrap();
    let cx = &mut cx.new_app();
    start(&desk, cx);
    open_folder(&folder, cx);
    // The tab of the scene comes back too.
    let window = wait_id("view", cx);
    wait_for("the picture", cx, draws("island.bsn"));
    // The engine hears it before it gets the scene, so nobody sees for a moment what is hidden.
    let hears = || {
        let all = inputs(&desk).into_iter();
        let all = all.filter(|line| line.contains("island.bsn") && line.contains("hidden: [Th"));
        all.map(|line| line.ends_with("is shown: false"))
            .collect::<Vec<_>>()
    };
    wait_for("the marks", cx, |window| marks(window) == [0, 1]);
    assert_eq!(hears(), [true]);
    let list = serde_json::json!({ "tab": "scenes" });
    activate(window, cx);
    go_to("island.bsn", window, cx);
    act(window, "panel::CloseTab", cx);
    wait_for("no tab", cx, |window| {
        let tabs = window.find_all_by_role(Role::Tab);
        !tabs.iter().any(|tab| tab.label() == Some("island.bsn"))
    });
    act_with(window, "panel::Open", list.clone(), cx);
    choose("other.bsn", window, cx);
    wait_for("the other picture", cx, draws("other.bsn"));
    act_with(window, "panel::Open", list, cx);
    choose("island.bsn", window, cx);
    wait_for("the picture", cx, draws("island.bsn"));
    wait_for("the marks", cx, |window| marks(window) == [0, 1]);
    wait_so("the engine hears it again", cx, |_| hears().len() == 2);
    assert_eq!(hears(), [true, true]);
}

#[gpui_kit::test]
fn what_is_hidden_stays_so_when_the_scene_gets_another_name(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&[]);
    write(&folder.join("assets/island.bsn"), TEXT).unwrap();
    start(&desk, cx);
    let window = open_with_the_tree(&folder, cx);
    activate(window, cx);
    choose("island.bsn", window, cx);
    wait_for("the tree", cx, |window| !rows(window).is_empty());
    click_row("House", Modifiers::default(), window, cx);
    press(window, "h", cx);
    wait_for("one that is hidden", cx, |window| marks(window) == [1, 0]);
    wait_so("the list", cx, |_| closed_scenes(&desk).contains("House"));
    let list = serde_json::json!({ "tab": "scenes" });
    act_with(window, "panel::Open", list, cx);
    wait_id("scenes", cx);
    manage::focus_the_list(window, cx);
    press(window, "f2", cx);
    wait_id("rename", cx);
    manage::type_text(window, "beach", cx);
    press(window, "enter", cx);
    let beach = folder.join("assets/beach.bsn");
    wait_for_the_disk("the file", cx, |_| beach.exists());
    wait_words("3D view of beach.bsn", cx);
    act_with(
        window,
        "panel::Open",
        serde_json::json!({ "tab": "scene" }),
        cx,
    );
    wait_for("the mark", cx, |window| marks(window) == [1, 0]);
    wait_so("the list", cx, |_| {
        let kept = closed_scenes(&desk);
        kept.contains("beach.bsn") && !kept.contains("island.bsn")
    });
    // The 3D view hides it under the new name too.
    wait_so("the engine hears it", cx, |_| {
        let mut all = inputs(&desk).into_iter();
        all.any(|line| line.contains("beach.bsn") && line.contains("hidden: [Th"))
    });
}

/// Nobody changes in the 3D view what they do not see there.
#[gpui_kit::test]
fn the_view_leaves_alone_what_is_hidden(cx: &mut TestAppContext) {
    let (_desk, window) = open(TEXT, cx);
    click("view", cx);
    wait_rows("island.bsn *House Sun PointLight", cx);
    press(window, "h", cx);
    wait_rows("island.bsn *House, hidden Sun PointLight", cx);
    // Copying changes nothing. A copy beside it would be in what nobody sees, when it is inside something hidden.
    press(window, keys("cmd-c", "ctrl-c"), cx);
    wait_so("the copy", cx, |cx| cx.read_from_clipboard().is_some());
    for key in [
        "delete",
        keys("cmd-d", "ctrl-d"),
        keys("cmd-x", "ctrl-x"),
        keys("cmd-v", "ctrl-v"),
    ] {
        press(window, key, cx);
        wait_words(
            "Something that is selected is hidden here. Show it first.",
            cx,
        );
        press(window, "escape", cx);
    }
    wait_rows("island.bsn *House, hidden Sun PointLight", cx);
    // In the tree a person sees what goes.
    click_row("House, hidden", Modifiers::default(), window, cx);
    press(window, "l", cx);
    wait_rows("island.bsn *House, hidden and locked Sun PointLight", cx);
    press(window, "delete", cx);
    wait_rows("island.bsn *Sun PointLight", cx);
    // It comes back as it was.
    undo(window, cx);
    wait_rows("island.bsn *House, hidden and locked Sun PointLight", cx);
}

/// The view answers only after the key. What counts is the thing that the click chose, and not the one before it.
#[gpui_kit::test]
fn a_key_right_behind_a_click_asks_whether_that_thing_is_hidden(cx: &mut TestAppContext) {
    const SAYS: &str = "Something that is selected is hidden here. Show it first.";
    let (_desk, window) = open_as("island-lazy.bsn", TEXT, cx);
    click_row("Sun", Modifiers::default(), window, cx);
    press(window, "h", cx);
    wait_rows("island-lazy.bsn House *Sun, hidden PointLight", cx);
    click("view", cx);
    press(window, "delete", cx);
    wait_rows("island-lazy.bsn Sun, hidden PointLight", cx);
    undo(window, cx);
    wait_rows("island-lazy.bsn *House Sun, hidden PointLight", cx);

    // Hide is for what the click chose too. Undo behind a key that did nothing changes no older work.
    click_row("PointLight", Modifiers::default(), window, cx);
    press(window, "delete", cx);
    wait_rows("island-lazy.bsn House *Sun, hidden", cx);
    click("view", cx);
    press(window, "h", cx);
    wait_rows("island-lazy.bsn *House, hidden Sun, hidden", cx);
    click_row("Sun, hidden", Modifiers::default(), window, cx);
    // Undo behind the answer would be a key of its own, for the step before.
    click_with_keys(&["delete", keys("cmd-z", "ctrl-z")], window, cx);
    wait_words(SAYS, cx);
    wait_rows("island-lazy.bsn *House, hidden Sun, hidden", cx);
}

/// A person who hid the door to look inside still wants to work on the house.
#[gpui_kit::test]
fn what_is_hidden_inside_goes_with_a_thing_and_a_message_says_it(cx: &mut TestAppContext) {
    let (_desk, window) = open(TEXT, cx);
    click_row("House", Modifiers::default(), window, cx);
    press(window, "right", cx);
    wait_rows("island.bsn *House Door Window Sun PointLight", cx);
    click_row("Door", Modifiers::default(), window, cx);
    press(window, "h", cx);
    wait_rows("island.bsn House *Door, hidden Window Sun PointLight", cx);
    click("view", cx);
    wait_rows("island.bsn *House Door, hidden Window Sun PointLight", cx);
    press(window, "delete", cx);
    wait_words("Something hidden was in it and is gone too.", cx);
    wait_rows("island.bsn Sun PointLight", cx);
    click("undo-gone", cx);
    wait_rows("island.bsn *House Door, hidden Window Sun PointLight", cx);
    wait_for("no message", cx, |window| {
        window.find_all("undo-gone").is_empty()
    });
    // The same with the key in the tree, where the row can be closed.
    click_row("House", Modifiers::default(), window, cx);
    press(window, "delete", cx);
    wait_rows("island.bsn *Sun PointLight", cx);
    wait_id("undo-gone", cx);
}

/// The desk closes with every scene, and counts its things anew when the person trusts the project again.
#[gpui_kit::test]
fn the_same_thing_is_hidden_after_the_trust_ended_and_came_back(cx: &mut TestAppContext) {
    let (desk, window) = open(TEXT, cx);
    let folder = desk.games().join("herd");
    click_row("House", Modifiers::default(), window, cx);
    press(window, "delete", cx);
    wait_rows("island.bsn *Sun PointLight", cx);
    press(window, keys("cmd-s", "ctrl-s"), cx);
    wait_so("the file", cx, |_| {
        let text = fs::read_to_string(folder.join("assets/island.bsn"));
        !text.unwrap().contains("House")
    });
    click_row("PointLight", Modifiers::default(), window, cx);
    press(window, "h", cx);
    wait_rows("island.bsn Sun *PointLight, hidden", cx);
    wait_so("the list", cx, |_| {
        closed_scenes(&desk).contains("PointLight")
    });
    act(window, "wrensmith::StopTrusting", cx);
    click("decide", cx);
    click("trust", cx);
    wait_rows("island.bsn Sun PointLight, hidden", cx);
}

#[gpui_kit::test]
fn the_arrows_leave_alone_what_is_locked(cx: &mut TestAppContext) {
    let (_desk, window) = open(TEXT, cx);
    click("view", cx);
    let can_undo = |cx: &mut TestAppContext| {
        let dead = unhandled(window, cx).unwrap();
        !dead.contains(&"Undo".to_owned())
    };
    press(window, "w", cx);
    press(window, "l", cx);
    wait_rows("island.bsn *House, locked Sun PointLight", cx);
    let locked = "Something that is selected is locked here. Unlock it first.";
    press(window, "right", cx);
    wait_words(locked, cx);
    assert!(!can_undo(cx), "nothing moved");
    press(window, "escape", cx);
    act(window, "palette::OpenPalette", cx);
    type_text("axis", window, cx);
    wait_words(locked, cx);
    // The first one empties the field.
    press(window, "escape", cx);
    press(window, "escape", cx);
    press(window, "l", cx);
    wait_rows("island.bsn *House Sun PointLight", cx);
    press(window, "right", cx);
    wait_so("the step", cx, can_undo);
}

/// The lock is for clicks in the view, and the tree still puts things in there.
#[gpui_kit::test]
fn a_locked_thing_still_takes_others_in(cx: &mut TestAppContext) {
    let (_desk, window) = open_as("holder.bsn", TEXT, cx);
    click_row("House", Modifiers::default(), window, cx);
    press(window, "l", cx);
    wait_rows("holder.bsn *House, locked Sun PointLight", cx);
    carry("Sun", ("House, locked", 0.5), window, cx);
    wait_words("Other things in it can stand elsewhere now.", cx);
    undo(window, cx);
    wait_rows(
        "holder.bsn House, locked Door, locked Window, locked *Sun PointLight",
        cx,
    );
}

#[gpui_kit::test]
fn an_empty_view_says_that_everything_is_hidden(cx: &mut TestAppContext) {
    let (desk, window) = open("#House\n--\n#Sun\n", cx);
    click_row("House", Modifiers::default(), window, cx);
    click_row("Sun", more(), window, cx);
    let place = |cx: &mut TestAppContext| look(window, cx, |window| window.find("view").bounds());
    let before = place(cx).unwrap();
    press(window, "h", cx);
    wait_words(
        "Everything in this scene is hidden here. Players still see it.",
        cx,
    );
    assert_eq!(place(cx).unwrap(), before, "the line moves nothing");
    // The one about the file comes first, because two lines would cover a small view.
    let file = desk.games().join("herd/assets/island.bsn");
    let text = fs::read(&file).unwrap();
    fs::remove_file(&file).unwrap();
    wait_id("file-gone", cx);
    let lines = look(window, cx, |window| window.find_all("all-hidden").len());
    assert_eq!(lines, Some(0));
    fs::write(&file, text).unwrap();
    click("show-all", cx);
    wait_rows("island.bsn *House *Sun", cx);
    wait_for("no line", cx, |window| {
        window.find_all("show-all").is_empty()
    });
}
