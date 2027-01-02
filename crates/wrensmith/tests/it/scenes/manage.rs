// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! New scenes, other names, copies, and the trash.

use super::kept::wait_without;
use super::*;

const OPENS_SHED: &str = "fn main() { commands.queue_spawn_scene(bsn! { :\"shed.bsn\" }); }";

fn file(folder: &Path, name: &str) -> PathBuf {
    folder.join("assets").join(name)
}

pub(super) fn type_text(window: AnyWindowHandle, text: &str, cx: &mut TestAppContext) {
    VisualTestContext::from_window(window, cx).simulate_input(text);
    step(cx);
}

pub(super) fn focus_the_list(window: AnyWindowHandle, cx: &mut TestAppContext) {
    // The assets can show a scene before the list has it.
    wait_so("a scene in the list", cx, |cx| {
        let rows = look(window, cx, |window| window.find_all_by_role(Role::ListItem));
        rows.is_some_and(|rows| !rows.is_empty())
    });
    let search = look(window, cx, |window| {
        let fields = window.find_all_by_role(Role::TextInput);
        fields.first().map(|field| field.bounds().center())
    });
    click_at(window, search.flatten().unwrap(), cx);
}

fn type_name(window: AnyWindowHandle, name: &str, cx: &mut TestAppContext) {
    wait_for_the_question("scene-form", window, cx);
    press(window, keys("cmd-a", "ctrl-a"), cx);
    type_text(window, name, cx);
}

#[gpui_kit::test]
fn a_new_scene_opens_and_never_goes_over_a_file(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["levels/one.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    wait_words("one.bsn", cx);
    click("new-scene", cx);
    type_name(window, "One", cx);
    wait_words("There is a scene with this name already.", cx);
    press(window, "enter", cx);
    type_name(window, "two", cx);
    wait_words("assets/levels/two.bsn", cx);
    press(window, "enter", cx);
    wait_words("3D view of two.bsn", cx);
    let text = fs::read_to_string(file(&folder, "levels/two.bsn")).unwrap();
    assert!(text.contains("#Ground") && text.contains("Camera3d"));
    assert!(file(&folder, "models/shapes.gltf").exists());
    // The same from the keyboard.
    press(window, keys("cmd-n", "ctrl-n"), cx);
    wait_id("scene-form", cx);
    press(window, "escape", cx);
}

#[gpui_kit::test]
fn a_scene_with_another_name_keeps_its_work_and_its_tab(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["hut.bsn"]);
    fs::write(file(&folder, "village.bsn"), ":\"hut.bsn\" #One").unwrap();
    write(
        &folder.join("src/levels.rs"),
        "const HUT: &str = \"hut.bsn\";",
    )
    .unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("hut.bsn", window, cx);
    wait_for("the picture", cx, draws("hut.bsn"));
    press(window, keys("cmd-shift-a", "ctrl-shift-a"), cx);
    wait_id("add", cx);
    press(window, "enter", cx);
    wait_words("hut.bsn, Not saved yet", cx);
    focus_the_list(window, cx);
    press(window, "f2", cx);
    wait_id("rename", cx);
    type_text(window, "house", cx);
    press(window, "enter", cx);
    wait_for_the_question("rename-question", window, cx);
    wait_words("in the scenes that use it too: village.bsn", cx);
    wait_words("Your code has the old name, in src/levels.rs.", cx);
    press(window, "enter", cx);
    wait_words("house.bsn, Not saved yet", cx);
    wait_words("● house.bsn", cx);
    wait_without("● hut.bsn", cx);
    assert!(!file(&folder, "hut.bsn").exists());
    wait_so("the scene that uses it", cx, |_| {
        fs::read_to_string(file(&folder, "village.bsn")).unwrap() == ":\"house.bsn\" #One"
    });
    act(window, "scene::Save", cx);
    wait_without("● house.bsn", cx);
    let text = fs::read_to_string(file(&folder, "house.bsn")).unwrap();
    assert!(text.contains("shapes.gltf"), "{text}");
}

