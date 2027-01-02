// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The inspector beside the view (SCN-4). The engine that stands in says the same about the thing after each edit,
//! so the file shows what an edit did.

mod choices;
mod colours;
mod dragged;
mod files;
mod icons;
mod remove;
mod room;
mod shades;
mod things;
mod tips;
mod turns;

use super::kept::wait_without;
use super::playing::wait_until_it_can_run;
use super::*;
use crate::drawn::Drawn;
use gpui_kit::test::{ElementSnapshot, TestEventExt};
use gpui_kit::{Bounds, OperatingSystem, Pixels, Point, px};
use wrensmith::menus::Menus;

const NOT_SAVED: &str = "valued.bsn, Not saved yet";
const STILL_OPEN: &str = "Nothing closed, because the change is still on its way.";

/// The thing that the engine describes. Its scale is whole, because the one that stands in completes no values.
const INN: &str = "#Inn
village::House { rooms: 3, height: 2.5, sign: \"Inn\" }
bevy_mesh::components::Mesh3d(\"models/shapes.gltf#Mesh0/Primitive0\")
bevy_pbr::mesh_material::MeshMaterial3d<bevy_pbr::pbr_material::StandardMaterial>(\"models/shapes.gltf#Material0/std\")
bevy_transform::components::transform::Transform { translation: glam::Vec3 { x: 2.0 }, scale: glam::Vec3 { x: 1.0, y: 1.0, z: 1.0 } }
";

/// Opens a scene with the thing, and clicks in the view.
pub(super) fn open(scene: &str, cx: &mut TestAppContext) -> (Desk, PathBuf, AnyWindowHandle) {
    open_with(scene, INN, cx)
}

fn open_with(scene: &str, text: &str, cx: &mut TestAppContext) -> (Desk, PathBuf, AnyWindowHandle) {
    let (desk, folder) = prepare(&[scene]);
    let file = folder.join("assets").join(scene);
    write(&file, text).unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    activate(window, cx);
    wait_id("inspector-empty", cx);
    wait_words("No scene is open", cx);
    choose(scene, window, cx);
    wait_for("the picture", cx, draws(scene));
    wait_words("Nothing is selected", cx);
    click("view", cx);
    wait_id("parts", cx);
    (desk, file, window)
}

/// Clicks a field. The title of its part can have the same name, and comes before it.
fn click_field(field: &str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    let at = look(window, cx, |window| {
        let all = window.elements();
        let field = all.iter().rfind(|it| it.label() == Some(field));
        field.map(|it| it.bounds().center())
    });
    let at = at
        .flatten()
        .unwrap_or_else(|| panic!("no field {field}: {:?}", words(window, cx)));
    click_at(window, at, cx);
}

/// Puts another text in a field, and does not leave it.
pub(super) fn type_in(field: &str, text: &str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    click_field(field, window, cx);
    press(window, keys("cmd-a", "ctrl-a"), cx);
    cx.update_window(window, |_, window, cx| window.input(text, cx))
        .unwrap();
    cx.run_until_parked();
}

/// A panel without this field has an empty value, because a busy view says the values of another thing later.
fn value(field: &str, window: AnyWindowHandle, cx: &mut TestAppContext) -> String {
    let value = look(window, cx, |window| {
        let all = window.elements();
        let field = all.iter().find(|it| it.label() == Some(field))?;
        let number = field.numeric_value().map(|number| number.to_string());
        number.or_else(|| field.value().map(ToOwned::to_owned))
    });
    value.flatten().unwrap_or_default()
}

fn save(file: &Path, window: AnyWindowHandle, cx: &mut TestAppContext) -> String {
    act(window, "scene::Save", cx);
    wait_without(&not_saved(file), cx);
    fs::read_to_string(file).unwrap()
}

/// What the tab of a scene says while its changes are not saved.
fn not_saved(file: &Path) -> String {
    let name = file.file_name().unwrap().to_string_lossy();
    format!("{name}, Not saved yet")
}

/// Saves what one change did, and holds that one step takes it back.
#[track_caller]
fn holds_one_step(
    file: &Path,
    before: &str,
    part: &str,
    window: AnyWindowHandle,
    cx: &mut TestAppContext,
) {
    let not_saved = not_saved(file);
    wait_so(part, cx, |cx| all_words(cx).contains(&not_saved));
    let text = save(file, window, cx);
    assert!(text.contains(part), "{part}: {text}");
    click("bar-undo", cx);
    wait_words(&not_saved, cx);
    assert_eq!(save(file, window, cx), before, "{part}");
}

/// Opens the field of a colour, types another one, and closes it.
fn choose_colour(
    row: &'static str,
    before: &str,
    colour: &str,
    window: AnyWindowHandle,
    cx: &mut TestAppContext,
) {
    click(row, cx);
    let hex = look(window, cx, |window| {
        let fields = window.find_all_by_role(Role::TextInput);
        let hex = fields.iter().find(|it| it.value() == Some(before));
        hex.map(|it| it.bounds().center())
    });
    let hex = hex.flatten();
    let hex = hex.unwrap_or_else(|| panic!("no hex: {:?}", words(window, cx)));
    click_at(window, hex, cx);
    press(window, keys("cmd-a", "ctrl-a"), cx);
    cx.update_window(window, |_, window, cx| window.input(colour, cx))
        .unwrap();
    press(window, "enter", cx);
    press(window, "escape", cx);
}

#[gpui_kit::test]
fn each_kind_of_value_changes_in_one_step(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("valued.bsn", cx);
    let before = fs::read_to_string(&file).unwrap();
    for (field, typed, key, part) in [
        ("Name of the thing", "Barn", "enter", "#Barn"),
        ("Position X", "5", "enter", "x: 5.0"),
        ("Rotation Y", "90", "tab", "y: 0.70710677"),
        ("Scale Z", "1.5", "enter", "z: 1.5"),
        ("Height", "4", "enter", "height: 4.0"),
        ("Rooms", "7", "tab", "rooms: 7"),
        ("Sign", "The \"Sheep\"", "enter", r#"sign: "The \"Sheep\"""#),
    ] {
        type_in(field, typed, window, cx);
        press(window, key, cx);
        holds_one_step(&file, &before, part, window, cx);
    }

    click_field("Is open", window, cx);
    holds_one_step(&file, &before, "is_open: true", window, cx);

    click_field("Roof", window, cx);
    press(window, "down", cx);
    press(window, "enter", cx);
    holds_one_step(&file, &before, "roof: village::Roof::Steep", window, cx);

    click_field("Shown", window, cx);
    press(window, "down", cx);
    press(window, "enter", cx);
    holds_one_step(&file, &before, "Visibility::Hidden", window, cx);

    choose_colour("value-paint", "#FF0000", "#0000FF", window, cx);
    holds_one_step(&file, &before, "blue: 1.0", window, cx);

    click_field("Let Rooms be as at the start", window, cx);
    wait_words(NOT_SAVED, cx);
    assert!(!save(&file, window, cx).contains("rooms"));
}

/// The eye in the tree says that players still see the thing, and the tip of this value says the other half.
#[test]
fn the_value_shown_says_that_it_counts_in_the_game() {
    let (mut cx, drawn) = Drawn::context();
    let (_desk, _, window) = open("valued.bsn", &mut cx);
    let title = look(window, &mut cx, |window| {
        let all = window.elements();
        let title = all.iter().find(|it| it.label() == Some("Shown"));
        title.map(ElementSnapshot::bounds)
    });
    let title = title.flatten().unwrap();
    drawn.take();
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        // The name stands at the start of the line.
        let at = Point::new(title.left() + px(40.), title.center().y);
        window.pointer_move(at, None, cx);
    })
    .unwrap();
    cx.executor().advance_clock(Duration::from_secs(2));
    look(window, &mut cx, |_| ()).unwrap();
    let texts = drawn.take().into_iter().collect::<Vec<_>>().join(" ");
    assert!(
        texts.contains("counts in the game too"),
        "{title:?}: {texts}"
    );
}

#[gpui_kit::test]
fn what_a_scene_in_the_scene_brings_shows_as_soon_as_it_is_read(cx: &mut TestAppContext) {
    let (_desk, _, window) = open("renewed.bsn", cx);
    wait_so("the rooms", cx, |cx| {
        all_words(cx).iter().any(|it| it == "Rooms")
    });
    assert_eq!(value("Rooms", window, cx), "3");
}

#[gpui_kit::test]
fn the_keys_for_undo_take_the_change_of_a_field_back(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("valued.bsn", cx);
    type_in("Position X", "5", window, cx);
    press(window, keys("cmd-z", "ctrl-z"), cx);
    assert_eq!(value("Position X", window, cx), "2");
    type_in("Position X", "5", window, cx);
    press(window, "enter", cx);
    wait_words(NOT_SAVED, cx);
    assert!(save(&file, window, cx).contains("x: 5.0"));
    press(window, keys("cmd-z", "ctrl-z"), cx);
    wait_words(NOT_SAVED, cx);
    assert_eq!(save(&file, window, cx), INN);
}

fn wait_in_file(part: &str, file: &Path, cx: &mut TestAppContext) {
    wait_so(part, cx, |_| {
        fs::read_to_string(file).unwrap().contains(part)
    });
}

/// The field keeps the focus, so nothing sent the text before.
#[gpui_kit::test]
fn save_and_the_start_of_the_game_take_the_text_in_a_field_along(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("valued.bsn", cx);
    type_in("Position X", "5", window, cx);
    press(window, keys("cmd-s", "ctrl-s"), cx);
    wait_in_file("x: 5.0", &file, cx);
    wait_words("valued.bsn is saved", cx);
    wait_until_it_can_run(cx);
    type_in("Position X", "6", window, cx);
    act(window, "wrensmith::RunGame", cx);
    wait_in_file("x: 6.0", &file, cx);
}

/// The game would start with the old place, and the text would stand in the field as if it counted.
#[gpui_kit::test]
fn no_game_starts_while_a_field_has_no_value(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("valued.bsn", cx);
    wait_until_it_can_run(cx);
    type_in("Position X", "abc", window, cx);
    press(window, keys("cmd-r", "f5"), cx);
    wait_words("The game did not start", cx);
    wait_words(
        "“abc” for Position X is no value. Change it, and run the game again.",
        cx,
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), INN);
    click("show-why", cx);
    wait_id("inspector", cx);
    type_in("Position X", "6", window, cx);
    act(window, "wrensmith::RunGame", cx);
    wait_in_file("x: 6.0", &file, cx);
    wait_without("The game did not start", cx);
}

/// It is the same for a sum without a result, and for what stands in the open field of a colour.
#[gpui_kit::test]
fn no_game_starts_with_half_a_sum_or_a_colour_that_is_none(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("valued.bsn", cx);
    wait_until_it_can_run(cx);
    let says = |typed: &str, name: &str, cx: &mut TestAppContext| {
        act(window, "wrensmith::RunGame", cx);
        wait_words("The game did not start", cx);
        let why = format!("“{typed}” for {name} is no value. Change it, and run the game again.");
        wait_words(&why, cx);
        assert_eq!(fs::read_to_string(&file).unwrap(), INN);
    };
    // The notice would cover the switch, so this one is first.
    for (field, typed, right) in [
        ("How many times as bright", "0", "4"),
        ("Code of the colour", "#12", "#FF0000"),
        ("Red", "999", "255"),
    ] {
        shades::click_named(Role::Button, "Paint, #FF0000", window, cx);
        wait_id("colour-parts", cx);
        if field.starts_with("How") {
            shades::click_named(Role::Switch, "Brighter than white", window, cx);
        }
        type_in(field, typed, window, cx);
        says(typed, "Paint", cx);
        type_in(field, right, window, cx);
        press(window, "escape", cx);
        wait_without("Code of the colour", cx);
        let reason = look(window, cx, |window| window.find_all("refused").len());
        assert_eq!(reason, Some(0), "{field}");
    }
    type_in("Position X", "5/", window, cx);
    says("5/", "Position X", cx);
}

#[gpui_kit::test]
fn closing_the_tab_keeps_the_text_in_a_field(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("valued.bsn", cx);
    type_in("Position X", "5", window, cx);
    wait_words("● valued.bsn", cx);
    click_field("● valued.bsn", window, cx);
    act(window, "panel::CloseTab", cx);
    wait_id("unsaved-question", cx);
    click("save-and-close", cx);
    wait_without("3D view of valued.bsn", cx);
    assert!(fs::read_to_string(&file).unwrap().contains("x: 5.0"));
}

/// The person decides about the text too, and it does not come back by itself.
#[gpui_kit::test]
fn closing_without_saving_gives_the_text_in_a_field_up(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("valued.bsn", cx);
    type_in("Position X", "5", window, cx);
    act(window, "wrensmith::CloseProject", cx);
    wait_id("unsaved-question", cx);
    click("close-without-saving", cx);
    wait_id("projects", cx);
    open_folder(file.ancestors().nth(2).unwrap(), cx);
    wait_words("valued.bsn", cx);
    assert!(!all_words(cx).iter().any(|it| it == NOT_SAVED));
    assert_eq!(fs::read_to_string(&file).unwrap(), INN);
}

#[gpui_kit::test]
fn save_all_takes_the_text_in_a_field_along(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("valued.bsn", cx);
    type_in("Position X", "5", window, cx);
    act(window, "scene::SaveAll", cx);
    wait_in_file("x: 5.0", &file, cx);
    wait_words("valued.bsn is saved", cx);
}

/// The buttons are there for the keys: first the typing, then the scene.
#[gpui_kit::test]
fn the_button_for_undo_takes_the_typing_back_first(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("valued.bsn", cx);
    type_in("Position X", "5", window, cx);
    press(window, "enter", cx);
    wait_words(NOT_SAVED, cx);
    // The one that stands in always says 2, and that comes a moment later.
    wait_so("the value of the engine", cx, |cx| {
        value("Position X", window, cx) == "2"
    });
    type_in("Position X", "6", window, cx);
    click("bar-undo", cx);
    assert_eq!(value("Position X", window, cx), "2");
    assert!(save(&file, window, cx).contains("x: 5.0"));
    click("bar-undo", cx);
    wait_words(NOT_SAVED, cx);
    assert_eq!(save(&file, window, cx), INN);
}

#[gpui_kit::test]
fn closing_the_project_keeps_the_text_in_a_field(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("valued.bsn", cx);
    type_in("Position X", "5", window, cx);
    act(window, "wrensmith::CloseProject", cx);
    wait_id("unsaved-question", cx);
    click("save-and-close", cx);
    wait_id("projects", cx);
    assert!(fs::read_to_string(&file).unwrap().contains("x: 5.0"));
}

#[gpui_kit::test]
fn the_end_of_the_engine_keeps_the_text_in_a_field(cx: &mut TestAppContext) {
    let (desk, file, window) = open("valued.bsn", cx);
    type_in("Position X", "5", window, cx);
    File::create(desk.path("programs/dies")).unwrap();
    starts(&desk).last().unwrap().end();
    wait_id("no-engine", cx);
    wait_words(NOT_SAVED, cx);
    assert!(save(&file, window, cx).contains("x: 5.0"));
}

/// The engine says -4.371139e-8 for Y, as a rotation leaves it behind.
#[gpui_kit::test]
fn a_value_that_nobody_changed_is_not_written(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("valued.bsn", cx);
    click_field("Position Y", window, cx);
    press(window, "tab", cx);
    type_in("Position X", "5", window, cx);
    let text = save(&file, window, cx);
    assert!(text.contains("x: 5.0") && !text.contains("y: -"), "{text}");
    assert!(!text.contains("y: 0.0"), "{text}");
}

/// A text with more than one line has no Tab of its own, or nobody without a mouse gets further.
#[gpui_kit::test]
fn tab_leaves_a_text_in_both_directions(cx: &mut TestAppContext) {
    let (_desk, _file, window) = open("valued.bsn", cx);
    let before = value("Sign", window, cx);
    let has_focus = |cx: &mut TestAppContext| {
        look(window, cx, |window| {
            window.find_by_label("Sign").focused() == Some(true)
        })
    };
    for key in ["tab", "shift-tab"] {
        click_field("Sign", window, cx);
        assert_eq!(has_focus(cx), Some(true));
        press(window, key, cx);
        assert_eq!(has_focus(cx), Some(false), "{key}");
        assert_eq!(value("Sign", window, cx), before, "{key}");
    }
}

#[gpui_kit::test]
fn a_comma_is_a_point(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("valued.bsn", cx);
    type_in("Position X", "1,5", window, cx);
    press(window, "up", cx);
    assert_eq!(value("Position X", window, cx), "2.5");
    for (field, typed, part) in [
        ("Position X", "1,5", "x: 1.5"),
        ("Position X", "1e30", "x: 1e30"),
        ("Rotation Y", "90,5", "y: 0.71018535"),
        ("Rotation Y", "\u{2212}90°", "y: -0.70710677"),
    ] {
        type_in(field, typed, window, cx);
        press(window, "enter", cx);
        wait_words(NOT_SAVED, cx);
        let text = save(&file, window, cx);
        assert!(text.contains(part), "{part}: {text}");
    }
    type_in("Position X", "1.000,5", window, cx);
    press(window, "enter", cx);
    wait_words("This has to be a number", cx);
    assert!(!words(window, cx).iter().any(|it| it == NOT_SAVED));
}

#[gpui_kit::test]
fn a_wrong_value_and_escape_change_nothing(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("valued.bsn", cx);
    type_in("Position X", "-", window, cx);
    press(window, "enter", cx);
    wait_words("This has to be a number", cx);
    assert_eq!(value("Position X", window, cx), "2");
    type_in("Position X", "7", window, cx);
    press(window, "escape", cx);
    assert_eq!(value("Position X", window, cx), "2");
    assert!(!words(window, cx).iter().any(|it| it == NOT_SAVED));
    assert_eq!(fs::read_to_string(&file).unwrap(), INN);
}

fn click_in_the_tree(row: &str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    let at = look(window, cx, |window| {
        row_of(row, window).map(|row| row.bounds().center())
    });
    click_at(window, at.flatten().unwrap(), cx);
}

/// The next thing has the same parts, so it gets the same fields.
#[gpui_kit::test]
fn the_text_in_a_field_stays_with_its_thing(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["valued.bsn"]);
    let file = folder.join("assets/valued.bsn");
    write(&file, &format!("{INN}--\n{}", INN.replace("#Inn", "#Mill"))).unwrap();
    start(&desk, cx);
    let window = open_with_the_tree(&folder, cx);
    activate(window, cx);
    choose("valued.bsn", window, cx);
    wait_for("the picture", cx, draws("valued.bsn"));
    wait_for("the tree", cx, |window| rows_of_the_scene(window).len() > 2);
    click_in_the_tree("Inn", window, cx);
    wait_id("parts", cx);
    type_in("Position X", "5", window, cx);
    click_in_the_tree("Mill", window, cx);
    wait_so("another thing", cx, |cx| {
        value("Position X", window, cx) == "2"
    });
    type_in("Position X", "north", window, cx);
    click_in_the_tree("Inn", window, cx);
    wait_so("the first thing", cx, |cx| {
        value("Position X", window, cx) == "2"
    });
    act(window, "scene::Save", cx);
    wait_in_file("x: 5.0", &file, cx);
    let text = fs::read_to_string(&file).unwrap();
    let (inn, mill) = text.split_once("#Mill").unwrap();
    assert!(inn.contains("x: 5.0") && mill.contains("x: 2.0"), "{text}");
}

