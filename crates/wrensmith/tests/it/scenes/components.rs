// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The window "Add component" (SCN-8).

use super::kept::wait_without;
use super::tree::click_row;
use super::*;
use crate::library::wait_gone;

const LAMP: &str = "#Post
bevy_light::point_light::PointLight
--
#Viewer
bevy_camera::components::Camera3d
--
#Map
bevy_camera::components::Camera3d
";

/// Opens the scene and selects its first thing.
fn select(cx: &mut TestAppContext) -> (Desk, PathBuf, AnyWindowHandle) {
    select_in(LAMP, cx)
}

fn select_in(text: &str, cx: &mut TestAppContext) -> (Desk, PathBuf, AnyWindowHandle) {
    let (desk, folder) = prepare(&["valued.bsn"]);
    let file = folder.join("assets/valued.bsn");
    write(&file, text).unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    activate(window, cx);
    go_on_in("valued.bsn", window, cx);
    (desk, file, window)
}

fn type_keys(typed: &str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    for key in typed.chars() {
        press(window, &key.to_string(), cx);
    }
}

fn save(file: &Path, window: AnyWindowHandle, cx: &mut TestAppContext) -> String {
    wait_words("valued.bsn, Not saved yet", cx);
    press(window, keys("cmd-s", "ctrl-s"), cx);
    wait_without("Not saved yet", cx);
    fs::read_to_string(file).unwrap()
}

#[gpui_kit::test]
fn a_component_is_found_by_its_name_in_bevy_and_is_one_step_to_undo(cx: &mut TestAppContext) {
    let (_desk, file, window) = select(cx);
    click("add-component-button", cx);
    wait_words("What should Post get?", cx);
    read(cx);
    let light = look(window, cx, |window| window.find_by_label("Light").bounds());
    let light = light.unwrap().center();
    click_at(window, light, cx);
    // The keyboard is in the list again.
    wait_words("Lamp, PointLight", cx);
    let card = |cx: &mut TestAppContext| {
        look(window, cx, |window| window.find("about-part").bounds()).unwrap()
    };
    let before = card(cx);
    type_keys("fogvolume", window, cx);
    wait_words("Fog inside a box.", cx);
    assert_eq!(card(cx), before, "typing moved the window");
    // The groups stay beside what was found, and one of them ends the search.
    click_at(window, light, cx);
    wait_words("Lamp, PointLight", cx);
    type_keys("fogvolume", window, cx);
    wait_words("Fog inside a box.", cx);
    wait_words("Brings along: Shown, Transform", cx);
    press(window, "enter", cx);
    let text = save(&file, window, cx);
    let post = text.split("--").next().unwrap();
    assert!(post.contains("bevy_light::volumetric::FogVolume"), "{text}");
    press(window, keys("cmd-z", "ctrl-z"), cx);
    assert_eq!(save(&file, window, cx), LAMP);
    // The next time it stands in front.
    act(window, "scene::AddComponent", cx);
    wait_words("Used lately", cx);
    wait_words("Fog in an area, FogVolume", cx);
    press(window, "enter", cx);
    assert!(save(&file, window, cx).contains("FogVolume"));
}

/// The window leaves out no component that our list of Bevy offers, and each stands in its group.
#[gpui_kit::test]
fn every_component_of_the_list_stands_in_its_group(cx: &mut TestAppContext) {
    let list = include_str!("../../../../../data/bevy/parts.toml");
    let list: toml::Table = toml::from_str(list).unwrap();
    let parts = list["part"].as_table().unwrap().values();
    let offered: Vec<_> = parts
        .filter(|part| part["use"].as_str() == Some("add"))
        .map(|part| ["group", "name"].map(|key| part[key].as_str().unwrap()))
        .collect();
    assert!(offered.len() > 150, "{}", offered.len());
    let (_desk, _file, window) = select(cx);
    act(window, "scene::AddComponent", cx);
    wait_id("add-component", cx);
    read(cx);
    let groups = list["groups"].as_array().unwrap().iter();
    for [group, title] in groups.map(|group| [0, 1].map(|at| group[at].as_str().unwrap())) {
        let of_group = offered.iter().filter(|part| part[0] == group);
        let mut missing: Vec<_> = of_group.map(|[_, name]| format!("{name}, ")).collect();
        if missing.is_empty() {
            continue;
        }
        let place = look(window, cx, |window| {
            let all = window.elements();
            let title = all.iter().rfind(|it| it.label() == Some(title))?;
            Some(title.bounds().center())
        });
        click_at(window, place.flatten().unwrap(), cx);
        wait_so(title, cx, |cx| {
            let shown = words(window, cx);
            shown
                .iter()
                .any(|row| missing.iter().any(|name| row.starts_with(name)))
        });
        // Only the rows that have room are there, so the arrow keys go through all of them.
        for _ in 0..=missing.len() {
            let shown = words(window, cx);
            missing.retain(|name| !shown.iter().any(|row| row.starts_with(name)));
            if missing.is_empty() {
                break;
            }
            press(window, "down", cx);
        }
        assert_eq!(missing, [""; 0], "{group}");
    }
}

