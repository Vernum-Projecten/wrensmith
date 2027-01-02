// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The tools for the handles in the view (SCN-7).

use super::kept::wait_without;
use super::*;
use crate::edges::show_each_tip;
use crate::menus::unhandled;

const NOT_SAVED: &str = "island.bsn, Not saved yet";

/// Opens a scene and waits for its picture. The view has the keyboard then.
fn open(scene: &str, cx: &mut TestAppContext) -> (Desk, AnyWindowHandle) {
    let (desk, _, window) = open_in(scene, cx);
    (desk, window)
}

/// Does the same, and says where the file of the scene is.
pub(super) fn open_in(scene: &str, cx: &mut TestAppContext) -> (Desk, PathBuf, AnyWindowHandle) {
    let (desk, folder) = prepare(&[scene]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    activate(window, cx);
    // The letters of the tests are wider than those of a person, and both bars have to fit beside each other.
    VisualTestContext::from_window(window, cx).simulate_resize(size(px(3000.), px(900.)));
    choose(scene, window, cx);
    wait_for("the picture", cx, draws(scene));
    (desk, folder.join("assets").join(scene), window)
}

pub(crate) fn is_chosen(tool: &'static str) -> impl Fn(&Window) -> bool {
    move |window| {
        let tools = window.find_all(tool);
        tools.iter().any(|tool| tool.selected() == Some(true))
    }
}

fn inputs(desk: &Desk) -> String {
    fs::read_to_string(desk.path("programs/inputs")).unwrap_or_default()
}

#[gpui_kit::test]
fn a_tool_comes_with_its_key_its_button_and_its_command(cx: &mut TestAppContext) {
    let (desk, window) = open("island.bsn", cx);
    wait_for("the first tool", cx, is_chosen("select"));
    for (key, tool) in [
        ("w", "move"),
        ("e", "turn"),
        ("r", "scale"),
        ("q", "select"),
    ] {
        press(window, key, cx);
        wait_for(tool, cx, is_chosen(tool));
    }
    click("turn", cx);
    wait_for("turn", cx, is_chosen("turn"));
    // After a click the keys belong to the view again.
    press(window, "w", cx);
    wait_for("move", cx, is_chosen("move"));
    act(window, "scene::ScaleTool", cx);
    wait_for("scale", cx, is_chosen("scale"));
    // The engine hears nothing of these keys.
    assert!(!inputs(&desk).contains("Sign('w')"));
}

/// A tip that asks for its keys with a condition, and not with a name, never ends in GPUI 0.3.0.
#[gpui_kit::test]
fn each_button_around_a_scene_shows_its_tip(cx: &mut TestAppContext) {
    let (_desk, window) = open("island.bsn", cx);
    wait_for("the first tool", cx, is_chosen("select"));
    let tips = show_each_tip(window, "a scene", cx);
    assert!(tips >= 20, "only {tips} tips came");
}

#[gpui_kit::test]
fn the_camera_flies_with_the_keys_while_a_button_is_down(cx: &mut TestAppContext) {
    let (desk, window) = open("island.bsn", cx);
    wait_for("the first tool", cx, is_chosen("select"));
    let middle = look(window, cx, |window| window.find("view").bounds().center()).unwrap();
    let mut person = VisualTestContext::from_window(window, cx);
    person.simulate_mouse_move(middle, None, Modifiers::default());
    person.simulate_mouse_down(middle, MouseButton::Right, Modifiers::default());
    press(window, "w", cx);
    wait_so("the flight", cx, |_| inputs(&desk).contains("Sign('w')"));
    let mut person = VisualTestContext::from_window(window, cx);
    person.simulate_mouse_up(middle, MouseButton::Right, Modifiers::default());
    press(window, "e", cx);
    wait_for("turn", cx, is_chosen("turn"));
}

#[gpui_kit::test]
fn a_new_engine_gets_the_same_tool(cx: &mut TestAppContext) {
    let (desk, window) = open("island.bsn", cx);
    press(window, "w", cx);
    wait_for("move", cx, is_chosen("move"));
    starts(&desk).last().unwrap().end();
    wait_so("another engine", cx, |_| starts(&desk).len() == 2);
    wait_for("the picture", cx, |window| {
        draws("island.bsn")(window) && is_chosen("move")(window)
    });
}

#[gpui_kit::test]
fn a_flat_scene_has_no_tools(cx: &mut TestAppContext) {
    let (desk, window) = open("flat.bsn", cx);
    press(window, "w", cx);
    wait_so("the key", cx, |_| inputs(&desk).contains("Sign('w')"));
    assert!(look(window, cx, |window| window.find_all("move").is_empty()).unwrap());
}

/// Takes the thing in the middle of the view and moves it, and does not let go.
pub(crate) fn begin_a_drag(
    window: AnyWindowHandle,
    cx: &mut TestAppContext,
) -> gpui_kit::Point<gpui_kit::Pixels> {
    let middle = look(window, cx, |window| window.find("view").bounds().center()).unwrap();
    let to = middle + point(px(30.), px(0.));
    let mut person = VisualTestContext::from_window(window, cx);
    person.simulate_mouse_move(middle, None, Modifiers::default());
    person.simulate_mouse_down(middle, MouseButton::Left, Modifiers::default());
    person.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    to
}

fn let_go(at: gpui_kit::Point<gpui_kit::Pixels>, window: AnyWindowHandle, cx: &mut TestAppContext) {
    VisualTestContext::from_window(window, cx).simulate_mouse_up(
        at,
        MouseButton::Left,
        Modifiers::default(),
    );
}

pub(crate) fn can_undo(window: &Window) -> bool {
    window
        .find_all("bar-undo")
        .iter()
        .any(|it| it.disabled() != Some(true))
}

fn save(file: &Path, window: AnyWindowHandle, cx: &mut TestAppContext) -> String {
    press(window, keys("cmd-s", "ctrl-s"), cx);
    wait_without(NOT_SAVED, cx);
    fs::read_to_string(file).unwrap()
}

#[gpui_kit::test]
fn a_drag_with_each_tool_is_one_step_of_undo(cx: &mut TestAppContext) {
    let (_desk, file, window) = open_in("island.bsn", cx);
    let before = save(&file, window, cx);
    for (key, tool, part) in [
        ("w", "move", "translation"),
        ("e", "turn", "rotation"),
        ("r", "scale", "scale"),
    ] {
        press(window, key, cx);
        wait_for(tool, cx, is_chosen(tool));
        let at = begin_a_drag(window, cx);
        // Outside the window it goes on.
        let outside = at - point(px(5_000.), px(0.));
        let mut person = VisualTestContext::from_window(window, cx);
        person.simulate_mouse_move(outside, MouseButton::Left, Modifiers::default());
        let_go(outside, window, cx);
        wait_words(NOT_SAVED, cx);
        let text = save(&file, window, cx);
        assert!(text.contains(part), "{text}");
        press(window, keys("cmd-z", "ctrl-z"), cx);
        wait_words(NOT_SAVED, cx);
        assert_eq!(save(&file, window, cx), before);
        wait_for("no more steps", cx, |window| !can_undo(window));
    }
}

#[gpui_kit::test]
fn escape_takes_a_drag_back(cx: &mut TestAppContext) {
    let (_desk, window) = open("island.bsn", cx);
    press(window, "w", cx);
    wait_for("move", cx, is_chosen("move"));
    let at = begin_a_drag(window, cx);
    wait_for("the drag", cx, can_undo);
    press(window, "escape", cx);
    wait_for("nothing to undo", cx, |window| !can_undo(window));
    let_go(at, window, cx);
    cx.run_until_parked();
    assert!(!words(window, cx).iter().any(|it| it == NOT_SAVED));
}

/// The scene has no step before the first drag ends.
#[gpui_kit::test]
fn undo_takes_the_very_first_drag_back(cx: &mut TestAppContext) {
    let (_desk, window) = open("island.bsn", cx);
    press(window, "w", cx);
    wait_for("move", cx, is_chosen("move"));
    let at = begin_a_drag(window, cx);
    wait_for("the drag", cx, can_undo);
    press(window, keys("cmd-z", "ctrl-z"), cx);
    wait_for("a step to do again", cx, |window| {
        !can_undo(window)
            && window
                .find_all("bar-redo")
                .iter()
                .any(|it| it.disabled() != Some(true))
    });
    let_go(at, window, cx);
    cx.run_until_parked();
    assert!(!words(window, cx).iter().any(|it| it == NOT_SAVED));
}

/// Nobody may need a mouse to move something.
#[gpui_kit::test]
fn the_arrows_take_a_step_with_each_tool(cx: &mut TestAppContext) {
    let (desk, file, window) = open_in("island.bsn", cx);
    press(window, "w", cx);
    wait_for("move", cx, is_chosen("move"));
    // Nothing is selected, so the engine gets the key.
    press(window, "right", cx);
    wait_so("the key", cx, |_| {
        inputs(&desk).contains("Right), down: true")
    });
    click("view", cx);
    wait_so("the selection", cx, |cx| {
        unhandled(window, cx)
            .unwrap()
            .iter()
            .all(|name| !name.contains("axis"))
    });
    wait_words(NOT_SAVED, cx);
    let before = save(&file, window, cx);
    // A new engine still has the selection and the tool.
    starts(&desk).last().unwrap().end();
    wait_so("another engine", cx, |_| starts(&desk).len() == 2);
    wait_for("the picture", cx, |window| {
        draws("island.bsn")(window) && is_chosen("move")(window)
    });
    for (tool, key, part) in [
        ("w", "left", "translation"),
        ("e", "pageup", "rotation"),
        ("r", "down", "scale"),
        // All sides at once need no tool.
        ("q", "shift-pageup", "scale"),
    ] {
        press(window, tool, cx);
        press(window, key, cx);
        wait_words(NOT_SAVED, cx);
        let text = save(&file, window, cx);
        assert!(text.contains(part), "{text}");
        press(window, keys("cmd-z", "ctrl-z"), cx);
        wait_words(NOT_SAVED, cx);
        assert_eq!(save(&file, window, cx), before);
    }
}

/// Presses a key as the system does it again and again while it stays down.
fn again(name: &str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    VisualTestContext::from_window(window, cx).simulate_event(KeyDownEvent {
        keystroke: key(name),
        is_held: true,
        prefer_character_input: false,
    });
    cx.run_until_parked();
}

#[gpui_kit::test]
fn a_flight_that_ends_before_its_key_goes_up_takes_no_tool(cx: &mut TestAppContext) {
    let (desk, window) = open("island.bsn", cx);
    wait_for("the first tool", cx, is_chosen("select"));
    let middle = look(window, cx, |window| window.find("view").bounds().center()).unwrap();
    let mut person = VisualTestContext::from_window(window, cx);
    person.simulate_mouse_move(middle, None, Modifiers::default());
    person.simulate_mouse_down(middle, MouseButton::Right, Modifiers::default());
    key_down("w", window, cx);
    let mut person = VisualTestContext::from_window(window, cx);
    person.simulate_mouse_up(middle, MouseButton::Right, Modifiers::default());
    again("w", window, cx);
    key_up("w", window, cx);
    wait_so("the end of the flight", cx, |_| {
        inputs(&desk).contains("Sign('w'), down: false")
    });
    assert!(inputs(&desk).contains("Sign('w'), down: true, again: true"));
    // The next press is for the tool.
    press(window, "e", cx);
    wait_for("turn", cx, is_chosen("turn"));
}

/// It can work later, so the person has to hear it.
#[gpui_kit::test]
fn a_step_that_a_busy_view_does_not_take_says_so(cx: &mut TestAppContext) {
    let (_desk, _file, window) = open_in("stuck.bsn", cx);
    press(window, "w", cx);
    wait_for("move", cx, is_chosen("move"));
    click("view", cx);
    wait_for("the edit", cx, can_undo);
    press(window, "right", cx);
    wait_words("Nothing was changed", cx);
    wait_words("The 3D view was too busy", cx);
}

#[gpui_kit::test]
fn an_arrow_that_stays_down_is_one_step_of_undo(cx: &mut TestAppContext) {
    let (_desk, file, window) = open_in("island.bsn", cx);
    press(window, "w", cx);
    wait_for("move", cx, is_chosen("move"));
    click("view", cx);
    wait_words(NOT_SAVED, cx);
    let before = save(&file, window, cx);
    for presses in 1..=2 {
        key_down("right", window, cx);
        for _ in 0..4 {
            again("right", window, cx);
        }
        key_up("right", window, cx);
        let x = 10 + 5 * presses;
        wait_so("the last place", cx, |cx| {
            // One save can come before the last step.
            press(window, keys("cmd-s", "ctrl-s"), cx);
            let text = fs::read_to_string(&file).unwrap();
            text.contains(&format!("x: {x}.0"))
        });
    }
    press(window, keys("cmd-z", "ctrl-z"), cx);
    wait_words(NOT_SAVED, cx);
    assert!(save(&file, window, cx).contains("x: 15.0"));
    press(window, keys("cmd-z", "ctrl-z"), cx);
    wait_words(NOT_SAVED, cx);
    assert_eq!(save(&file, window, cx), before);
}

/// The place of this thing has no names, so nobody can write a new one.
#[gpui_kit::test]
fn an_edit_that_does_not_work_says_why(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["second.bsn"]);
    let odd = "#Hut bevy_transform::components::transform::Transform(1)\n";
    write(&folder.join("assets/island.bsn"), odd).unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    activate(window, cx);
    choose("island.bsn", window, cx);
    wait_for("the picture", cx, draws("island.bsn"));
    press(window, "w", cx);
    wait_for("move", cx, is_chosen("move"));
    let at = begin_a_drag(window, cx);
    wait_for("the drag", cx, can_undo);
    let_go(at, window, cx);
    wait_words("Nothing was changed", cx);
    let why =
        "The file of the scene writes this value in another form, so Wrensmith cannot change it.";
    wait_words(why, cx);
    // A step with the keys says it in the same way.
    click("close-message", cx);
    wait_without(why, cx);
    press(window, "right", cx);
    wait_words(why, cx);
    // It goes as soon as something works.
    act_with(
        window,
        "panel::Open",
        serde_json::json!({ "tab": "scene:assets/second.bsn" }),
        cx,
    );
    wait_for("the picture", cx, draws("second.bsn"));
    click("view", cx);
    press(window, "w", cx);
    press(window, "right", cx);
    wait_without(why, cx);
}