#[gpui_kit::test]
fn the_last_of_several_is_shown(cx: &mut TestAppContext) {
    let (_desk, _file, window) = open("several.bsn", cx);
    wait_id("several", cx);
    assert_eq!(value("Name of the thing", window, cx), "Inn");
}

#[gpui_kit::test]
fn without_an_engine_the_values_of_the_file_are_locked(cx: &mut TestAppContext) {
    let (desk, _file, window) = open("valued.bsn", cx);
    File::create(desk.path("programs/dies")).unwrap();
    starts(&desk).last().unwrap().end();
    wait_id("no-engine", cx);
    let fields = look(window, cx, |window| {
        let parts = window.find("inspector").bounds();
        let fields = window.find_all_by_role(Role::TextInput);
        fields
            .iter()
            .any(|it| parts.contains(&it.bounds().center()))
    });
    assert_eq!(fields, Some(false));
    assert!(words(window, cx).iter().any(|it| it.contains("Inn")));
}

#[gpui_kit::test]
fn a_text_that_is_no_value_is_said_before_closing(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("valued.bsn", cx);
    type_in("Position X", "1.000,5", window, cx);
    act(window, "wrensmith::CloseProject", cx);
    wait_id("unsaved-question", cx);
    wait_words("“1.000,5” for Position X is no value", cx);
    // The text is still there to repair.
    click("stay", cx);
    for _ in 0..10 {
        step(cx);
    }
    wait_words("This has to be a number", cx);
    assert!(words(window, cx).iter().any(|it| it == "1.000,5"));
    act(window, "wrensmith::CloseProject", cx);
    wait_id("unsaved-question", cx);
    click("close-without-saving", cx);
    wait_id("projects", cx);
    assert_eq!(fs::read_to_string(&file).unwrap(), INN);
}