/// The feature stands in the file of the game before the component comes, and stays: a saved scene or the code of the
/// game can need it.
#[gpui_kit::test]
fn what_the_game_needs_for_a_component_comes_with_it_and_stays(cx: &mut TestAppContext) {
    let (_desk, file, window) = select(cx);
    let game = manifest_of(&file);
    let before = fs::read_to_string(&game).unwrap();
    act(window, "scene::AddComponent", cx);
    wait_id("add-component", cx);
    type_keys("rectlight", window, cx);
    wait_words("Your game needs more of Bevy for it", cx);
    press(window, "enter", cx);
    wait_words("features = [\"area_light_luts\"]", cx);
    wait_words("These lines stay when you undo.", cx);
    assert_eq!(fs::read_to_string(&game).unwrap(), before);
    click("add-it", cx);
    assert!(save(&file, window, cx).contains("RectLight"));
    let after = fs::read_to_string(&game).unwrap();
    assert!(after.contains("\"area_light_luts\""), "{after}");
    press(window, keys("cmd-z", "ctrl-z"), cx);
    assert_eq!(save(&file, window, cx), LAMP);
    press(window, keys("cmd-shift-z", "ctrl-y"), cx);
    assert!(save(&file, window, cx).contains("RectLight"));
    assert_eq!(fs::read_to_string(&game).unwrap(), after);
    // The line is there from the first time, so nothing is asked.
    press(window, keys("cmd-z", "ctrl-z"), cx);
    assert_eq!(save(&file, window, cx), LAMP);
    act(window, "scene::AddComponent", cx);
    wait_id("add-component", cx);
    type_keys("rectlight", window, cx);
    wait_words("Light from a", cx);
    press(window, "enter", cx);
    wait_gone("add-component", window, cx);
    assert!(save(&file, window, cx).contains("RectLight"));
    assert_eq!(fs::read_to_string(&game).unwrap(), after);
}

/// The app reads the file of the game first, and the project closes meanwhile.
#[gpui_kit::test]
fn closing_waits_for_a_component_while_the_game_is_read(cx: &mut TestAppContext) {
    let (desk, file, window) = select(cx);
    let add = |cx: &mut TestAppContext| {
        act(window, "scene::AddComponent", cx);
        wait_id("add-component", cx);
        type_keys("rectlight", window, cx);
        wait_words("Light from a", cx);
        press(window, "enter", cx);
    };
    // The first time brings the line for the game.
    add(cx);
    click("add-it", cx);
    assert!(save(&file, window, cx).contains("RectLight"));
    press(window, keys("cmd-z", "ctrl-z"), cx);
    assert_eq!(save(&file, window, cx), LAMP);

    write(&desk.path("silent"), "").unwrap();
    add(cx);
    act(window, "wrensmith::CloseProject", cx);
    wait_words(
        "Without saving, the component that you added in valued.bsn is lost.",
        cx,
    );
    fs::remove_file(desk.path("silent")).unwrap();
    save_and_close(cx);
    assert!(fs::read_to_string(&file).unwrap().contains("RectLight"));
}

/// The disk of the game takes long, and nothing else in the window would say so.
#[gpui_kit::test]
fn a_component_that_waits_for_the_file_of_the_game_stands_in_the_list(cx: &mut TestAppContext) {
    let (desk, file, window) = select(cx);
    act(window, "scene::AddComponent", cx);
    wait_id("add-component", cx);
    type_keys("rectlight", window, cx);
    wait_words("Your game needs more of Bevy for it", cx);
    press(window, "enter", cx);
    wait_id("add-it", cx);
    write(&desk.path("silent"), "").unwrap();
    click("add-it", cx);
    act(window, "wrensmith::ShowBackgroundWork", cx);
    wait_words("Changing valued.bsn", cx);
    fs::remove_file(desk.path("silent")).unwrap();
    wait_words("valued.bsn is changed", cx);
    press(window, "escape", cx);
    assert!(save(&file, window, cx).contains("RectLight"));
}

fn manifest_of(file: &Path) -> PathBuf {
    file.ancestors().nth(2).unwrap().join("Cargo.toml")
}

fn wait_file(file: &Path, what: impl Fn(&str) -> bool + 'static, cx: &mut TestAppContext) {
    let file = file.to_owned();
    wait_so("the file of the game", cx, move |_| {
        what(&fs::read_to_string(&file).unwrap())
    });
}

