// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The panel with the files of the game.

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use gpui_kit::test::{ElementSnapshot, TestQueryExt, TestWindowExt};
use gpui_kit::{
    AnyWindowHandle, Modifiers, MouseButton, NavigationDirection, Pixels, Point, Role,
    TestAppContext, VisualTestContext, Window, px, size,
};

use crate::desk::{Desk, write};
use crate::focus::focused;
use crate::person::{
    act, click, click_at, keys, look, open_folder, press, size_text, start, step, wait_for,
    wait_id, wait_words, words,
};
use crate::scenes::{act_with, activate, prepare};

const FILES: [&str; 6] = [
    "creatures/fox.glb",
    "creatures/skins/fox.png",
    "sounds/wind.ogg",
    "island.bsn",
    "read me.txt",
    ".hidden/secret.png",
];

#[expect(clippy::unwrap_used, reason = "a helper of a test may fail the test")]
fn game(files: &[&str]) -> (Desk, PathBuf) {
    let (desk, folder) = prepare(&[]);
    for file in files {
        write(&folder.join("assets").join(file), "").unwrap();
    }
    (desk, folder)
}

/// Returns what the files and folders say, and the chosen one with a star.
fn shown(window: &Window) -> String {
    let all = window.find_all_by_role(Role::ListBoxOption);
    let all = all.iter().map(|one| {
        let star = if one.selected() == Some(true) {
            "*"
        } else {
            ""
        };
        format!("{star}{}", one.label().unwrap_or_default())
    });
    all.collect::<Vec<_>>().join(" | ")
}

fn wait_shown(wanted: &str, cx: &mut TestAppContext) {
    wait_for(wanted, cx, |window| shown(window) == wanted);
}

fn wait_shown_part(part: &str, cx: &mut TestAppContext) {
    wait_for(part, cx, |window| shown(window).contains(part));
}

fn rows(window: &Window) -> Vec<String> {
    let all = window.find_all_by_role(Role::TreeItem);
    let labels = all.iter().filter_map(|row| row.label());
    labels.map(ToOwned::to_owned).collect()
}

/// Waits for it first, because the list of scenes can show the same name earlier.
#[expect(clippy::unwrap_used, reason = "a helper of a test may fail the test")]
fn place_of(
    name: &str,
    role: Role,
    window: AnyWindowHandle,
    cx: &mut TestAppContext,
) -> Point<Pixels> {
    let find = |window: &Window| {
        let all = window.find_all_by_role(role);
        let one = all.iter().find(|one| one.label() == Some(name));
        one.map(|one| one.bounds().center())
    };
    wait_for(name, cx, |window| find(window).is_some());
    look(window, cx, find).flatten().unwrap()
}

fn click_on(name: &str, role: Role, window: AnyWindowHandle, cx: &mut TestAppContext) {
    let at = place_of(name, role, window, cx);
    click_at(window, at, cx);
}

fn double_click(name: &str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    let position = place_of(name, Role::ListBoxOption, window, cx);
    let mut person = VisualTestContext::from_window(window, cx);
    for click_count in 1..=2 {
        person.simulate_event(gpui_kit::MouseDownEvent {
            position,
            modifiers: Modifiers::default(),
            button: MouseButton::Left,
            click_count,
            first_mouse: false,
        });
        person.simulate_event(gpui_kit::MouseUpEvent {
            position,
            modifiers: Modifiers::default(),
            button: MouseButton::Left,
            click_count,
        });
    }
}

fn show_the_list(window: AnyWindowHandle, cx: &mut TestAppContext) {
    click("asset-look", cx);
    click_on("List", Role::MenuItem, window, cx);
    wait_id("by-name", cx);
}

fn open(files: &[&str], cx: &mut TestAppContext) -> (Desk, PathBuf, AnyWindowHandle) {
    let (desk, folder) = game(files);
    start(&desk, cx);
    open_folder(&folder, cx);
    click("trust", cx);
    let window = wait_id("assets", cx);
    // The panel looks again only while the person is here.
    activate(window, cx);
    (desk, folder, window)
}

/// A project can hold anything, so nobody reads its folder before.
#[gpui_kit::test]
fn nothing_of_the_folder_shows_before_the_person_trusts_it(cx: &mut TestAppContext) {
    let (desk, folder) = game(&FILES);
    start(&desk, cx);
    open_folder(&folder, cx);
    let window = wait_id("trust", cx);
    for _ in 0..30 {
        step(cx);
    }
    assert!(!words(window, cx).iter().any(|it| it.contains("fox")));
    click("open-without-trust", cx);
    wait_words("Wrensmith shows its files when you trust it", cx);
    assert!(!words(window, cx).iter().any(|it| it.contains("fox")));
}