/// Opens a thing whose scale needs its neighbours from the 3D view, and that is busy. Position Y is not saved yet.
fn busy(cx: &mut TestAppContext) -> (Desk, PathBuf, AnyWindowHandle) {
    let (desk, folder) = prepare(&["valued.bsn"]);
    let file = folder.join("assets/valued.bsn");
    let text = INN.replace(", scale: glam::Vec3 { x: 1.0, y: 1.0, z: 1.0 }", "");
    write(&file, &text).unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    activate(window, cx);
    choose("valued.bsn", window, cx);
    wait_for("the picture", cx, draws("valued.bsn"));
    click("view", cx);
    wait_id("parts", cx);
    (desk, file, window)
}

/// The answer comes while the question stands, and it is a refusal, because the one that stands in completes no values.
#[gpui_kit::test]
fn an_edit_on_its_way_is_not_lost_by_closing(cx: &mut TestAppContext) {
    for (closes, other_work, key) in [
        ("wrensmith::CloseProject", false, None),
        ("wrensmith::CloseProject", true, Some("enter")),
        ("panel::CloseTab", true, None),
        ("wrensmith::Quit", true, Some("enter")),
    ] {
        let (desk, file, window) = busy(cx);
        if other_work {
            type_in("Position X", "5", window, cx);
            press(window, "enter", cx);
            wait_words(NOT_SAVED, cx);
        }
        click("view", cx);
        step(cx);
        key_down("z", window, cx);
        step(cx);
        type_in("Scale X", "4", window, cx);
        if let Some(key) = key {
            press(window, key, cx);
        }
        if closes == "panel::CloseTab" {
            click_field("● valued.bsn", window, cx);
        }
        act(window, closes, cx);
        wait_words("Without saving, your last change is lost.", cx);
        click("save-and-close", cx);
        wait_words(STILL_OPEN, cx);
        fs::write(desk.path("programs/goes-on"), "").unwrap();
        if closes != "panel::CloseTab" {
            wait_words("The 3D view has to run for this", cx);
        }
        click("save-and-close", cx);
        wait_words("The scene did not take “4” for Scale X", cx);
        assert!(
            !fs::read_to_string(&file).unwrap().contains("5.0"),
            "{closes}"
        );
        click("stay", cx);
        step(cx);
        assert!(cx.windows().contains(&window), "{closes}");
        if other_work {
            assert!(save(&file, window, cx).contains("x: 5.0"), "{closes}");
        }
        act(window, "wrensmith::CloseWindow", cx);
        wait_so("the window", cx, |cx| !cx.windows().contains(&window));
    }
}