/// Opens a scene, and selects its first thing.
fn go_on_in(scene: &str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    choose(scene, window, cx);
    wait_for("the picture", cx, draws(scene));
    click("view", cx);
    wait_id("parts", cx);
}

fn with_library(rest: &str, game: &Path) -> String {
    let git = "https://github.com/Vernum-Projecten/wrensmith";
    let line = format!("[dependencies]\nwrensmith_loader = {{ git = \"{git}\", {rest} }}\n");
    let text = fs::read_to_string(game).unwrap();
    text.replace("[dependencies]\n", &line)
}

/// The library in the game reads the part only with its feature. Both lines come in one question.
#[gpui_kit::test]
fn a_component_that_the_game_cannot_read_turns_its_library_on(cx: &mut TestAppContext) {
    let (_desk, file, window) = select(cx);
    let game = manifest_of(&file);
    let now = env!("CARGO_PKG_VERSION");
    let before = with_library(&format!("tag = \"v{now}\""), &game);
    write(&game, &before).unwrap();
    act(window, "scene::AddComponent", cx);
    wait_id("add-component", cx);
    type_keys("freecamera", window, cx);
    wait_words("Camera that flies", cx);
    press(window, "enter", cx);
    // The new line and the table that it is in.
    let new = format!("tag = \"v{now}\", features = [\"free_camera\"]");
    wait_words(&new, cx);
    wait_words("[dependencies]", cx);
    wait_words("Your game needs this too", cx);
    assert_eq!(fs::read_to_string(&game).unwrap(), before);
    click("add-it", cx);
    assert!(save(&file, window, cx).contains("free_camera::FreeCamera"));
    let after = fs::read_to_string(&game).unwrap();
    assert!(after.contains(&new), "{after}");
    assert_eq!(after.matches("\"free_camera\"").count(), 2, "{after}");
}

/// An older library does not have the part, so the question leads to the newer one and writes nothing itself.
#[gpui_kit::test]
fn an_older_library_comes_before_the_component(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["valued.bsn"]);
    let file = folder.join("assets/valued.bsn");
    write(&file, LAMP).unwrap();
    let game = folder.join("Cargo.toml");
    let before = with_library("tag = \"v0.0.9\"", &game);
    write(&game, &before).unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    activate(window, cx);
    go_on_in("valued.bsn", window, cx);
    act(window, "scene::AddComponent", cx);
    wait_id("add-component", cx);
    type_keys("freecamera", window, cx);
    wait_words("Camera that flies", cx);
    press(window, "enter", cx);
    wait_words(
        "Use the newer library first, and then add the component.",
        cx,
    );
    click("see-the-library", cx);
    wait_words("Use the newer Wrensmith library in this game?", cx);
    assert_eq!(fs::read_to_string(&game).unwrap(), before);
    assert_eq!(fs::read_to_string(&file).unwrap(), LAMP);
}

/// The line of a person stays, and the question says what they do.
#[gpui_kit::test]
fn a_library_of_the_person_is_theirs_to_change(cx: &mut TestAppContext) {
    let (_desk, file, window) = select(cx);
    let game = manifest_of(&file);
    let own = with_library("branch = \"main\"", &game);
    write(&game, &own).unwrap();
    act(window, "scene::AddComponent", cx);
    wait_id("add-component", cx);
    type_keys("freecamera", window, cx);
    press(window, "enter", cx);
    wait_words("cargo add bevy --features free_camera", cx);
    wait_words("Turn on free_camera there.", cx);
    let now = env!("CARGO_PKG_VERSION");
    wait_words(
        &format!("tag = \"v{now}\", features = [\"free_camera\"]"),
        cx,
    );
    click("add-it", cx);
    assert!(save(&file, window, cx).contains("free_camera::FreeCamera"));
    assert_eq!(fs::read_to_string(&game).unwrap(), own);
}

/// Selects the first thing and the next ones in the tree.
fn select_things(
    text: &str,
    count: usize,
    cx: &mut TestAppContext,
) -> (Desk, PathBuf, AnyWindowHandle) {
    let (desk, folder) = prepare(&["valued.bsn"]);
    let file = folder.join("assets/valued.bsn");
    write(&file, text).unwrap();
    start(&desk, cx);
    let window = open_with_the_tree(&folder, cx);
    activate(window, cx);
    choose("valued.bsn", window, cx);
    wait_for("the picture", cx, draws("valued.bsn"));
    let first = |window: &Window| {
        let rows = window.find_all_by_role(Role::TreeItem);
        let row = rows.iter().find(|row| row.label() == Some("Post"));
        row.map(|row| row.bounds().center())
    };
    wait_for("the tree", cx, move |window| first(window).is_some());
    let row = look(window, cx, first).flatten().unwrap();
    click_at(window, row, cx);
    for _ in 1..count {
        press(window, "shift-down", cx);
    }
    wait_for("the selection", cx, move |window| {
        let rows = window.find_all_by_role(Role::TreeItem);
        rows.iter()
            .filter(|row| row.selected() == Some(true))
            .count()
            == count
    });
    (desk, file, window)
}

