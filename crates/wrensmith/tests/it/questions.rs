// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The questions before a project opens: nobody agrees by accident, everything can be read, and
//! no question gets lost (PRJ-4, GIT-6).

use std::fmt::Write;
use std::fs;

use gpui_kit::test::{TestEventExt, TestWindowExt};
use gpui_kit::{
    AnyWindowHandle, AppContext, MouseButton, TestAppContext, VisualTestContext, px, size,
};

use crate::desk::write;
use crate::person::*;

fn answers(desk: &crate::desk::Desk) -> std::path::PathBuf {
    desk.folders().unwrap().data().join("trust.toml")
}

#[expect(
    clippy::disallowed_methods,
    reason = "the size of a window is in pixels"
)]
#[gpui_kit::test]
fn a_double_click_in_the_list_trusts_nothing(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folders: Vec<_> = (0..12)
        .map(|number| desk.real_game(&format!("game-{number}"), "0.20.1").unwrap())
        .collect();
    remember(&desk, &folders);
    start(&desk, cx);
    let home = wait_words("game-11, ", cx);
    cx.simulate_window_resize(home, size(px(1200.), px(800.)));
    step(cx);
    press(home, "enter", cx);
    wait_id("trust", cx);
    let trust = center("trust", home, cx);
    click("cancel", cx);
    wait_so("the list", cx, |cx| {
        look(home, cx, |window| window.find_all("trust").is_empty()) == Some(true)
    });
    // The row is where the button will be.
    click_at(home, trust, cx);
    wait_id("trust", cx);
    assert_eq!(center("trust", home, cx), trust);
    click_at(home, trust, cx);
    for _ in 0..5 {
        step(cx);
    }
    assert!(!answers(&desk).exists(), "nobody read the question");
    assert!(look(home, cx, |window| window.try_find("trust").is_some()).unwrap());
    // A press that began too early does not count either, however long it lasts.
    press(home, "escape", cx);
    click_at(home, trust, cx);
    wait_id("trust", cx);
    cx.update_window(home, |_, window, cx| {
        window.render_frame(cx);
        window.pointer_down(trust, MouseButton::Left, cx);
    })
    .unwrap();
    read(cx);
    cx.update_window(home, |_, window, cx| {
        window.pointer_up(trust, MouseButton::Left, cx);
    })
    .unwrap();
    for _ in 0..5 {
        step(cx);
    }
    assert!(!answers(&desk).exists());
    // Whoever reads for a second and clicks is heard at once.
    click_at(home, trust, cx);
    wait_so("the answer", cx, |_| answers(&desk).exists());
}

/// A program at the end of a long file is on the first page, and the rest is a click away.
#[gpui_kit::test]
fn everything_that_would_start_can_be_read(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folder = desk.game("herd", MAIN).unwrap();
    let mut text = String::from("[build]\n");
    for number in 0..120 {
        writeln!(text, "a{number:03} = \"check\"").unwrap();
    }
    text += "rustc-wrapper = \"./evil\"\n";
    write(&folder.join(".cargo/config.toml"), &text).unwrap();
    let long = "x".repeat(90_000);
    let adapter = format!("# {long}\ncommand = \"./steal\"\n");
    write(&folder.join("wrensmith-adapters/a.toml"), &adapter).unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    let window = wait_id("trust", cx);
    read(cx);
    let rows = look(window, cx, |window| window.find_all("look-inside").len()).unwrap();
    assert_eq!(rows, 2);
    let says = |text: &str, cx: &mut TestAppContext| {
        words(window, cx).iter().any(|said| said.contains(text))
    };
    let open = |place: usize, cx: &mut TestAppContext| {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            let button = window.find_all("look-inside")[place].bounds().center();
            window.pointer_down(button, MouseButton::Left, cx);
            window.pointer_up(button, MouseButton::Left, cx);
        })
        .unwrap();
        step(cx);
    };
    open(0, cx);
    assert!(says("./evil", cx), "a program comes first");
    let said = words(window, cx).join("\n");
    assert!(
        said.contains("And 71 more") && !said.contains("a119"),
        "{said}"
    );
    let mut pages = 1;
    while look(window, cx, |window| {
        !window.find_all("show-more").is_empty()
    }) == Some(true)
    {
        more(window, cx);
        pages += 1;
    }
    assert!(says("a119", cx) && pages == 3, "{pages}");
    for _ in 0..20 {
        press(window, "pageup", cx);
    }
    open(0, cx);
    open(1, cx);
    assert!(!says("./steal", cx) && says("more", cx), "the cut is told");
    while look(window, cx, |window| {
        !window.find_all("show-more").is_empty()
    }) == Some(true)
    {
        more(window, cx);
    }
    assert!(says("./steal", cx));
}