#[gpui_kit::test]
fn a_person_finds_a_file_through_the_folders(cx: &mut TestAppContext) {
    let (_desk, folder, window) = open(&FILES, cx);
    let top = "creatures, 2 files | sounds, 1 file | island.bsn | read me.txt";
    wait_shown(top, cx);
    let tree = look(window, cx, rows).unwrap();
    assert_eq!(
        tree,
        ["assets, 5 files", "creatures, 2 files", "sounds, 1 file"]
    );
    double_click("creatures, 2 files", window, cx);
    wait_shown("skins, 1 file | fox.glb", cx);
    // Whoever goes up sees where they were.
    press(window, keys("cmd-up", "alt-up"), cx);
    wait_shown(&format!("*{top}"), cx);
    let mouse = |way, cx: &mut TestAppContext| {
        let at = look(window, cx, |window| window.find("assets").bounds().center());
        let mut person = VisualTestContext::from_window(window, cx);
        let button = MouseButton::Navigate(way);
        person.simulate_mouse_down(at.unwrap(), button, Modifiers::default());
        person.simulate_mouse_up(at.unwrap(), button, Modifiers::default());
    };
    mouse(NavigationDirection::Back, cx);
    wait_shown("skins, 1 file | fox.glb", cx);
    mouse(NavigationDirection::Back, cx);
    wait_shown(&format!("*{top}"), cx);
    mouse(NavigationDirection::Forward, cx);
    wait_shown("skins, 1 file | fox.glb", cx);
    click_on("sounds, 1 file", Role::TreeItem, window, cx);
    wait_shown("wind.ogg", cx);
    // Another program makes one.
    write(&folder.join("assets/sounds/rain.ogg"), "").unwrap();
    wait_shown("rain.ogg | wind.ogg", cx);
    // The folder goes, and the one around it shows.
    fs::remove_dir_all(folder.join("assets/sounds")).unwrap();
    wait_shown("creatures, 2 files | island.bsn | read me.txt", cx);
}

#[gpui_kit::test]
fn a_search_finds_what_is_below_and_the_keys_open_a_scene(cx: &mut TestAppContext) {
    let (_desk, _, window) = open(&FILES, cx);
    wait_words("read me.txt", cx);
    click_on("island.bsn", Role::ListBoxOption, window, cx);
    // A letter begins the search.
    press(window, "f", cx);
    press(window, "o", cx);
    wait_shown("fox.glb | fox.png", cx);
    press(window, "down", cx);
    wait_shown("*fox.glb | fox.png", cx);
    press(window, "right", cx);
    wait_shown("fox.glb | *fox.png", cx);
    press(window, "escape", cx);
    wait_words("read me.txt", cx);
    press(window, "i", cx);
    press(window, "s", cx);
    press(window, "enter", cx);
    wait_shown("*island.bsn", cx);
    press(window, "enter", cx);
    wait_id("view", cx);
}

#[gpui_kit::test]
fn the_panel_comes_back_as_the_person_left_it(cx: &mut TestAppContext) {
    let (_desk, folder, window) = open(&FILES, cx);
    wait_words("read me.txt", cx);
    click_on("creatures, 2 files", Role::TreeItem, window, cx);
    wait_shown("skins, 1 file | fox.glb", cx);
    press(window, "right", cx);
    wait_for("the open folder", cx, |window| rows(window).len() == 4);
    show_the_list(window, cx);
    act(window, "wrensmith::CloseProject", cx);
    wait_id("projects", cx);
    open_folder(&folder, cx);
    wait_id("assets", cx);
    wait_shown("skins, 1 file | fox.glb", cx);
    wait_for("the same rows", cx, |window| {
        rows(window).len() == 4 && !window.find_all("by-name").is_empty()
    });
}