#[gpui_kit::test]
fn a_name_is_typed_in_the_row(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["hut.bsn", "shed.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("hut.bsn", window, cx);
    focus_the_list(window, cx);
    press(window, "f2", cx);
    wait_id("rename", cx);
    type_text(window, "Shed", cx);
    wait_words("There is a scene with this name already.", cx);
    press(window, "enter", cx);
    wait_id("rename", cx);
    // The key belongs to the name here.
    press(window, "backspace", cx);
    wait_without("There is a scene with this name already.", cx);
    press(window, "escape", cx);
    wait_for("the row", cx, |window| window.find_all("rename").is_empty());
    assert!(file(&folder, "hut.bsn").exists());
    press(window, "f2", cx);
    wait_id("rename", cx);
    type_text(window, "house", cx);
    press(window, "enter", cx);
    // Nobody has the old name, so nothing is asked.
    wait_for_the_disk("the file", cx, |_| file(&folder, "house.bsn").exists());
    wait_words("house.bsn", cx);
    assert!(!file(&folder, "hut.bsn").exists());
}

#[gpui_kit::test]
fn a_deleted_scene_is_in_the_trash_with_all_its_work(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["hut.bsn", "shed.bsn"]);
    write(&folder.join("src/lib.rs"), OPENS_SHED).unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    wait_words("shed.bsn, The game starts here", cx);
    choose("hut.bsn", window, cx);
    wait_for("the picture", cx, draws("hut.bsn"));
    press(window, keys("cmd-shift-a", "ctrl-shift-a"), cx);
    wait_id("add", cx);
    press(window, "enter", cx);
    wait_words("hut.bsn, Not saved yet", cx);

    // The key belongs to the text in the search first.
    focus_the_list(window, cx);
    type_text(window, "h", cx);
    press(window, "backspace", cx);
    choose("hut.bsn, Not saved yet", window, cx);
    focus_the_list(window, cx);
    act(window, "scene::Delete", cx);
    wait_for_the_question("unsaved-question", window, cx);
    wait_words(
        "as it was saved last, and what you did since then is gone.",
        cx,
    );
    press(window, "enter", cx);
    // Without a trash nothing is lost.
    wait_words("“hut.bsn” was not deleted", cx);
    assert!(file(&folder, "hut.bsn").exists());
    wait_without("3D view of hut.bsn", cx);

    fs::create_dir_all(desk.path("trash")).unwrap();
    act(window, "scene::Delete", cx);
    wait_for_the_disk("the file in the trash", cx, |_| {
        desk.path("trash/hut.bsn").exists()
    });
    wait_words("“hut.bsn” is in the", cx);
    let text = fs::read_to_string(desk.path("trash/hut.bsn")).unwrap();
    assert!(text.contains("shapes.gltf"), "{text}");

    // The game would miss this one.
    choose("shed.bsn, The game starts here", window, cx);
    focus_the_list(window, cx);
    act(window, "scene::Delete", cx);
    wait_words("Delete “shed.bsn”?", cx);
    press(window, "escape", cx);
    step(cx);
    assert!(file(&folder, "shed.bsn").exists());
}

#[gpui_kit::test]
fn the_menu_of_a_row_deletes_a_scene_with_its_work(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["hut.bsn"]);
    fs::create_dir_all(desk.path("trash")).unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("hut.bsn", window, cx);
    wait_for("the picture", cx, draws("hut.bsn"));
    press(window, keys("cmd-shift-a", "ctrl-shift-a"), cx);
    wait_id("add", cx);
    press(window, "enter", cx);
    wait_words("hut.bsn, Not saved yet", cx);
    let row = look(window, cx, |window| {
        let rows = window.find_all_by_role(Role::ListItem);
        rows.first().map(|row| row.bounds().center())
    });
    let (row, usual) = (row.flatten().unwrap(), Modifiers::default());
    let mut person = VisualTestContext::from_window(window, cx);
    person.simulate_mouse_down(row, MouseButton::Right, usual);
    person.simulate_mouse_up(row, MouseButton::Right, usual);
    wait_words("Show the file", cx);
    for key in ["down", "down", "down", "down", "enter"] {
        press(window, key, cx);
    }
    wait_for_the_question("unsaved-question", window, cx);
    click("save-and-close", cx);
    wait_so("the file in the trash", cx, |_| {
        desk.path("trash/hut.bsn").exists()
    });
}