/// Nobody hears a key go up after a command from a menu.
#[gpui_kit::test]
fn each_step_from_a_menu_is_one_step_of_undo(cx: &mut TestAppContext) {
    let (_desk, file, window) = open_in("island.bsn", cx);
    press(window, "w", cx);
    wait_for("move", cx, is_chosen("move"));
    click("view", cx);
    wait_words(NOT_SAVED, cx);
    act(window, "scene::StepX", cx);
    act(window, "scene::StepX", cx);
    wait_so("both steps", cx, |cx| {
        press(window, keys("cmd-s", "ctrl-s"), cx);
        fs::read_to_string(&file).unwrap().contains("x: 12.0")
    });
    press(window, keys("cmd-z", "ctrl-z"), cx);
    wait_words(NOT_SAVED, cx);
    assert!(save(&file, window, cx).contains("x: 11.0"));
}

#[gpui_kit::test]
fn a_drag_goes_in_steps_while_the_key_is_down(cx: &mut TestAppContext) {
    let held = cx.update(|cx| Modifiers::secondary_key(cx));
    let (_desk, file, window) = open_in("island.bsn", cx);
    press(window, "w", cx);
    wait_for("move", cx, is_chosen("move"));
    for (modifiers, x) in [(held, "4.5"), (Modifiers::default(), "5.0")] {
        let at = look(window, cx, |window| window.find("view").bounds().center()).unwrap();
        let mut person = VisualTestContext::from_window(window, cx);
        person.simulate_mouse_down(at, MouseButton::Left, modifiers);
        person.simulate_mouse_move(at + point(px(30.), px(0.)), MouseButton::Left, modifiers);
        person.simulate_mouse_up(at, MouseButton::Left, modifiers);
        wait_words(NOT_SAVED, cx);
        let text = save(&file, window, cx);
        assert!(text.contains(&format!("x: {x}")), "{text}");
    }
}