/// It says what to do next, and offers only what helps.
#[gpui_kit::test]
fn a_search_that_finds_nothing_offers_what_can_help(cx: &mut TestAppContext) {
    let (_desk, _, window) = open(&FILES, cx);
    wait_words("read me.txt", cx);
    click_on("creatures, 2 files", Role::TreeItem, window, cx);
    wait_shown("skins, 1 file | fox.glb", cx);
    click("asset-kind", cx);
    wait_words("Sounds", cx);
    for _ in 0..4 {
        press(window, "down", cx);
    }
    press(window, "enter", cx);
    wait_words("There are no sounds in creatures.", cx);
    click("all-folders", cx);
    wait_shown("wind.ogg", cx);
    press(window, "f", cx);
    wait_words("No sound in assets has “f” in its name.", cx);
    let helps = look(window, cx, |window| {
        ["all-folders", "all-kinds"].map(|id| window.find_all(id).len())
    });
    assert_eq!(helps, Some([0, 1]));
    click("all-kinds", cx);
    wait_shown("fox.glb | fox.png", cx);
}

/// A click on a title sorts, and the next one turns the order around.
#[gpui_kit::test]
fn the_titles_of_the_list_sort_it(cx: &mut TestAppContext) {
    let (_desk, folder, window) = open(&["a.png", "b.png", "c.png"], cx);
    wait_shown("a.png | b.png | c.png", cx);
    write(&folder.join("assets/b.png"), "the largest").unwrap();
    show_the_list(window, cx);
    click("by-name", cx);
    wait_shown("c.png | b.png | a.png", cx);
    click("by-size", cx);
    wait_shown("b.png | a.png | c.png", cx);
    click("by-size", cx);
    wait_for("the smallest first", cx, |window| {
        shown(window).ends_with("b.png")
    });
    click_on("b.png", Role::ListBoxOption, window, cx);
    wait_words("No scene uses b.png", cx);
    wait_words("3 files, 1 chosen", cx);
    click("asset-look", cx);
    click_on("Sort by", Role::MenuItem, window, cx);
    wait_words("Largest first", cx);
}

/// The keys follow the rows, and what the person chose is there after the next start.
#[gpui_kit::test]
fn names_stand_beside_each_other_and_pictures_have_three_sizes(cx: &mut TestAppContext) {
    let files: Vec<_> = (10..50).map(|at| format!("rock_{at}.glb")).collect();
    let files: Vec<_> = files.iter().map(String::as_str).collect();
    let (_desk, folder, window) = open(&files, cx);
    wait_words("rock_10.glb", cx);
    let size = |window: AnyWindowHandle, cx: &mut TestAppContext| {
        let of_first = look(window, cx, |window| {
            let all = window.find_all_by_role(Role::ListBoxOption);
            all.first().map(|one| one.bounds().size)
        });
        of_first.flatten().unwrap()
    };
    let show = |name: &str, cx: &mut TestAppContext| {
        let window = click("asset-look", cx);
        click_on(name, Role::MenuItem, window, cx);
        step(cx);
        size(window, cx)
    };
    click_on("rock_10.glb", Role::ListBoxOption, window, cx);
    // Large pictures need room.
    act(window, "panel::FillWindow", cx);
    step(cx);
    let medium = size(window, cx);
    let [small, large] = ["Small", "Large"].map(|name| show(name, cx));
    assert!(small.height < medium.height && medium.height < large.height);
    assert!(small.width <= medium.width && medium.width < large.width);
    let name = show("Compact", cx);
    assert!(name.height < small.height && name.width > small.width);
    press(window, "right", cx);
    wait_for("the next name", cx, |window| {
        shown(window).contains("*rock_11.glb")
    });
    // Only pictures have a size, so this does nothing.
    show("Small", cx);
    press(window, "escape", cx);
    assert_eq!(show("Pictures", cx), large);
    show("Compact", cx);
    act(window, "panel::FillWindow", cx);
    step(cx);
    let name = size(window, cx);
    act(window, "wrensmith::CloseProject", cx);
    wait_id("projects", cx);
    open_folder(&folder, cx);
    wait_id("assets", cx);
    // It can be another window.
    let window = wait_words("rock_10.glb", cx);
    assert_eq!(size(window, cx), name);
    click_on("rock_10.glb", Role::ListBoxOption, window, cx);
    act(window, "panel::FillWindow", cx);
    assert_eq!(show("Pictures", cx), large);
}