#[gpui_kit::test]
fn all_that_is_selected_gets_the_component_in_one_step(cx: &mut TestAppContext) {
    let fog = "bevy_light::volumetric::FogVolume";
    let text = format!("#Post\n--\n#Viewer\nbevy_camera::components::Camera3d\n--\n#Fog\n{fog}\n");
    let (_desk, file, window) = select_things(&text, 3, cx);
    act(window, "scene::AddComponent", cx);
    wait_words("What should these 3 things get?", cx);
    type_keys("bloom", window, cx);
    wait_words("2 of them are no cameras and do not get it.", cx);
    for _ in 0.."bloom".len() {
        press(window, "backspace", cx);
    }
    type_keys("fogvolume", window, cx);
    wait_words("1 of them has it already and stays as it is.", cx);
    press(window, "enter", cx);
    let save = |cx: &mut TestAppContext| {
        wait_words("● valued.bsn", cx);
        press(window, keys("cmd-s", "ctrl-s"), cx);
        wait_without("● valued.bsn", cx);
        fs::read_to_string(&file).unwrap()
    };
    let now = save(cx);
    for part in now.split("--") {
        assert_eq!(part.matches(fog).count(), 1, "{now}");
    }
    press(window, keys("cmd-z", "ctrl-z"), cx);
    assert_eq!(save(cx), text);
}

/// The window comes after an answer of the desk, and a second press in the meantime opens no second one.
#[gpui_kit::test]
fn two_presses_open_one_window(cx: &mut TestAppContext) {
    let (_desk, _file, window) = select(cx);
    let twice = |cx: &mut TestAppContext| {
        cx.update_window(window, |_, window, cx| {
            for _ in 0..2 {
                let action = cx.build_action("scene::AddComponent", None).unwrap();
                window.dispatch_action(action, cx);
            }
        })
        .unwrap();
    };
    twice(cx);
    wait_id("add-component", cx);
    read(cx);
    let count = |cx: &mut TestAppContext| {
        look(window, cx, |window| window.find_all("add-component").len()).unwrap()
    };
    assert_eq!(count(cx), 1);
    press(window, "escape", cx);
    wait_so("the end of the window", cx, move |cx| count(cx) == 0);
    // The next press opens it again.
    act(window, "scene::AddComponent", cx);
    wait_id("add-component", cx);
}

/// The 3D view draws something large and answers nothing. The window does not wait for it.
#[gpui_kit::test]
fn a_busy_view_holds_up_no_component(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["busy.bsn"]);
    let file = folder.join("assets/busy.bsn");
    write(&file, LAMP).unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    activate(window, cx);
    choose("busy.bsn", window, cx);
    wait_for("the picture", cx, draws("busy.bsn"));
    click("view", cx);
    wait_so("a thing that is selected", cx, move |cx| {
        cx.update_window(window, |_, window, cx| {
            let action = cx.build_action("scene::AddComponent", None).unwrap();
            window.is_action_available(action.as_ref(), cx)
        })
        .unwrap()
    });
    act(window, "scene::AddComponent", cx);
    wait_id("add-component", cx);
    type_keys("fogvolume", window, cx);
    wait_words("Fog inside a box.", cx);
    press(window, "enter", cx);
    wait_words("busy.bsn, Not saved yet", cx);
    press(window, keys("cmd-s", "ctrl-s"), cx);
    wait_without("Not saved yet", cx);
    assert!(fs::read_to_string(&file).unwrap().contains("FogVolume"));
}

fn has_row(name: &str, window: &Window) -> bool {
    let rows = window.find_all_by_role(Role::TreeItem);
    rows.iter().any(|row| row.label() == Some(name))
}

/// The view says what was clicked on a moment later, and the window is for that and not for the one before.
#[gpui_kit::test]
fn a_component_goes_to_what_a_click_chose_also_when_the_view_is_busy(cx: &mut TestAppContext) {
    let open = |scene: &str, cx: &mut TestAppContext| {
        let (desk, folder) = prepare(&[scene]);
        write(&folder.join("assets").join(scene), LAMP).unwrap();
        start(&desk, cx);
        let window = open_with_the_tree(&folder, cx);
        activate(window, cx);
        choose(scene, window, cx);
        wait_for("the picture", cx, draws(scene));
        wait_for("the tree", cx, |it| has_row("Viewer", it));
        click_row("Viewer", Modifiers::default(), window, cx);
        click("view", cx);
        act(window, "scene::AddComponent", cx);
        (desk, window)
    };
    let (_desk, _window) = open("lazy.bsn", cx);
    wait_words("What should Post get?", cx);

    let mut cx = cx.new_app();
    let (_desk, window) = open("numb.bsn", &mut cx);
    wait_words(
        "The 3D view was too busy to say what you clicked on",
        &mut cx,
    );
    let all = look(window, &mut cx, |it| it.find_all("add-component").len());
    assert_eq!(all, Some(0));
}