#[gpui_kit::test]
fn the_handles_follow_the_axes_that_a_person_chose(cx: &mut TestAppContext) {
    let (desk, window) = open("island.bsn", cx);
    wait_words("Axes of the handles: World", cx);
    act(window, "scene::OwnAxes", cx);
    wait_words("Axes of the handles: Own", cx);
    starts(&desk).last().unwrap().end();
    wait_so("another engine", cx, |_| starts(&desk).len() == 2);
    wait_words("Axes of the handles: Own", cx);
    act(window, "scene::WorldAxes", cx);
    wait_words("Axes of the handles: World", cx);
}

#[gpui_kit::test]
fn a_drag_with_shift_moves_a_copy_in_one_step(cx: &mut TestAppContext) {
    let (_desk, file, window) = open_in("island.bsn", cx);
    let before = save(&file, window, cx);
    press(window, "w", cx);
    wait_for("move", cx, is_chosen("move"));
    let at = look(window, cx, |window| window.find("view").bounds().center()).unwrap();
    let (to, shift) = (at + point(px(30.), px(0.)), Modifiers::shift());
    let mut person = VisualTestContext::from_window(window, cx);
    person.simulate_mouse_down(at, MouseButton::Left, shift);
    person.simulate_mouse_move(to, MouseButton::Left, shift);
    wait_for("the drag", cx, can_undo);
    VisualTestContext::from_window(window, cx).simulate_mouse_up(to, MouseButton::Left, shift);
    wait_so("the copy", cx, |cx| {
        press(window, keys("cmd-s", "ctrl-s"), cx);
        let text = fs::read_to_string(&file).unwrap();
        text.matches("#Hut").count() == 2 && text.matches("x: 5.0").count() == 1
    });
    press(window, keys("cmd-z", "ctrl-z"), cx);
    wait_words(NOT_SAVED, cx);
    assert_eq!(save(&file, window, cx), before);
    wait_for("no more steps", cx, |window| !can_undo(window));
}

