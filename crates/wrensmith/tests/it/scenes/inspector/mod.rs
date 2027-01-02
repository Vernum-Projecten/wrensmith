// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The inspector beside the view (SCN-4). The engine that stands in says the same about the thing after each edit,
//! so the file shows what an edit did.

mod dragged;

use super::kept::wait_without;
use super::*;
use crate::drawn::Drawn;
use gpui_kit::test::{ElementSnapshot, TestEventExt};
use gpui_kit::{Bounds, OperatingSystem, Pixels, Point, px};
use wrensmith::menus::Menus;

const NOT_SAVED: &str = "valued.bsn, Not saved yet";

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
fn type_in(field: &str, text: &str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    click_field(field, window, cx);
    press(window, keys("cmd-a", "ctrl-a"), cx);
    cx.update_window(window, |_, window, cx| window.input(text, cx))
        .unwrap();
    cx.run_until_parked();
}

fn value(field: &str, window: AnyWindowHandle, cx: &mut TestAppContext) -> String {
    let value = look(window, cx, |window| {
        let field = window.find_by_label(field);
        let number = field.numeric_value().map(|number| number.to_string());
        number.or_else(|| field.value().map(ToOwned::to_owned))
    });
    value.flatten().unwrap_or_default()
}

fn save(file: &Path, window: AnyWindowHandle, cx: &mut TestAppContext) -> String {
    act(window, "scene::Save", cx);
    wait_without(NOT_SAVED, cx);
    fs::read_to_string(file).unwrap()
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
    wait_so(part, cx, |cx| {
        all_words(cx).iter().any(|it| it == NOT_SAVED)
    });
    let text = save(file, window, cx);
    assert!(text.contains(part), "{part}: {text}");
    click("bar-undo", cx);
    wait_words(NOT_SAVED, cx);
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
fn save_takes_the_text_in_a_field_along(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("valued.bsn", cx);
    type_in("Position X", "5", window, cx);
    press(window, keys("cmd-s", "ctrl-s"), cx);
    wait_in_file("x: 5.0", &file, cx);
    wait_words("valued.bsn is saved", cx);
    type_in("Position X", "6", window, cx);
    click("bar-save", cx);
    wait_in_file("x: 6.0", &file, cx);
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
        let rows = window.find_all_by_role(Role::TreeItem);
        let row = rows.iter().find(|it| it.label() == Some(row));
        row.map(|it| it.bounds().center())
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
    wait_for("the tree", cx, |window| {
        window.find_all_by_role(Role::TreeItem).len() > 2
    });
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
const STILL_OPEN: &str = "Nothing closed, because the change is still on its way.";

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