/// The inspector has the file at once, so nobody adds a component twice. The values come when the view has time.
#[gpui_kit::test]
fn a_new_component_stands_in_the_inspector_while_the_view_is_busy(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["blank.bsn"]);
    let text = format!("{LAMP}--\n#Inner\n@\"inner.bsn\"\n");
    write(&folder.join("assets/blank.bsn"), &text).unwrap();
    start(&desk, cx);
    let window = open_with_the_tree(&folder, cx);
    activate(window, cx);
    go_on_in("blank.bsn", window, cx);
    act(window, "scene::AddComponent", cx);
    wait_id("add-component", cx);
    type_keys("fogvolume", window, cx);
    wait_words("Fog inside a box.", cx);
    press(window, "enter", cx);
    let fog = "bevy_light::volumetric::FogVolume";
    wait_id(fog, cx);
    // What was there stays, with its values.
    wait_id("value-translation", cx);
    press(window, keys("cmd-z", "ctrl-z"), cx);
    wait_so("the end of the component", cx, move |cx| {
        look(window, cx, |it| it.find_all(fog).is_empty()) == Some(true)
    });
    // Nothing is known yet of another thing.
    wait_for("the tree", cx, |it| has_row("Viewer", it));
    click_row("Viewer", Modifiers::default(), window, cx);
    wait_id("parts-coming", cx);
    wait_id("bevy_camera::components::Camera3d", cx);
    wait_words("The 3D view is busy. The values come when it is done.", cx);
    // All of this one comes from another scene, and it still says so.
    click_row("Inner", Modifiers::default(), window, cx);
    wait_id("coming", cx);
}

#[gpui_kit::test]
fn a_thing_that_went_in_the_meantime_gets_nothing_and_the_app_says_it(cx: &mut TestAppContext) {
    let (_desk, _file, window) = select(cx);
    cx.update_window(window, |_, window, cx| {
        for name in ["scene::Delete", "scene::AddComponent"] {
            let action = cx.build_action(name, None).unwrap();
            window.dispatch_action(action, cx);
        }
    })
    .unwrap();
    wait_words("There is nothing to add to", cx);
}

/// In the smallest window with the largest text, the keyboard alone reaches every word and both buttons.
#[gpui_kit::test]
fn the_keyboard_reaches_everything_in_the_smallest_window(cx: &mut TestAppContext) {
    let (_desk, file, window) = select(cx);
    let game = manifest_of(&file);
    for _ in 0..12 {
        act(window, "wrensmith::Larger", cx);
    }
    VisualTestContext::from_window(window, cx).simulate_resize(size(px(800.), px(500.)));
    step(cx);
    act(window, "scene::AddComponent", cx);
    wait_id("add-component", cx);
    type_keys("rectlight", window, cx);
    wait_words("Your game needs more of Bevy for it", cx);
    read(cx);
    let is_seen = |inner: &'static str, outer: &'static str| {
        move |window: &Window| {
            let (inner, outer) = (window.find_all(inner), window.find_all(outer));
            let (Some(inner), Some(outer)) = (inner.first(), outer.first()) else {
                return false;
            };
            let (inner, outer) = (inner.bounds(), outer.bounds());
            inner.bottom() <= outer.bottom() + px(1.) && inner.top() >= outer.top() - px(1.)
        }
    };
    let needs = is_seen("needs", "about-part");
    assert_eq!(look(window, cx, needs), Some(false), "it has room for all");
    for _ in 0..6 {
        press(window, "pagedown", cx);
    }
    wait_for("the last words", cx, is_seen("needs", "about-part"));
    press(window, "enter", cx);
    wait_id("add-component-question", cx);
    read(cx);
    // Enter agrees to nothing before the change was there to read.
    press(window, "enter", cx);
    let adds = is_seen("add-it", "add-component-question");
    assert_eq!(
        look(window, cx, adds),
        Some(false),
        "the button hides the change"
    );
    for _ in 0..12 {
        press(window, "pagedown", cx);
    }
    wait_for(
        "the buttons",
        cx,
        is_seen("add-it", "add-component-question"),
    );
    press(window, "tab", cx);
    press(window, "tab", cx);
    press(window, "enter", cx);
    wait_file(&game, |text| text.contains("area_light_luts"), cx);
}

const SKY: &str = "bevy_light::atmosphere::Atmosphere";
const SKY_ON_CAMERA: &str = "bevy_pbr::atmosphere::AtmosphereSettings";