/// A flat scene has no tools, and a person gets lost there too.
#[gpui_kit::test]
fn the_camera_goes_to_the_selection_also_in_a_flat_scene(cx: &mut TestAppContext) {
    let (desk, window) = open("flat.bsn", cx);
    let went = |to: &str| {
        let camera = fs::read_to_string(desk.path("programs/camera"));
        camera.is_ok_and(|went| went == to)
    };
    press(window, "f", cx);
    wait_so("the whole scene", cx, |_| went("Selection 0"));
    click("view", cx);
    press(window, "f", cx);
    wait_so("the selected thing", cx, |_| went("Selection 1"));
    assert!(!inputs(&desk).contains("Sign('f')"));
}

#[gpui_kit::test]
fn snap_stays_on_and_the_key_does_the_opposite(cx: &mut TestAppContext) {
    let held = cx.update(|cx| Modifiers::secondary_key(cx));
    let (desk, file, window) = open_in("island.bsn", cx);
    wait_words("Steps for moving: 0.5 m", cx);
    press(window, "w", cx);
    wait_for("move", cx, is_chosen("move"));
    let step = serde_json::json!({ "of": "distance", "number": 25 });
    act_with(window, "scene::UseStep", step, cx);
    wait_words("Steps for moving: 0.25 m", cx);
    wait_for("snap", cx, is_chosen("steps"));
    // The next engine still has it.
    starts(&desk).last().unwrap().end();
    wait_so("another engine", cx, |_| starts(&desk).len() == 2);
    wait_for("the picture", cx, draws("island.bsn"));
    for (modifiers, x) in [(Modifiers::default(), "4.5"), (held, "5.0")] {
        let at = look(window, cx, |window| window.find("view").bounds().center()).unwrap();
        let mut person = VisualTestContext::from_window(window, cx);
        person.simulate_mouse_down(at, MouseButton::Left, modifiers);
        person.simulate_mouse_move(at + point(px(30.), px(0.)), MouseButton::Left, modifiers);
        person.simulate_mouse_up(at, MouseButton::Left, modifiers);
        wait_words(NOT_SAVED, cx);
        let text = save(&file, window, cx);
        assert!(text.contains(&format!("x: {x}")), "{text}");
    }
    wait_words("Steps for moving: 0.25 m", cx);
    act(window, "scene::ToggleSnapping", cx);
    wait_for("no snap", cx, |window| !is_chosen("steps")(window));
    // The next start of the app has it too.
    let own = desk.folders().unwrap().settings().join("settings.toml");
    let kept = "snap = { on = false, centimetres = 25, degrees = 15, percent = 10 }";
    wait_so("the saved choice", cx, |_| {
        fs::read_to_string(&own).is_ok_and(|text| text.contains(kept))
    });
}