/// Where each part of the inspector with a name stands, apart from the buttons that bring a value back.
pub(super) fn places(
    window: AnyWindowHandle,
    cx: &mut TestAppContext,
) -> Vec<(String, Bounds<Pixels>)> {
    let places = look(window, cx, |window| {
        let panel = window.find("parts").bounds();
        let all = window.elements();
        let named = all
            .iter()
            .filter_map(|it| Some((it.label()?.to_owned(), it.bounds())));
        let is_part = |(name, place): &(String, Bounds<Pixels>)| {
            (panel.left()..=panel.right()).contains(&place.center().x)
                && !name.starts_with("Let ")
                && name.parse::<f64>().is_err()
        };
        named.filter(is_part).collect()
    });
    places.unwrap()
}

/// Only the width of the panel and the size of the text move something.
#[gpui_kit::test]
fn a_change_moves_nothing(cx: &mut TestAppContext) {
    // Windows and Linux have a row of menus in the window, which takes room.
    cx.set_global(Menus::new(OperatingSystem::Linux));
    let (desk, _, window) = open("valued.bsn", cx);
    // A narrow window has room for one side.
    act(window, "panel::ToggleLeftSide", cx);
    for (width, height, text) in [
        (1440., 900., 100),
        (800., 500., 100),
        // Windows and Linux have their menus in the window, and the rooms have to be in sight there too.
        (1440., 1000., 200),
        (800., 500., 200),
    ] {
        size_text(text, &desk, window, cx);
        cx.simulate_window_resize(window, size(px(width), px(height)));
        for _ in 0..3 {
            step(cx);
        }
        let back = "Let Position be as at the start";
        let has_back = |cx: &mut TestAppContext| words(window, cx).iter().any(|it| it == back);
        let what = format!("{width} by {height}, text at {text}%");
        click_field("Position X", window, cx);
        assert!(has_back(cx));
        let changed = places(window, cx);
        let height_of = |name: &str| {
            let mut all = changed.iter();
            all.find(|(it, _)| it == name).unwrap().1.size.height
        };
        // A title that breaks moves the first fields out of the smallest window.
        assert_eq!(height_of("Transform"), height_of("House"), "{what}");
        let fields = [
            "Position X",
            "Position Y",
            "Position Z",
            "Rotation X",
            "Scale X",
        ];
        for field in fields {
            assert!(
                changed.iter().any(|(name, _)| name == field),
                "{field}: {changed:?}"
            );
        }
        click_field(back, window, cx);
        wait_without(back, cx);
        assert_eq!(places(window, cx), changed, "brought back, {what}");
        type_in("Position X", "-123.456", window, cx);
        // When the click misses the field, nothing moves either.
        assert_eq!(value("Position X", window, cx), "-123.456", "{what}");
        assert_eq!(places(window, cx), changed, "while typing, {what}");
        press(window, "escape", cx);
        // The one that stands in completes no value, so the old one has to be there before the next.
        // In the smallest window a button of the tools stands in the middle of the view.
        let view = look(window, cx, |window| window.find("view").bounds()).unwrap();
        let below = Point::new(view.center().x, view.bottom() - px(10.));
        click_at(window, below, cx);
        act(window, "input::Undo", cx);
        wait_words(back, cx);
        type_in("Position X", "5", window, cx);
        assert_eq!(value("Position X", window, cx), "5", "{what}");
        press(window, "enter", cx);
        for _ in 0..10 {
            step(cx);
        }
        assert_eq!(places(window, cx), changed, "after Enter, {what}");

        // A single number goes from unchanged to changed. It lies further down than a low window shows.
        if height > 600. {
            let back = "Let Rooms be as at the start";
            click_field(back, window, cx);
            wait_without(back, cx);
            let rooms = places(window, cx);
            type_in("Rooms", "4", window, cx);
            press(window, "enter", cx);
            wait_words(back, cx);
            assert_eq!(places(window, cx), rooms, "the rooms, {what}");
        }
        click_field("Position X", window, cx);
        let changed = places(window, cx);
        type_in("Position X", "1.000,5", window, cx);
        press(window, "enter", cx);
        wait_id("refused", cx);
        let wrong = places(window, cx);
        for (name, place) in &changed {
            if name.starts_with("Position") {
                assert!(wrong.contains(&(name.clone(), *place)), "{name}, {what}");
            }
        }
        press(window, "escape", cx);
        wait_so("no mistake", cx, |cx| {
            let all = look(window, cx, |window| window.try_find("refused").is_some());
            all == Some(false)
        });
        assert_eq!(places(window, cx), changed, "after Escape, {what}");
    }
}

/// Redo in the bar brings the typing back, as the keys do.
#[gpui_kit::test]
fn the_button_for_redo_brings_the_typing_back(cx: &mut TestAppContext) {
    let is_off = |window, cx: &mut TestAppContext| {
        look(window, cx, |window| {
            window.find("bar-redo").disabled() == Some(true)
        })
        .unwrap()
    };
    let (_desk, _file, window) = open("valued.bsn", cx);
    type_in("Position X", "5", window, cx);
    assert!(is_off(window, cx), "nothing was taken back");
    click("bar-undo", cx);
    assert_eq!(value("Position X", window, cx), "2");
    assert!(!is_off(window, cx));
    click("bar-redo", cx);
    assert_eq!(value("Position X", window, cx), "5");
    assert!(is_off(window, cx), "it is all there again");
}