/// The whole sky is one step: the thing, the sun, what both cameras need and the line of the game.
#[gpui_kit::test]
fn a_sky_comes_as_a_whole_and_there_is_one(cx: &mut TestAppContext) {
    let (_desk, file, window) = select(cx);
    let game = file.ancestors().nth(2).unwrap().join("Cargo.toml");
    let now = env!("CARGO_PKG_VERSION");
    let before = with_library(&format!("tag = \"v{now}\""), &game);
    write(&game, &before).unwrap();
    let add = |what: &str, cx: &mut TestAppContext| {
        act(window, "scene::Add", cx);
        wait_id("add", cx);
        type_keys(what, window, cx);
        press(window, "enter", cx);
    };
    add("sky", cx);
    wait_words("features = [\"bevy_light\", \"bevy_pbr\"]", cx);
    click("add-it", cx);
    let text = save(&file, window, cx);
    assert!(text.contains(&format!("#Sky {SKY}\n--\n#Sun")), "{text}");
    assert_eq!(text.matches(SKY_ON_CAMERA).count(), 2, "{text}");
    let after = fs::read_to_string(&game).unwrap();
    assert!(after.contains("\"bevy_light\", \"bevy_pbr\""), "{after}");
    // A camera that comes later shows it too.
    add("camera", cx);
    let text = save(&file, window, cx);
    assert_eq!(text.matches(SKY_ON_CAMERA).count(), 3, "{text}");
    press(window, keys("cmd-z", "ctrl-z"), cx);
    assert_eq!(save(&file, window, cx).matches("Camera3d").count(), 2);
    // A second one leads to the first, also as a component of something that stands in the scene.
    add("sky", cx);
    wait_words("This scene has a sky already", cx);
    assert_eq!(fs::read_to_string(&file).unwrap().matches(SKY).count(), 1);
    press(window, keys("cmd-z", "ctrl-z"), cx);
    assert_eq!(save(&file, window, cx), LAMP);
    assert_eq!(fs::read_to_string(&game).unwrap(), after);
}

/// Chooses the sky in the window "Add component".
fn add_the_sky(window: AnyWindowHandle, cx: &mut TestAppContext) {
    act(window, "scene::AddComponent", cx);
    wait_id("add-component", cx);
    type_keys("atmosphere", window, cx);
    wait_words("Sky of real air", cx);
    press(window, "enter", cx);
}

/// The sky is the middle of the planet. A light brings a place of its own that stands in no file.
#[gpui_kit::test]
fn a_thing_that_stands_in_the_scene_gets_no_sky(cx: &mut TestAppContext) {
    let post = "#Post\nbevy_light::point_light::PointLight\n";
    let (_desk, file, window) = select_in(post, cx);
    add_the_sky(window, cx);
    wait_words("No camera shows the sky yet", cx);
    let text = save(&file, window, cx);
    assert!(text.starts_with(&format!("{post}--\n#Sky {SKY}")), "{text}");
}

#[gpui_kit::test]
fn a_sky_in_another_scene_is_the_only_one(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["valued.bsn"]);
    let file = folder.join("assets/valued.bsn");
    write(&folder.join("assets/air.bsn"), &format!("#Air\n{SKY}\n")).unwrap();
    write(&folder.join("assets/world.bsn"), "#World\n:\"air.bsn\"\n").unwrap();
    write(&file, &format!("{LAMP}--\n#Around\n:\"world.bsn\"\n")).unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    activate(window, cx);
    go_on_in("valued.bsn", window, cx);
    add_the_sky(window, cx);
    wait_words("It is in another scene that stands in this one", cx);
    let text = save(&file, window, cx);
    assert!(!text.contains(SKY), "{text}");
    assert_eq!(text.matches(SKY_ON_CAMERA).count(), 2, "{text}");
}

/// A thing that becomes a camera shows the sky that the scene has, in the same step.
#[gpui_kit::test]
fn a_component_that_makes_a_camera_brings_what_the_sky_needs(cx: &mut TestAppContext) {
    let weapon = "bevy_camera::components::Camera3d\nbevy_camera::camera::Camera { order: 1 }";
    let before = format!("#Post\n--\n#Sky\n{SKY}\n--\n#Weapon\n{weapon}\n");
    let (_desk, file, window) = select_in(&before, cx);
    act(window, "scene::AddComponent", cx);
    wait_id("add-component", cx);
    type_keys("camera3d", window, cx);
    wait_words("Camera for 3D", cx);
    press(window, "enter", cx);
    let text = save(&file, window, cx);
    assert!(text.contains(weapon), "{text}");
    let post = text.split("--").next().unwrap();
    assert_eq!(post.matches(SKY_ON_CAMERA).count(), 1, "{text}");
    assert_eq!(text.matches(SKY_ON_CAMERA).count(), 1, "{text}");
    press(window, keys("cmd-z", "ctrl-z"), cx);
    assert_eq!(save(&file, window, cx), before);
}