/// The chosen file stays in sight, also far down.
#[gpui_kit::test]
fn a_file_far_down_stays_in_sight_in_each_order_and_look(cx: &mut TestAppContext) {
    let files: Vec<_> = (100..400).map(|at| format!("rock_{at}.glb")).collect();
    let files: Vec<_> = files.iter().map(String::as_str).collect();
    let (_desk, _folder, window) = open(&files, cx);
    wait_words("rock_100.glb", cx);
    let is_there = |what: &str, cx: &mut TestAppContext| {
        wait_for(what, cx, |window| {
            let list = window.find("assets").bounds();
            let all = window.find_all_by_role(Role::ListBoxOption);
            let mut all = all.iter().filter(|one| one.selected() == Some(true));
            all.any(|one| {
                let at = one.bounds();
                one.label() == Some("rock_250.glb")
                    && at.top() >= list.top()
                    && at.bottom() <= list.bottom()
            })
        });
    };
    click_on("rock_100.glb", Role::ListBoxOption, window, cx);
    for _ in 0..150 {
        press(window, "right", cx);
    }
    is_there("after the keys", cx);
    for name in ["Small", "Large", "List", "Compact", "Pictures", "Medium"] {
        click("asset-look", cx);
        click_on(name, Role::MenuItem, window, cx);
        is_there(name, cx);
    }
    for order in ["Changed", "Name"] {
        click("asset-look", cx);
        click_on("Sort by", Role::MenuItem, window, cx);
        wait_words(order, cx);
        click_on(order, Role::MenuItem, window, cx);
        is_there(order, cx);
    }
    for kind in ["Models", "All types"] {
        click("asset-kind", cx);
        click_on(kind, Role::MenuItem, window, cx);
        is_there(kind, cx);
    }
    for letter in ["2", "5"] {
        press(window, letter, cx);
    }
    is_there("found", cx);
    press(window, "down", cx);
    press(window, "up", cx);
    press(window, "escape", cx);
    wait_shown_part("rock_2", cx);
    is_there("after the search", cx);
}

/// A page is what is in sight, and a look can be chosen without a mouse.
#[gpui_kit::test]
#[expect(
    clippy::disallowed_methods,
    reason = "windows have their size in pixels"
)]
fn the_keys_choose_a_look_and_go_by_pages(cx: &mut TestAppContext) {
    let files: Vec<_> = (100..400).map(|at| format!("rock_{at}.glb")).collect();
    let files: Vec<_> = files.iter().map(String::as_str).collect();
    let (_desk, _folder, window) = open(&files, cx);
    wait_words("rock_100.glb", cx);
    click_on("rock_100.glb", Role::ListBoxOption, window, cx);
    for _ in 0..10 {
        press(window, "shift-tab", cx);
        if focused(window, cx).contains("\"View\"") {
            break;
        }
    }
    press(window, "enter", cx);
    wait_words("Compact", cx);
    // Pictures, List, Compact.
    for key in ["home", "down", "down", "enter"] {
        press(window, key, cx);
    }
    let in_list = |window: &Window| {
        let list = window.find("assets").bounds();
        let all = window.find_all_by_role(Role::ListBoxOption);
        let whole = all.iter().filter(|one| {
            one.bounds().top() >= list.top() && one.bounds().bottom() <= list.bottom()
        });
        let chosen = all.iter().position(|one| one.selected() == Some(true));
        (
            whole.count(),
            chosen,
            all.first().map(|it| it.bounds().size),
        )
    };
    wait_for("the names", cx, |window| {
        in_list(window).2.is_some_and(|size| size.height < px(30.))
    });
    for look_at in ["Compact", "List", "Small"] {
        if look_at != "Compact" {
            click("asset-look", cx);
            if look_at == "Small" {
                click_on("Pictures", Role::MenuItem, window, cx);
                click("asset-look", cx);
            }
            click_on(look_at, Role::MenuItem, window, cx);
        }
        click_on("rock_100.glb", Role::ListBoxOption, window, cx);
        let (whole, ..) = look(window, cx, in_list).unwrap();
        press(window, "pagedown", cx);
        let next = format!("*rock_{}.glb", 100 + whole);
        wait_for(&next, cx, |window| shown(window).contains(&next));
        press(window, "pageup", cx);
        wait_for("the first one", cx, |window| {
            shown(window).starts_with("*rock_100.glb")
        });
    }
}