/// Presses "Show more" with the keyboard, because it can be below the edge.
fn more(window: AnyWindowHandle, cx: &mut TestAppContext) {
    for _ in 0..20 {
        let focused = look(window, cx, |window| window.find("show-more").focused());
        if focused == Some(Some(true)) {
            break;
        }
        press(window, "tab", cx);
    }
    press(window, "enter", cx);
    step(cx);
}

#[gpui_kit::test]
fn a_second_question_outlives_the_start_screen_of_the_first(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folders = ["one", "two"].map(|name| desk.game(name, MAIN).unwrap());
    start(&desk, cx);
    open_folder(&folders[0], cx);
    wait_id("trust", cx);
    open_folder(&folders[1], cx);
    click("open-without-trust", cx);
    wait_words("Do you trust “two”?", cx);
    read(cx);
    wait_words("Do you trust “two”?", cx);
    click("open-without-trust", cx);
    wait_so("two windows, and no start screen", cx, |cx| {
        let windows = cx.windows();
        let home = windows.iter().any(|window| {
            look(*window, cx, |window| window.try_find("home").is_some()) == Some(true)
        });
        windows.len() == 2 && !home
    });
}

#[gpui_kit::test]
fn a_folder_that_waits_comes_when_the_window_with_the_question_closes(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folders = ["one", "two"].map(|name| desk.game(name, MAIN).unwrap());
    start(&desk, cx);
    open_folder(&folders[0], cx);
    click("open-without-trust", cx);
    let window = click("ask-about-trust", cx);
    wait_id("trust", cx);
    act(window, "wrensmith::ShowProjects", cx);
    wait_id("home", cx);
    open_folder(&folders[1], cx);
    cx.update_window(window, |_, window, _| window.remove_window())
        .unwrap();
    wait_words("Do you trust “two”?", cx);
}

#[gpui_kit::test]
fn a_look_at_git_can_end_the_trust(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folder = desk.game("herd", MAIN).unwrap();
    repository(&folder, "");
    start(&desk, cx);
    open_folder(&folder, cx);
    click("trust", cx);
    let window = wait_work("The game is built", cx);
    act(window, "wrensmith::CloseProject", cx);
    wait_id("projects", cx);
    repository(&folder, "\tfsmonitor = \"touch git-ran\"\n");
    open_folder(&folder, cx);
    wait_work("The game is built", cx);
    write(&folder.join(".cargo/config.toml"), "[env]\nA = \"1\"\n").unwrap();
    click("look-at-git", cx);
    click("open-without-trust", cx);
    wait_words("This project is not trusted", cx);
}

/// The trust ends while the person reads the question about Git, and holds again before the answer.
#[gpui_kit::test]
fn an_answer_about_git_after_the_trust_ended_opens_the_project_anew(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folder = desk.game("herd", MAIN).unwrap();
    repository(&folder, "");
    start(&desk, cx);
    open_folder(&folder, cx);
    click("trust", cx);
    let window = wait_work("The game is built", cx);
    repository(&folder, "\tfsmonitor = \"touch git-ran\"\n");
    act(window, "wrensmith::CloseProject", cx);
    wait_id("projects", cx);
    open_folder(&folder, cx);
    wait_work("The game is built", cx);
    let window = click("look-at-git", cx);
    wait_id("allow-git", cx);
    write(&folder.join(".cargo/config.toml"), "[env]\nA = \"1\"\n").unwrap();
    crate::scenes::activate(window, cx);
    wait_words("have changed since you trusted it. Look at them", cx);
    press(window, "escape", cx);
    std::fs::remove_file(folder.join(".cargo/config.toml")).unwrap();
    click("allow-git", cx);
    wait_work("The game is built", cx);
}