#[gpui_kit::test]
fn a_component_of_a_camera_asks_which_one_gets_it(cx: &mut TestAppContext) {
    let (_desk, file, window) = select(cx);
    act(window, "scene::AddComponent", cx);
    wait_id("add-component", cx);
    type_keys("bloom", window, cx);
    wait_words("It belongs on a camera", cx);
    press(window, "enter", cx);
    wait_id("add-component-question", cx);
    wait_words("Viewer", cx);
    // The dialog moves while it comes.
    read(cx);
    let map = look(window, cx, |window| {
        window.find(("camera", 1_usize)).bounds()
    });
    click_at(window, map.unwrap().center(), cx);
    click("add-it", cx);
    let text = save(&file, window, cx);
    let map = text.split("--").nth(2).unwrap();
    assert!(
        map.contains("bevy_post_process::bloom::settings::Bloom"),
        "{text}"
    );
    assert_eq!(text.matches("Bloom").count(), 1, "{text}");
}

/// A camera that has the part already is no choice.
#[gpui_kit::test]
fn a_camera_that_has_the_component_is_not_offered(cx: &mut TestAppContext) {
    let bloom = "bevy_post_process::bloom::settings::Bloom";
    let text = LAMP.replace("#Viewer\n", &format!("#Viewer\n{bloom}\n"));
    let (_desk, file, window) = select_in(&text, cx);
    let ask = |cx: &mut TestAppContext| {
        act(window, "scene::AddComponent", cx);
        wait_id("add-component", cx);
        type_keys("bloom", window, cx);
        press(window, "enter", cx);
        wait_id("add-component-question", cx);
        read(cx);
    };
    ask(cx);
    let count = look(window, cx, |window| {
        window.find_all_by_role(Role::RadioButton).len()
    });
    assert_eq!(count, Some(1));
    click("add-it", cx);
    let now = save(&file, window, cx);
    assert!(now.split("--").nth(2).unwrap().contains(bloom), "{now}");
    ask(cx);
    wait_words("Every camera of this scene has this already.", cx);
    click("add-camera", cx);
    wait_words("Which camera gets it?", cx);
    click("add-it", cx);
    assert_eq!(save(&file, window, cx).matches(bloom).count(), 3);
}

/// The 3D view is built without some parts of Bevy. A game has them, so they can come.
#[gpui_kit::test]
fn a_component_that_only_the_game_shows_can_come(cx: &mut TestAppContext) {
    let (_desk, file, window) = select(cx);
    act(window, "scene::AddComponent", cx);
    wait_id("add-component", cx);
    type_keys("infinitegrid", window, cx);
    wait_words("It shows in the game and not in the 3D view.", cx);
    press(window, "enter", cx);
    wait_id("add-component-question", cx);
    wait_words("features = [\"render_dev_tools\"]", cx);
    click("add-it", cx);
    let grid = "bevy_dev_tools::infinite_grid::InfiniteGrid";
    assert!(save(&file, window, cx).contains(grid));
    // This one needs a shape first, and nobody can choose it without the view.
    act(window, "scene::AddComponent", cx);
    wait_id("add-component", cx);
    type_keys("raytracingmesh", window, cx);
    wait_words("cannot give here yet: Shape", cx);
}

/// Light with rays needs a card that can follow them, and the person reads that before it comes.
#[gpui_kit::test]
fn a_component_that_not_every_computer_shows_says_so_first(cx: &mut TestAppContext) {
    let (_desk, file, window) = select(cx);
    act(window, "scene::AddComponent", cx);
    wait_id("add-component", cx);
    type_keys("solarilighting", window, cx);
    wait_words("Not every computer can show it.", cx);
    press(window, "enter", cx);
    wait_id("add-component-question", cx);
    wait_words("It needs a graphics card that can follow rays of light", cx);
    wait_words("features = [\"bevy_solari\"]", cx);
    click("cancel", cx);
    wait_gone("add-component-question", window, cx);
    assert_eq!(fs::read_to_string(&file).unwrap(), LAMP);
}

/// A game with this one does not build without the SDK of NVIDIA.
#[gpui_kit::test]
fn a_component_that_no_game_can_build_yet_says_so(cx: &mut TestAppContext) {
    let (_desk, _file, window) = select(cx);
    act(window, "scene::AddComponent", cx);
    wait_id("add-component", cx);
    type_keys("dlss", window, cx);
    wait_words("builds only with an SDK from its maker", cx);
    press(window, "enter", cx);
    assert_eq!(
        look(window, cx, |window| window
            .try_find("add-component")
            .is_some()),
        Some(true),
        "it cannot come"
    );
}