/// The number in a folder stays below its name and inside its place.
#[gpui_kit::test]
fn a_long_japanese_name_of_a_folder_takes_one_line(cx: &mut TestAppContext) {
    let name = "\u{68ee}\u{306e}\u{4e2d}\u{306e}\u{5927}\u{304d}\u{306a}\u{6728}".repeat(3);
    let (_desk, _folder, window) = open(&[&format!("{name}/a.glb")], cx);
    wait_id("count", cx);
    for size in ["Medium", "Small"] {
        click("asset-look", cx);
        click_on(size, Role::MenuItem, window, cx);
        step(cx);
        let (place, count) = look(window, cx, |window| {
            let all = window.find_all_by_role(Role::ListBoxOption);
            let place = all.first().map(ElementSnapshot::bounds);
            (place.unwrap(), window.find("count").bounds())
        })
        .unwrap();
        assert!(
            count.bottom() <= place.bottom(),
            "{size}: {count:?} {place:?}"
        );
    }
}

/// The choice stays Large, and a panel without room for it shows a smaller one.
#[gpui_kit::test]
#[expect(
    clippy::disallowed_methods,
    reason = "windows have their size in pixels"
)]
fn a_low_panel_shows_whole_pictures(cx: &mut TestAppContext) {
    let (_desk, _folder, window) = open(&["rock.glb"], cx);
    wait_words("rock.glb", cx);
    click_on("rock.glb", Role::ListBoxOption, window, cx);
    act(window, "panel::FillWindow", cx);
    click("asset-look", cx);
    click_on("Large", Role::MenuItem, window, cx);
    let height = |window: &Window| {
        let all = window.find_all_by_role(Role::ListBoxOption);
        all.first().map(|one| one.bounds().size.height)
    };
    wait_for("a large one", cx, |window| height(window) > Some(px(180.)));
    act(window, "panel::FillWindow", cx);
    wait_for("one that fits", cx, |window| {
        let list = window.find("assets").bounds().size.height;
        height(window).is_some_and(|it| it <= list && it < px(180.))
    });
    act(window, "panel::FillWindow", cx);
    wait_for("a large one again", cx, |window| {
        height(window) > Some(px(180.))
    });
}

#[gpui_kit::test]
fn the_chosen_file_says_how_many_scenes_use_it(cx: &mut TestAppContext) {
    let (desk, folder) = game(&["art/fox.png"]);
    for (scene, file) in [("a", "fox.png"), ("b", "fox.png"), ("c", "fox.png2")] {
        let scene = folder.join(format!("assets/{scene}.bsn"));
        write(&scene, &format!("A(\"art/{file}\")")).unwrap();
    }
    start(&desk, cx);
    open_folder(&folder, cx);
    click("trust", cx);
    let window = wait_words("a.bsn", cx);
    double_click("art, 1 file", window, cx);
    wait_shown("fox.png", cx);
    click_on("fox.png", Role::ListBoxOption, window, cx);
    wait_words("fox.png is used in 2 scenes", cx);
}

/// Nobody may look into it, and that stays so. Then a folder beside it goes away.
#[cfg(unix)]
#[gpui_kit::test]
fn a_closed_folder_answers_who_looks_again_and_holds_no_other(cx: &mut TestAppContext) {
    use std::os::unix::fs::PermissionsExt as _;
    let (desk, folder) = game(&["closed/fox.png", "sounds/wind.ogg"]);
    let closed = folder.join("assets/closed");
    let may = |mode| fs::set_permissions(&closed, fs::Permissions::from_mode(mode)).unwrap();
    may(0o000);
    start(&desk, cx);
    open_folder(&folder, cx);
    click("trust", cx);
    let window = wait_id("assets", cx);
    activate(window, cx);
    let name = "closed, Wrensmith may not read it";
    wait_shown(&format!("{name} | sounds, 1 file"), cx);
    double_click(name, window, cx);
    wait_words("Wrensmith may not read this folder.", cx);
    click("look-again", cx);
    let begin = Instant::now();
    let looks = |cx: &mut TestAppContext| {
        let all = words(window, cx);
        all.iter().any(|it| it.starts_with("Looking at"))
    };
    while looks(cx) {
        assert!(begin.elapsed().as_secs() < 60, "the look never ends");
        step(cx);
    }
    click_on("sounds, 1 file", Role::TreeItem, window, cx);
    wait_shown("wind.ogg", cx);
    fs::remove_dir_all(folder.join("assets/sounds")).unwrap();
    wait_shown(name, cx);
    may(0o700);
    wait_shown("closed, 1 file", cx);
    // The folder with everything in it is away for a moment, and the person stays where they are.
    double_click("closed, 1 file", window, cx);
    wait_shown("fox.png", cx);
    let all = folder.join("assets");
    let all = |mode| fs::set_permissions(&all, fs::Permissions::from_mode(mode)).unwrap();
    all(0o000);
    wait_words("Wrensmith may not read this folder.", cx);
    all(0o700);
    wait_shown("fox.png", cx);
}