fn is_marked(name: &str, window: AnyWindowHandle, cx: &mut TestAppContext) -> bool {
    let marked = look(window, cx, |window| {
        window.find_by_label(name).checked() == Some(true)
    });
    marked.unwrap()
}

/// What shows stays for the next start, and how the surfaces look does not.
#[gpui_kit::test]
fn two_buttons_say_how_the_view_shows_a_scene(cx: &mut TestAppContext) {
    let (desk, window) = open("island.bsn", cx);
    wait_words("How the surfaces look: Lit", cx);
    act(window, "scene::Unlit", cx);
    wait_words("How the surfaces look: Unlit", cx);
    click("show", cx);
    assert!(is_marked("Grid", window, cx));
    let grid = look(window, cx, |window| {
        window.find_by_label("Grid").bounds().center()
    });
    click_at(window, grid.unwrap(), cx);
    let settings = desk.folders().unwrap().settings().join("settings.toml");
    wait_so("the setting", cx, |_| {
        let text = fs::read_to_string(&settings).unwrap_or_default();
        text.contains("grid = false") && text.contains("lights = true")
    });
    click("show", cx);
    assert!(!is_marked("Grid", window, cx));
    press(window, "escape", cx);
    let says_up_is_down = |last: &str| {
        let said = fs::read_to_string(desk.path("programs/up_is_down"));
        said.is_ok_and(|said| said.trim_end().ends_with(last))
    };
    assert!(says_up_is_down("false"));
    let text = fs::read_to_string(&settings).unwrap();
    let text = text.replace("[view]\n", "[view]\nup_is_down = true\n");
    fs::write(&settings, text).unwrap();
    wait_so("the other way", cx, |_| says_up_is_down("true"));
    // A new engine shows it in the same way.
    starts(&desk).last().unwrap().end();
    wait_so("another engine", cx, |_| starts(&desk).len() == 2);
    wait_for("the picture", cx, draws("island.bsn"));
    wait_words("How the surfaces look: Unlit", cx);
    assert!(says_up_is_down("true\ntrue"));
}