/// A scene without a camera gets one from the question itself.
#[gpui_kit::test]
fn a_scene_without_a_camera_gets_one_first(cx: &mut TestAppContext) {
    let (_desk, file, window) = select_in("#Post\nbevy_light::point_light::PointLight\n", cx);
    act(window, "scene::AddComponent", cx);
    wait_id("add-component", cx);
    type_keys("bloom", window, cx);
    press(window, "enter", cx);
    wait_words("This scene has no camera yet", cx);
    click("add-camera", cx);
    wait_words("Which camera gets it?", cx);
    click("add-it", cx);
    let text = save(&file, window, cx);
    let camera = text.split("--").nth(1).unwrap();
    assert!(camera.contains("components::Camera3d"), "{text}");
    assert!(camera.contains("settings::Bloom"), "{text}");
}

/// What the thing has already, and what the app cannot add yet, stays in the list and says why.
#[gpui_kit::test]
fn a_component_that_cannot_come_says_why(cx: &mut TestAppContext) {
    let (_desk, file, window) = select(cx);
    act(window, "scene::AddComponent", cx);
    wait_id("add-component", cx);
    type_keys("pointlight", window, cx);
    wait_words("The thing has this already.", cx);
    press(window, "enter", cx);
    assert!(
        look(window, cx, |window| window
            .try_find("add-component")
            .is_some())
        .unwrap()
    );
    press(window, "escape", cx);
    type_keys("spotlighttexture", window, cx);
    wait_words("cannot give here yet: Picture", cx);
    press(window, "enter", cx);
    press(window, "escape", cx);
    press(window, "escape", cx);
    wait_so("the end of the window", cx, |cx| {
        look(window, cx, |window| {
            window.find_all("add-component").is_empty()
        }) == Some(true)
    });
    assert_eq!(fs::read_to_string(&file).unwrap(), LAMP);
}

/// A component that needs a shape says so, and the shape comes in the same step.
#[gpui_kit::test]
fn what_is_missing_on_the_thing_comes_in_the_same_step(cx: &mut TestAppContext) {
    let (_desk, file, window) = select_in("#Post\n", cx);
    let ask = |cx: &mut TestAppContext| {
        act(window, "scene::AddComponent", cx);
        wait_id("add-component", cx);
        type_keys("meshtag", window, cx);
        wait_words("Only a shape can use it.", cx);
        press(window, "enter", cx);
        wait_words("Also add what is missing: a cube", cx);
    };
    ask(cx);
    click("add-it", cx);
    let text = save(&file, window, cx);
    for part in [
        "bevy_mesh::components::MeshTag",
        "bevy_mesh::components::Mesh3d(\"",
        "MeshMaterial3d<bevy_pbr::pbr_material::StandardMaterial>(\"",
    ] {
        assert_eq!(text.matches(part).count(), 1, "{part}: {text}");
    }
    press(window, keys("cmd-z", "ctrl-z"), cx);
    assert_eq!(save(&file, window, cx), "#Post\n");
    // Code of the game can read it too, so a person may leave the shape out.
    ask(cx);
    click("add-missing", cx);
    click("add-it", cx);
    let text = save(&file, window, cx);
    assert!(
        text.contains("MeshTag") && !text.contains("Mesh3d"),
        "{text}"
    );
}

/// A flat shape of ours does not exist yet, and a cube shows nothing in 2D.
#[gpui_kit::test]
fn a_flat_scene_gets_no_cube(cx: &mut TestAppContext) {
    let flat = "#Post\n--\n#View bevy_camera::components::Camera2d\n";
    let (_desk, file, window) = select_in(flat, cx);
    act(window, "scene::AddComponent", cx);
    wait_id("add-component", cx);
    type_keys("meshtag", window, cx);
    press(window, "enter", cx);
    wait_id("add-it", cx);
    wait_words("Only a shape can use it.", cx);
    let words = all_words(cx).join("\n");
    assert!(!words.contains("Also add what is missing"), "{words}");
    click("add-it", cx);
    let text = save(&file, window, cx);
    assert!(
        text.contains("MeshTag") && !text.contains("Mesh3d"),
        "{text}"
    );
}

/// The inspector says it, and a message without words would only be in the way.
#[gpui_kit::test]
fn a_paste_of_a_part_that_does_nothing_shows_no_message(cx: &mut TestAppContext) {
    let (_desk, file, window) = select_in("#Post bevy_mesh::components::MeshTag\n", cx);
    press(window, keys("cmd-c", "ctrl-c"), cx);
    press(window, keys("cmd-v", "ctrl-v"), cx);
    let text = save(&file, window, cx);
    assert_eq!(text.matches("MeshTag").count(), 2, "{text}");
    let messages = look(window, cx, |window| window.find_all("message").len());
    assert_eq!(messages, Some(0));
}