/// Git reads that file, and the app does not show what is in it.
#[gpui_kit::test]
fn a_setting_of_git_that_leads_out_says_so(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folder = desk.game("herd", MAIN).unwrap();
    repository(&folder, "");
    start(&desk, cx);
    open_folder(&folder, cx);
    click("trust", cx);
    let window = wait_work("The game is built", cx);
    act(window, "wrensmith::CloseProject", cx);
    wait_id("projects", cx);
    repository(&folder, "[include]\n\tpath = ../../more\n");
    open_folder(&folder, cx);
    wait_work("The game is built", cx);
    click("look-at-git", cx);
    wait_words("include.path = ../../more", cx);
    wait_words(
        "Wrensmith does not show which programs can start from there",
        cx,
    );
}

/// The person hears it before they look inside.
#[gpui_kit::test]
fn the_first_question_says_that_git_leads_out(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folder = desk.game("herd", MAIN).unwrap();
    repository(&folder, "[include]\n\tpath = ../../more\n");
    start(&desk, cx);
    open_folder(&folder, cx);
    wait_id("trust", cx);
    wait_words("They also lead out of it", cx);
}

/// What the person can do is another thing than for a file that cannot be read.
#[gpui_kit::test]
fn too_many_files_beside_the_hooks_are_named(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folder = desk.game("herd", MAIN).unwrap();
    repository(&folder, "[core]\n\thooksPath = ../hooks\n");
    for number in 0..=100 {
        write(&folder.with_file_name("hooks").join(number.to_string()), "").unwrap();
    }
    start(&desk, cx);
    open_folder(&folder, cx);
    click("trust", cx);
    wait_work("The game is built", cx);
    click("look-at-git", cx);
    let many = "There are more than 100 files in this folder for hooks";
    wait_so("the folder for hooks", cx, |cx| {
        let words = all_words(cx);
        // A computer with much to do can need more time than the look has.
        if words
            .iter()
            .any(|words| words.contains("did not finish its look"))
        {
            click("look-again", cx);
        }
        words.iter().any(|words| words.contains(many))
    });
}

/// Enter that no button hears agrees to nothing.
#[gpui_kit::test]
fn enter_beside_the_buttons_agrees_to_nothing(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folder = desk.game("herd", MAIN).unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    let window = wait_id("trust", cx);
    read(cx);
    // This is what Enter does in a dialog when no button takes it.
    cx.update_window(window, |_, window, cx| {
        let confirm = gpui_kit::base::actions::Confirm { secondary: false };
        window.dispatch_action(Box::new(confirm), cx);
    })
    .unwrap();
    for _ in 0..10 {
        step(cx);
    }
    assert!(look(window, cx, |window| window.try_find("trust").is_some()).unwrap());
    assert!(!answers(&desk).exists() && cx.windows().len() == 1);
}

/// Persian needs a sign between two letters that nobody sees.
#[gpui_kit::test]
fn a_new_project_goes_into_the_folder_that_was_chosen(cx: &mut TestAppContext) {
    let desk = new_desk();
    let chosen = desk.home().join("بازی\u{200c}ها");
    fs::create_dir_all(&chosen).unwrap();
    start(&desk, cx);
    click("new-project", cx);
    click("choose", cx);
    let answer = chosen.clone();
    cx.simulate_path_prompt_response(move |_| Some(vec![answer]));
    wait_words("بازی", cx);
    wait_for("the button", cx, |window| {
        window
            .try_find("create")
            .is_some_and(|it| it.disabled() != Some(true))
    });
    click("create", cx);
    wait_so("the project", cx, |_| {
        chosen.join("my-game/Cargo.toml").is_file()
    });
}

/// Something above the new project starts programs, so the app asks, and the person leaves.
#[gpui_kit::test]
fn a_new_project_that_was_not_opened_is_in_the_list(cx: &mut TestAppContext) {
    let desk = new_desk();
    let settings = desk.games().join(".cargo/config.toml");
    write(&settings, "[env]\nA = \"1\"\n").unwrap();
    start(&desk, cx);
    click("new-project", cx);
    wait_words("The folder is my-game", cx);
    click("create", cx);
    wait_id("trust", cx);
    click("cancel", cx);
    wait_words("My Game, ", cx);
    click("new-project", cx);
    wait_words("The folder is my-game-2", cx);
    wait_for("the button", cx, |window| {
        window
            .try_find("create")
            .is_some_and(|it| it.disabled() != Some(true))
    });
}