/// The item in the Edit menu has an action of its own, because its key would take the one of a text on a Mac.
#[gpui_kit::test]
fn the_selection_goes_to_the_ground_with_a_key_and_from_the_menu(cx: &mut TestAppContext) {
    let (_desk, file, window) = open_in("island.bsn", cx);
    let before = save(&file, window, cx);
    click("view", cx);
    wait_id("parts", cx);
    for from_menu in [false, true] {
        if from_menu {
            act(window, "scene::PutOnTheGroundFromMenu", cx);
        } else {
            press(window, "end", cx);
        }
        wait_words(NOT_SAVED, cx);
        assert!(save(&file, window, cx).contains("y: 0.5"));
        click("bar-undo", cx);
        wait_words(NOT_SAVED, cx);
        assert_eq!(save(&file, window, cx), before);
    }
}

/// GPUI Kit draws this menu itself on Linux. On macOS and Windows it is the system's own, which no test can reach.
#[cfg(target_os = "linux")]
#[gpui_kit::test]
fn a_right_click_opens_the_menu_of_the_tree(cx: &mut TestAppContext) {
    let (_desk, _, window) = open_in("island.bsn", cx);
    let middle = look(window, cx, |window| window.find("view").bounds().center()).unwrap();
    let none = Modifiers::default();
    let mut person = VisualTestContext::from_window(window, cx);
    person.simulate_mouse_move(middle, None, none);
    // Looking around is no click.
    person.simulate_mouse_down(middle, MouseButton::Right, none);
    person.simulate_mouse_move(middle + point(px(40.), px(0.)), MouseButton::Right, none);
    person.simulate_mouse_up(middle, MouseButton::Right, none);
    cx.run_until_parked();
    assert!(!words(window, cx).iter().any(|it| it == "Put on the ground"));
    // The wheel moves the camera, so that is no click either.
    let mut person = VisualTestContext::from_window(window, cx);
    person.simulate_mouse_move(middle, None, none);
    person.simulate_mouse_down(middle, MouseButton::Right, none);
    person.simulate_event(ScrollEvent {
        position: middle,
        delta: ScrollDelta::Lines(point(0., 1.)),
        ..Default::default()
    });
    person.simulate_mouse_up(middle, MouseButton::Right, none);
    cx.run_until_parked();
    assert!(!words(window, cx).iter().any(|it| it == "Put on the ground"));
    let mut person = VisualTestContext::from_window(window, cx);
    person.simulate_mouse_down(middle, MouseButton::Right, none);
    person.simulate_mouse_up(middle, MouseButton::Right, none);
    wait_words("Put on the ground", cx);
    let down = look(window, cx, |window| {
        window.find_by_label("Put on the ground").bounds().center()
    });
    click_at(window, down.unwrap(), cx);
    wait_words(NOT_SAVED, cx);
    // The keyboard opens the same menu.
    press(window, "escape", cx);
    click("view", cx);
    press(window, "shift-f10", cx);
    wait_words("Put on the ground", cx);
}

/// A test reads where the camera went, as the engine that stands in writes it down.
fn goes(desk: &Desk, to: &str, cx: &mut TestAppContext) {
    wait_so(to, cx, |_| {
        let went = fs::read_to_string(desk.path("programs/camera"));
        went.is_ok_and(|went| went.starts_with(to))
    });
}

#[gpui_kit::test]
fn a_scene_shows_from_each_side_with_a_key_the_menu_and_the_mark(cx: &mut TestAppContext) {
    let (desk, window) = open("island.bsn", cx);
    wait_words("Side of the view: Perspective", cx);
    for (key, side) in [
        ("7", "Top"),
        (keys("cmd-7", "ctrl-7"), "Bottom"),
        ("1", "Front"),
        (keys("cmd-1", "ctrl-1"), "Back"),
        ("3", "Right"),
        (keys("cmd-3", "ctrl-3"), "Left"),
    ] {
        press(window, key, cx);
        goes(&desk, &format!("Side({side})"), cx);
        wait_words(&format!("Side of the view: {side}"), cx);
    }
    press(window, "5", cx);
    goes(&desk, "Side(Free)", cx);
    wait_words("Side of the view: Perspective", cx);
    click("side", cx);
    assert!(is_marked("Perspective", window, cx));
    let top = look(window, cx, |window| {
        window.find_by_label("Top").bounds().center()
    });
    click_at(window, top.unwrap(), cx);
    wait_words("Side of the view: Top", cx);
    // The ball with the letter lies over the other one when it points at the person.
    click("axis-x", cx);
    wait_words("Side of the view: Right", cx);
    click("axis-x", cx);
    wait_words("Side of the view: Left", cx);
    click("axis-z-behind", cx);
    wait_words("Side of the view: Back", cx);
    // After a click the keys belong to the view.
    press(window, "alt-left", cx);
    goes(&desk, "Orbit { right: Amount(-15.0), up: Amount(0.0) }", cx);
    wait_words("Side of the view: Perspective", cx);
    assert!(!inputs(&desk).contains("Sign('7')"));
}