/// With little room the panel is a list, and its first row goes up.
#[gpui_kit::test]
#[expect(
    clippy::disallowed_methods,
    reason = "windows have their size in pixels"
)]
fn a_small_panel_is_a_list_with_the_way_up_in_it(cx: &mut TestAppContext) {
    let (desk, _, window) = open(&FILES, cx);
    wait_words("read me.txt", cx);
    double_click("creatures, 2 files", window, cx);
    wait_shown("skins, 1 file | fox.glb", cx);
    size_text(200, &desk, window, cx);
    cx.simulate_window_resize(window, size(px(800.), px(500.)));
    cx.run_until_parked();
    // So small, the window puts the panels away until somebody wants one.
    act_with(
        window,
        "panel::Toggle",
        serde_json::json!({ "panel": "assets" }),
        cx,
    );
    wait_id("asset-view", cx);
    assert_eq!(look(window, cx, |window| rows(window).len()), Some(0));
    act(window, "panel::FillWindow", cx);
    wait_shown(
        "Go to the folder around this one | skins, 1 file | fox.glb",
        cx,
    );
    press(window, "home", cx);
    press(window, "enter", cx);
    wait_for("the folder around it", cx, |window| {
        shown(window).contains("*creatures, 2 files")
    });
    press(window, "enter", cx);
    // One type only, and the way up stays over the words.
    click("asset-view", cx);
    click_on("Sounds", Role::MenuItem, window, cx);
    wait_words("There are no sounds in creatures.", cx);
    wait_shown("Go to the folder around this one", cx);
    press(window, "home", cx);
    press(window, "enter", cx);
    wait_shown("wind.ogg", cx);
    click("find-asset", cx);
    press(window, "o", cx);
    press(window, "x", cx);
    click("all-kinds", cx);
    wait_shown("fox.glb | fox.png", cx);
}

/// Nobody waits for a game with very many files.
#[gpui_kit::test]
fn ten_thousand_files_stay_quick(cx: &mut TestAppContext) {
    let (desk, folder) = game(&[]);
    for at in 0..10_000 {
        let place = format!("assets/folder {:02}/file {at:05}.png", at % 50);
        write(&folder.join(place), "").unwrap();
    }
    start(&desk, cx);
    open_folder(&folder, cx);
    click("trust", cx);
    wait_id("assets-loading", cx);
    let begin = Instant::now();
    let window = wait_words("50 folders, 0 files", cx);
    let first = begin.elapsed();
    let time = |does: &mut dyn FnMut(&mut TestAppContext), cx: &mut TestAppContext| {
        let begin = Instant::now();
        does(cx);
        begin.elapsed()
    };
    click_on("folder 00, 200 files", Role::ListBoxOption, window, cx);
    let letter = time(&mut |cx| press(window, "9", cx), cx);
    wait_words("files", cx);
    press(window, "down", cx);
    let arrow = time(&mut |cx| press(window, "down", cx), cx);
    println!("first {first:?}, a letter {letter:?}, an arrow {arrow:?}");
    // Generous, because a busy computer runs this with many others.
    let limit = Duration::from_secs(1);
    assert!(letter < limit && arrow < limit, "{letter:?} {arrow:?}");
    // Each look comes twice, and the quicker time counts. A busy computer can hold one of them up.
    let looks = ["Pictures", "List", "Compact"];
    let mut best = [[Duration::MAX; 2]; 3];
    for at in [0, 1, 2, 0, 1, 2] {
        let name = looks[at];
        click("asset-look", cx);
        let change = time(&mut |cx| click_on(name, Role::MenuItem, window, cx), cx);
        let arrow = time(&mut |cx| press(window, "down", cx), cx);
        println!("{name}: {change:?}, an arrow {arrow:?}");
        let drawn = look(window, cx, |window| {
            window.find_all_by_role(Role::ListBoxOption).len()
        });
        let drawn = drawn.unwrap();
        assert!(drawn > 0 && drawn < 300, "{name} draws {drawn} files");
        best[at] = [best[at][0].min(change), best[at][1].min(arrow)];
    }
    let is_quick = |time: &Duration| *time < limit;
    assert!(best.as_flattened().iter().all(is_quick), "{best:?}");
}