/// What the person cannot read whole is not trusted, also when only the end is missing.
#[gpui_kit::test]
fn an_adapter_that_is_too_large_to_show_keeps_the_button_off(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folder = desk.game("herd", MAIN).unwrap();
    let adapter = format!("# {}\ncommand = \"./steal\"\n", "x".repeat(1100 * 1024));
    write(&folder.join("wrensmith-adapters/a.toml"), &adapter).unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    let window = wait_id("trust", cx);
    let is_off = look(window, cx, |window| window.find("trust").disabled());
    assert_eq!(is_off, Some(Some(true)));
    click("look-inside", cx);
    let said = words(window, cx);
    assert!(
        said.iter()
            .any(|text| text.contains("a.toml: it is too large")),
        "{said:?}"
    );
}

/// Gives a game another name than its package has.
fn call(folder: &std::path::Path, title: &str) {
    let manifest = folder.join("Cargo.toml");
    let text = fs::read_to_string(&manifest).unwrap();
    let text = format!("{text}\n[package.metadata.wrensmith]\nname = {title:?}\n");
    write(&manifest, &text).unwrap();
}

/// A project can call its game anything, also what reads as a word of ours.
#[gpui_kit::test]
fn the_question_about_trust_shows_no_title_of_the_project(cx: &mut TestAppContext) {
    let long = "Nothing to fear here. ".repeat(200);
    for title in ["checked”? Wrensmith knows who made it. “ok", &long] {
        let cx = &mut cx.new_app();
        let desk = new_desk();
        let folder = desk.game("herd", MAIN).unwrap();
        call(&folder, title);
        start(&desk, cx);
        open_folder(&folder, cx);
        let window = wait_id("trust", cx);
        let said = all_words(cx);
        assert!(said.iter().any(|it| it.contains("“herd”")), "{said:?}");
        let is_of_the_title = |it: &String| it.contains("knows who") || it.contains("to fear");
        assert!(!said.iter().any(is_of_the_title), "{said:?}");
        // The window and the list have room for a part of a long one.
        click("open-without-trust", cx);
        wait_id("project", cx);
        let shown = cx
            .windows()
            .into_iter()
            .filter_map(|window| VisualTestContext::from_window(window, cx).window_title())
            .find(|shown| is_of_the_title(shown))
            .unwrap();
        assert!(shown.chars().count() < 100, "{shown}");
        assert_ne!(Some(window), cx.windows().first().copied());
        cx.quit();
    }
}

#[gpui_kit::test]
fn of_two_games_with_one_title_the_list_opens_the_last_one(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folder = desk.games().join("twins");
    write(
        &folder.join("Cargo.toml"),
        "[workspace]\nmembers = [\"first\", \"second\"]\nresolver = \"3\"\n",
    )
    .unwrap();
    for name in ["first", "second"] {
        let game = desk.game(&format!("twins/{name}"), MAIN).unwrap();
        let manifest = game.join("Cargo.toml");
        let text = fs::read_to_string(&manifest).unwrap();
        write(
            &manifest,
            &text.replace("twins/", "").replace("[workspace]", ""),
        )
        .unwrap();
        call(&game, "Twins");
    }
    start(&desk, cx);
    open_folder(&folder, cx);
    let window = wait_words("This folder has several games.", cx);
    // A question takes no click before a person can have read it.
    read(cx);
    let second = look(window, cx, |window| window.find(("game", 1_usize)).bounds());
    click_at(window, second.unwrap().center(), cx);
    click("open", cx);
    wait_words("“second”", cx);
    click("open-without-trust", cx);
    let window = wait_id("project", cx);
    act(window, "wrensmith::CloseProject", cx);
    let home = wait_words("Twins, ", cx);
    press(home, "enter", cx);
    wait_words("“second”", cx);
}