#[gpui_kit::test]
fn the_keys_slide_the_camera_and_bring_it_nearer_also_in_a_flat_scene(cx: &mut TestAppContext) {
    let (desk, window) = open("flat.bsn", cx);
    for (key, to) in [
        (
            "shift-right",
            "Pan { right: Amount(80.0), up: Amount(0.0) }",
        ),
        (
            "shift-down",
            "Pan { right: Amount(0.0), up: Amount(-80.0) }",
        ),
        ("+", "Zoom { factor: Amount(1.25) }"),
        ("-", "Zoom { factor: Amount(0.8) }"),
        ("=", "Zoom { factor: Amount(1.25) }"),
    ] {
        press(window, key, cx);
        goes(&desk, to, cx);
    }
    let has = look(window, cx, |window| {
        let all = ["side", "speed", "axes-mark"];
        all.map(|id| !window.find_all(id).is_empty())
    });
    assert_eq!(has, Some([false; 3]), "a flat scene has one side");
    let dead = unhandled(window, cx).unwrap();
    assert!(dead.iter().any(|name| name == "Look from the top"));
    assert!(dead.iter().any(|name| name == "Fly at 4 m/s"));
}

#[gpui_kit::test]
fn the_speed_of_the_camera_stays_for_a_new_engine_and_another_project(cx: &mut TestAppContext) {
    let (desk, window) = open("island.bsn", cx);
    wait_words("Speed of the camera: 4 m/s", cx);
    let speed = serde_json::json!({ "tenths": 5 });
    act_with(window, "scene::FlyAt", speed, cx);
    wait_words("Speed of the camera: 0.5 m/s", cx);
    click("speed", cx);
    assert!(is_marked("0.5 m/s", window, cx));
    assert!(!is_marked("4 m/s", window, cx));
    let fast = look(window, cx, |window| {
        window.find_by_label("16 m/s").bounds().center()
    });
    click_at(window, fast.unwrap(), cx);
    wait_words("Speed of the camera: 16 m/s", cx);
    starts(&desk).last().unwrap().end();
    wait_so("another engine", cx, |_| starts(&desk).len() == 2);
    wait_for("the picture", cx, draws("island.bsn"));
    wait_words("Speed of the camera: 16 m/s", cx);
    let other = desk.game("flock", MAIN).unwrap();
    write(&other.join("assets/village.bsn"), HUT).unwrap();
    act(window, "wrensmith::CloseProject", cx);
    wait_id("projects", cx);
    let window = open_and_trust(&other, cx);
    activate(window, cx);
    VisualTestContext::from_window(window, cx).simulate_resize(size(px(3000.), px(900.)));
    choose("village.bsn", window, cx);
    wait_for("the picture", cx, draws("village.bsn"));
    wait_words("Speed of the camera: 16 m/s", cx);
}

#[gpui_kit::test]
fn a_small_view_has_one_button_for_how_it_shows_a_scene(cx: &mut TestAppContext) {
    let (_desk, window) = open("island.bsn", cx);
    wait_words("Side of the view: Perspective", cx);
    VisualTestContext::from_window(window, cx).simulate_resize(size(px(800.), px(500.)));
    wait_for("one button", cx, |window| {
        window.try_find("view-menu").is_some()
    });
    let sides = look(window, cx, |window| window.find_all("side").len());
    assert_eq!(sides, Some(0));
    click("view-menu", cx);
    // Down to the sides, into them, and past the first one.
    for key in ["down", "enter", "down", "enter"] {
        press(window, key, cx);
    }
    VisualTestContext::from_window(window, cx).simulate_resize(size(px(3000.), px(900.)));
    wait_words("Side of the view: Top", cx);
}

/// Somebody who needs large text has little room there.
#[gpui_kit::test]
fn everything_over_the_smallest_view_can_be_reached(cx: &mut TestAppContext) {
    let (desk, window) = open("island.bsn", cx);
    wait_words("Side of the view: Perspective", cx);
    VisualTestContext::from_window(window, cx).simulate_resize(size(px(800.), px(500.)));
    // The panel below takes half of the height the last time.
    for (percent, has_bottom) in [(100, false), (200, false), (200, true)] {
        size_text(percent, &desk, window, cx);
        if has_bottom {
            act(window, "panel::ToggleBottom", cx);
            wait_words("There are no problems.", cx);
        }
        let all = [
            "select",
            "move",
            "turn",
            "scale",
            "axes",
            "steps",
            "angles",
            "view-menu",
        ];
        for id in all {
            // A low view leaves these to the Edit menu.
            if has_bottom && matches!(id, "axes" | "steps" | "angles") {
                let is_there = move |window: &Window| window.try_find(id).is_some();
                assert_eq!(look(window, cx, is_there), Some(false), "{id}");
                continue;
            }
            wait_for(id, cx, move |window| {
                let view = window.find("view").bounds();
                let found = window.try_find(id).map(|found| found.bounds());
                found.is_some_and(|it| {
                    view.contains(&it.origin) && view.contains(&it.bottom_right())
                })
            });
        }
        if !has_bottom {
            wait_words("Steps for moving: 0.5 m", cx);
        }
        click("view-menu", cx);
        wait_words("4 m/s", cx);
        press(window, "escape", cx);
        wait_without("4 m/s", cx);
    }
}