#[gpui_kit::test]
fn a_copy_stands_beside_its_scene(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["hut.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("hut.bsn", window, cx);
    wait_for("the picture", cx, draws("hut.bsn"));
    focus_the_list(window, cx);
    press(window, keys("cmd-d", "ctrl-d"), cx);
    wait_words("hut-2.bsn", cx);
    let text = |name| fs::read_to_string(file(&folder, name)).unwrap();
    assert_eq!(text("hut.bsn"), text("hut-2.bsn"));
}

/// Whoever holds Backspace to empty the search goes on for a moment after the last letter.
#[gpui_kit::test]
fn no_key_for_typing_deletes_a_scene(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["hut.bsn"]);
    fs::create_dir_all(desk.path("trash")).unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    wait_words("hut.bsn", cx);
    focus_the_list(window, cx);
    type_text(window, "h", cx);
    for key in ["backspace", "backspace", "backspace", "delete", "delete"] {
        press(window, key, cx);
    }
    // A new scene comes behind them on the same way.
    press(window, keys("cmd-d", "ctrl-d"), cx);
    wait_words("hut-2.bsn", cx);
    assert!(file(&folder, "hut.bsn").exists());
}

#[gpui_kit::test]
fn a_half_typed_name_waits_while_another_app_is_in_front(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["hut.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    activate(window, cx);
    choose("hut.bsn", window, cx);
    focus_the_list(window, cx);
    press(window, "f2", cx);
    wait_id("rename", cx);
    type_text(window, "ho", cx);
    VisualTestContext::from_window(window, cx).deactivate_window();
    // The field hears it with the next picture.
    look(window, cx, |_| ());
    step(cx);
    activate(window, cx);
    wait_id("rename", cx);
    type_text(window, "use", cx);
    press(window, "enter", cx);
    wait_for_the_disk("the file", cx, |_| file(&folder, "house.bsn").exists());
    wait_words("house.bsn", cx);
    assert!(!file(&folder, "ho.bsn").exists());
}

/// The disk goes on whoever waits, so the window stays until the app knows how it ended.
#[gpui_kit::test]
fn a_rename_that_began_cannot_be_left(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["hut.bsn"]);
    // Enough of them that the disk is busy for a moment.
    let users: Vec<_> = (0..60).map(|number| format!("user-{number}.bsn")).collect();
    for user in &users {
        fs::write(file(&folder, user), ":\"hut.bsn\" #One").unwrap();
    }
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("hut.bsn", window, cx);
    wait_for("the picture", cx, draws("hut.bsn"));
    focus_the_list(window, cx);
    press(window, "f2", cx);
    wait_id("rename", cx);
    type_text(window, "house", cx);
    press(window, "enter", cx);
    wait_for_the_question("rename-question", window, cx);
    press(window, "enter", cx);
    press(window, "escape", cx);
    let is_asked = look(window, cx, |window| {
        !window.find_all("rename-question").is_empty()
    });
    assert!(is_asked == Some(true) || file(&folder, "house.bsn").exists());
    wait_words("3D view of house.bsn", cx);
    wait_without("hut.bsn", cx);
    for user in &users {
        let text = fs::read_to_string(file(&folder, user)).unwrap();
        assert_eq!(text, ":\"house.bsn\" #One");
    }
}

#[gpui_kit::test]
fn a_user_with_work_is_named_only_when_it_follows(cx: &mut TestAppContext) {
    const SAYS: &str = "their files get the new name when you save them: village.bsn";
    let (desk, folder) = prepare(&["hut.bsn"]);
    fs::write(file(&folder, "village.bsn"), ":\"hut.bsn\" #One").unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("village.bsn", window, cx);
    wait_for("the picture", cx, draws("village.bsn"));
    press(window, keys("cmd-shift-a", "ctrl-shift-a"), cx);
    wait_id("add", cx);
    press(window, "enter", cx);
    wait_words("village.bsn, Not saved yet", cx);
    focus_the_list(window, cx);
    type_text(window, "hut", cx);
    press(window, "f2", cx);
    wait_id("rename", cx);
    type_text(window, "house", cx);
    press(window, "enter", cx);
    wait_for_the_question("rename-question", window, cx);
    wait_words(SAYS, cx);
    let button = |cx: &mut TestAppContext| {
        look(window, cx, |window| window.find_all("go")[0].bounds()).unwrap()
    };
    let before = button(cx);
    click("follow", cx);
    wait_without(SAYS, cx);
    assert_eq!(button(cx), before);
}