/// Each press while a key stays down goes only as far as the time since the last one.
#[gpui_kit::test]
fn a_key_that_stays_down_moves_the_camera_evenly(cx: &mut TestAppContext) {
    let (desk, window) = open("island.bsn", cx);
    for _ in 0..2 {
        key_down("-", window, cx);
        goes(&desk, "Zoom { factor: Amount(0.8)", cx);
        cx.executor().advance_clock(Duration::from_millis(50));
        again("-", window, cx);
        // A whole second counts as 100 ms, which is four tenths of a step.
        goes(&desk, "Zoom { factor: Amount(0.9", cx);
        cx.executor().advance_clock(Duration::from_secs(1));
        again("-", window, cx);
        goes(&desk, "Zoom { factor: Amount(0.91", cx);
        // Another key does its whole step, also before the first one goes up.
        key_down("=", window, cx);
        goes(&desk, "Zoom { factor: Amount(1.25)", cx);
        key_up("=", window, cx);
        key_up("-", window, cx);
    }
}

#[gpui_kit::test]
fn a_right_click_with_an_unsteady_hand_moves_nothing(cx: &mut TestAppContext) {
    let (desk, window) = open("island.bsn", cx);
    wait_words("Side of the view: Perspective", cx);
    let middle = look(window, cx, |window| window.find("view").bounds().center()).unwrap();
    let mut person = VisualTestContext::from_window(window, cx);
    person.simulate_mouse_move(middle, None, Modifiers::default());
    // After the wheel it is a flight, also when the hand hardly moves.
    for (by, has_wheel, is_told) in [(3., false, false), (3., true, true), (6., false, true)] {
        let (right, none) = (MouseButton::Right, Modifiers::default());
        let before = inputs(&desk).lines().count();
        let mut person = VisualTestContext::from_window(window, cx);
        person.simulate_mouse_down(middle, right, none);
        if has_wheel {
            person.simulate_event(ScrollEvent {
                position: middle,
                delta: ScrollDelta::Lines(point(0., 1.)),
                ..Default::default()
            });
        }
        person.simulate_mouse_move(middle + point(px(by), px(0.)), right, none);
        person.simulate_mouse_up(middle + point(px(by), px(0.)), right, none);
        let up = "button: Right, down: false";
        let news = |cx: &mut TestAppContext| {
            cx.run_until_parked();
            let all = inputs(&desk);
            all.lines()
                .skip(before)
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        wait_so("the button goes up", cx, |cx| {
            news(cx).iter().any(|line| line.contains(up))
        });
        let all = news(cx);
        let down = all.iter().position(|line| line.contains("down: true"));
        let moved = all.iter().skip(down.unwrap() + 1);
        let moved = moved.take_while(|line| !line.contains(up));
        let moved = moved.filter(|line| line.contains("PointerMoved")).count();
        assert_eq!(moved > 0, is_told, "{by}, {has_wheel}: {all:?}");
        // On Linux the menu is ours. It opens only after the answer of the engine, and would take the next press.
        let has_menu = cfg!(target_os = "linux") && !is_told;
        if has_menu {
            wait_words("Duplicate", cx);
        }
        press(window, "escape", cx);
        if has_menu {
            wait_without("Duplicate", cx);
        }
    }
}

#[gpui_kit::test]
fn a_new_engine_looks_at_a_scene_from_the_same_side(cx: &mut TestAppContext) {
    let (desk, window) = open("island.bsn", cx);
    wait_words("Side of the view: Perspective", cx);
    press(window, "7", cx);
    wait_words("Side of the view: Top", cx);
    goes(&desk, "Side(Top)", cx);
    starts(&desk).last().unwrap().end();
    wait_so("another engine", cx, |_| starts(&desk).len() == 2);
    goes(&desk, "Return(", cx);
    wait_for("the picture", cx, draws("island.bsn"));
    wait_words("Side of the view: Top", cx);
}
