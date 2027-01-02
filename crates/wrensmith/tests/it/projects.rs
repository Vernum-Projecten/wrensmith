// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! From the first start to a built game, with real files, real Cargo and real Git on a computer of
//! the test (FST-1, FST-2, FST-3, PRJ-2, PRJ-3, PRJ-4, GIT-6, DSK-5, DSK-9).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{fs, io};

use gpui_kit::test::{TestQueryExt, TestWindowExt};
use gpui_kit::{AnyWindowHandle, AppContext, Role, TestAppContext, px, size};
use jiff::tz::TimeZone;
use wrensmith::Writing;
use wrensmith::theme::{InterfaceSize, Look, set_look};
use wrensmith_moment::Wishes;
use wrensmith_project::ProjectRoot;
use wrensmith_project::recent::RecentFile;

use crate::desk::{LONG, wait_until, write};

use crate::person::*;

#[gpui_kit::test]
fn the_app_starts_with_the_projects_without_a_network(cx: &mut TestAppContext) {
    let desk = new_desk();
    start(&desk, cx);
    let home = wait_id("nothing-title", cx);
    assert!(
        words(home, cx)
            .iter()
            .any(|text| text == "Make your first game")
    );
}

/// Two clicks: "New project" and "Create project". The second one also starts the build.
#[gpui_kit::test]
fn a_new_project_is_built_after_two_decisions(cx: &mut TestAppContext) {
    let desk = new_desk();
    start(&desk, cx);
    click("new-project", cx);
    wait_words("The folder is my-game", cx);
    click("create", cx);
    let window = wait_id("project", cx);
    let folder = desk.games().join("my-game");
    assert!(folder.join("Cargo.toml").is_file() && folder.join("AGENTS.md").is_file());
    // There is no network here, so the build cannot get Bevy, and says what to do.
    wait_work("The build failed", cx);
    let said = words(window, cx);
    assert!(
        said.iter().any(|text| text == "The build failed"),
        "{said:?}"
    );
    assert!(!said.iter().any(|text| text.contains("not trusted")));
    assert_eq!(cx.windows().len(), 1, "the start screen went away");
    let has_repository = wait_until(LONG, || step(cx), || folder.join(".git").is_dir());
    assert!(has_repository);
    // The app agrees to the repository that it made itself.
    act(window, "wrensmith::CloseProject", cx);
    wait_words(&format!("My Game, {}", shown(&desk, &folder)), cx);
    open_folder(&folder, cx);
    let window = wait_work("The build failed", cx);
    let has_note = look(window, cx, |window| !window.find_all("note-git").is_empty());
    assert_eq!(has_note, Some(false));
    assert!(file_menu(cx).contains(&"My Game".to_owned()));
}

/// A project from somewhere else says nothing about where a person wants new ones.
#[gpui_kit::test]
fn a_new_project_goes_beside_the_last_one_that_was_made_here(cx: &mut TestAppContext) {
    for made_one in [false, true] {
        let mut cx = cx.new_app();
        let cx = &mut cx;
        let desk = new_desk();
        let (from, mine) = (desk.path("downloads/island"), desk.path("mine/herd"));
        for folder in [&from, &mine] {
            write(&folder.join("Cargo.toml"), "").unwrap();
        }
        if made_one {
            let root = ProjectRoot::open(&mine).unwrap();
            RecentFile::new(&desk.folders().unwrap())
                .made(&root, "herd", "herd", jiff::Timestamp::now())
                .unwrap();
        }
        remember(&desk, &[from]);
        start(&desk, cx);
        let home = wait_words("island", cx);
        act(home, "wrensmith::NewProject", cx);
        wait_words("The folder is my-game", cx);
        click("create", cx);
        wait_id("project", cx);
        let wanted = if made_one {
            desk.path("mine")
        } else {
            desk.games()
        };
        assert!(wanted.join("my-game/Cargo.toml").is_file(), "{made_one}");
        cx.quit();
    }
}

#[gpui_kit::test]
fn nothing_of_a_project_runs_before_it_is_trusted(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folder = desk.game("trap", MAIN).unwrap();
    write(&folder.join("build.rs"), TRAP).unwrap();
    // Git runs this for almost every command.
    let config = "[core]\n\trepositoryformatversion = 0\n\tfsmonitor = \"touch git-ran\"\n";
    write(&folder.join(".git/config"), config).unwrap();
    write(&folder.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    for name in ["objects", "refs"] {
        fs::create_dir_all(folder.join(".git").join(name)).unwrap();
    }
    let ran = || folder.join("ran").exists() || folder.join("target").exists();
    start(&desk, cx);
    for leaves in ["enter", "escape", "cancel"] {
        open_folder(&folder, cx);
        let window = wait_id("trust", cx);
        // The focus is on Cancel, so Enter agrees to nothing.
        match leaves {
            "cancel" => drop(click("cancel", cx)),
            key => press(window, key, cx),
        }
        wait_so("the end of the question", cx, |cx| {
            look(window, cx, |window| window.find_all("trust").is_empty()) == Some(true)
        });
        for _ in 0..20 {
            step(cx);
        }
        assert!(!ran() && cx.windows().len() == 1, "{leaves}");
    }
    open_folder(&folder, cx);
    click("open-without-trust", cx);
    let window = wait_id("ask-about-trust", cx);
    act(window, "wrensmith::BuildGame", cx);
    for _ in 0..20 {
        step(cx);
    }
    assert!(!ran(), "it is open, and still nobody trusts it");
    // The trap works, so what is above says something.
    click("ask-about-trust", cx);
    click("trust", cx);
    assert!(wait_until(LONG, || step(cx), ran));
    assert!(!folder.join("git-ran").exists());
    fs::write(folder.join("go"), "").unwrap();
    cx.quit();
}

#[gpui_kit::test]
fn a_file_that_cannot_be_read_keeps_the_button_off(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folder = desk.game("odd", MAIN).unwrap();
    let config = folder.join(".cargo/config.toml");
    write(&config, "[build\n").unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    let window = wait_id("trust", cx);
    let is_off = look(window, cx, |window| window.find("trust").disabled());
    assert_eq!(is_off, Some(Some(true)));
    click("trust", cx);
    for _ in 0..10 {
        step(cx);
    }
    assert!(!folder.join("target").exists());
    // The person repairs it, and looks again.
    fs::write(&config, "").unwrap();
    click("look-again", cx);
    wait_for("the button", cx, |window| {
        window
            .try_find("trust")
            .is_some_and(|it| it.disabled() != Some(true))
    });
    click("trust", cx);
    wait_work("The game is built", cx);
}

/// The build has a real part that is not finished, so nothing here depends on the speed.
#[gpui_kit::test]
fn a_build_can_be_stopped_and_goes_on_while_the_app_is_used(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folder = desk.game("herd", MAIN).unwrap();
    write(&folder.join("build.rs"), TRAP).unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    click("trust", cx);
    let window = wait_words("Building the game for the first time", cx);
    wait_work("of 4 parts", cx);
    // The start screen comes back, and shows how far the build is.
    act(window, "wrensmith::ShowProjects", cx);
    let home = wait_id("home", cx);
    assert_ne!(home, window);
    wait_words(&format!("herd, {}", shown(&desk, &folder)), cx);
    assert!(words(home, cx).iter().any(|text| text.contains("parts")));
    // Opening it again brings its window to the front.
    press(home, "enter", cx);
    wait_so("the window in front", cx, |cx| {
        cx.update(|cx| cx.active_window()) == Some(window)
    });
    assert_eq!(cx.windows().len(), 2);
    click("stop", cx);
    wait_work("The build is stopped", cx);
    fs::write(folder.join("go"), "").unwrap();
    click("build-again", cx);
    wait_work("The game is built", cx);
}

#[gpui_kit::test]
fn each_project_has_a_window_and_after_the_last_comes_the_start_screen(cx: &mut TestAppContext) {
    let desk = new_desk();
    start(&desk, cx);
    let mut windows = Vec::new();
    for name in ["one", "two"] {
        let folder = desk.game(name, MAIN).unwrap();
        if let Some(window) = windows.last() {
            act(*window, "wrensmith::ShowProjects", cx);
        }
        open_folder(&folder, cx);
        click("open-without-trust", cx);
        windows.push(wait_words(&shown(&desk, &folder), cx));
        // Each has its own, and the start screen goes.
        let count = windows.len();
        wait_so("one window for each", cx, |cx| cx.windows().len() == count);
    }
    act(windows[0], "wrensmith::CloseProject", cx);
    step(cx);
    assert_eq!(cx.windows(), [windows[1]]);
    act(windows[1], "wrensmith::CloseProject", cx);
    wait_id("home", cx);
    wait_so("only the start screen", cx, |cx| cx.windows().len() == 1);
}

#[gpui_kit::test]
fn a_folder_that_does_not_open_says_why_and_what_helps(cx: &mut TestAppContext) {
    let desk = new_desk();
    let member = |name: &str| {
        let folder = desk.games().join("both").join(name);
        let text = format!(
            "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n[dependencies]\nbevy = \"0.20\"\n"
        );
        write(&folder.join("Cargo.toml"), &text).unwrap();
        write(&folder.join("src/main.rs"), "fn main() {}\n").unwrap();
        folder
    };
    let part = member("client");
    member("editor");
    let both = desk.games().join("both");
    let text = "[workspace]\nmembers = [\"client\", \"editor\"]\n";
    write(&both.join("Cargo.toml"), text).unwrap();
    let plain = desk.games().join("plain");
    write(
        &plain.join("Cargo.toml"),
        "[package]\nname = \"plain\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    write(&plain.join("src/main.rs"), "fn main() {}\n").unwrap();
    let nothing = desk.games().join("nothing");
    fs::create_dir_all(&nothing).unwrap();
    start(&desk, cx);
    for (folder, says) in [
        (
            desk.real_game("old", "0.15").unwrap(),
            "The game uses Bevy 0.15.",
        ),
        (
            desk.real_game("new", "0.99").unwrap(),
            "Look for an update of Wrensmith.",
        ),
        (plain, "it does not use Bevy"),
        (nothing, "The folder has no Cargo.toml"),
        (desk.games().join("gone"), "The folder is gone."),
    ] {
        open_folder(&folder, cx);
        let window = wait_words(says, cx);
        assert_eq!(cx.windows().len(), 1);
        press(window, "escape", cx);
        step(cx);
    }
    // The part offers the whole, and the whole asks which game.
    open_folder(&part, cx);
    wait_words("Cargo builds it together with the workspace", cx);
    click("way", cx);
    wait_words("This folder has several games.", cx);
    let window = click("open", cx);
    wait_id("trust", cx);
    let said = words(window, cx);
    assert!(
        said.iter().any(|text| text.contains("“client”")),
        "{said:?}"
    );
}

#[gpui_kit::test]
fn a_missing_project_is_shown_as_missing_and_can_go(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folders = ["gone", "there"].map(|name| desk.real_game(name, "0.20.1").unwrap());
    remember(&desk, &folders);
    fs::remove_dir_all(&folders[0]).unwrap();
    start(&desk, cx);
    wait_words("The folder is gone.", cx);
    let menu = file_menu(cx);
    let has = |name: &str| menu.iter().any(|item| item == name);
    assert!(has("there") && has("gone (missing)"), "{menu:?}");
    // The last one that was opened is chosen, and the arrow goes to the missing one.
    let home = wait_id("home", cx);
    use_contrast_theme(cx);
    assert_edge_of_choice(home, cx);
    press(home, "down", cx);
    assert_edge_of_choice(home, cx);
    press(home, "enter", cx);
    wait_words("“gone” cannot be opened", cx);
    click("forget", cx);
    wait_so("a list without it", cx, |cx| {
        let mut all = words(home, cx).into_iter().chain(file_menu(cx));
        !all.any(|text| text.contains("gone"))
    });
    assert!(file_menu(cx).contains(&"there".to_owned()));
}

/// Returns every file and folder in a folder, with the bytes of the files.
fn everything_in(folder: &Path) -> io::Result<BTreeMap<PathBuf, Option<Vec<u8>>>> {
    let mut found = BTreeMap::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder)? {
            let path = entry?.path();
            let bytes = if path.is_file() {
                Some(fs::read(&path)?)
            } else {
                folders.push(path.clone());
                None
            };
            found.insert(path, bytes);
        }
    }
    Ok(found)
}

/// Only a person moves a game to another version of Bevy.
#[gpui_kit::test]
fn a_game_with_another_bevy_stays_as_it_is(cx: &mut TestAppContext) {
    let desk = new_desk();
    start(&desk, cx);
    for (name, bevy, helps) in [
        (
            "old",
            "0.19.1",
            "The guide of Bevy shows how to move a game",
        ),
        ("new", "0.21.0", "Look for an update of Wrensmith"),
    ] {
        let folder = desk.real_game(name, bevy).unwrap();
        let lock = format!(
            "version = 4\n\n[[package]]\nname = \"bevy\"\nversion = \"{bevy}\"\n\
             source = \"registry+https://github.com/rust-lang/crates.io-index\"\n"
        );
        write(&folder.join("Cargo.lock"), &lock).unwrap();
        let before = everything_in(&folder).unwrap();
        open_folder(&folder, cx);
        wait_words(&format!("“{name}” uses another version of Bevy"), cx);
        wait_words(&format!("The game uses Bevy {bevy}."), cx);
        wait_words(helps, cx);
        assert_eq!(everything_in(&folder).unwrap(), before);
        press(cx.windows()[0], "escape", cx);
    }
}

/// What a pull brought is not what the person agreed to.
#[gpui_kit::test]
fn a_project_that_changed_what_it_starts_asks_again(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folder = desk.game("herd", MAIN).unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    click("trust", cx);
    wait_work("The game is built", cx);
    write(&folder.join(".cargo/config.toml"), "[env]\nA = \"1\"\n").unwrap();
    click("build-again", cx);
    wait_work("have changed since you trusted it. Look at them", cx);
    click("look-at-folder", cx);
    wait_words("The programs that this project can start have changed", cx);
    click("trust", cx);
    wait_work("The game is built", cx);
    // The person takes it back, and it does not build any more.
    let window = wait_id("project", cx);
    act(window, "wrensmith::StopTrusting", cx);
    wait_id("ask-about-trust", cx);
}

/// Lets the C compiler hang until this file is gone. The build needs the real one after that.
#[cfg(unix)]
fn hang(desk: &crate::desk::Desk) -> io::Result<PathBuf> {
    let file = desk.path("hang");
    fs::write(&file, "")?;
    let waits = format!(
        "n=0; while [ -f '{}' ] && [ $n -lt 600 ]; do sleep 0.1; n=$((n + 1)); done",
        file.display()
    );
    desk.script("tools/cc", &format!("{waits}\nexec /usr/bin/cc \"$@\""))?;
    Ok(file)
}

/// A computer that is very busy holds up every tool, and nobody has to wait for that.
#[cfg(unix)]
#[gpui_kit::test]
fn a_check_that_hangs_says_what_it_waits_for_and_can_be_stopped(cx: &mut TestAppContext) {
    use wrensmith_project::System;
    const WAITS: &str = "Still waiting for: C compiler.";
    let mut desk = new_desk();
    desk.system = System::Linux;
    desk.write("os-release", "ID=ubuntu\n").unwrap();
    desk.script("tools/pkg-config", "exit 0").unwrap();
    desk.script("tools/ldconfig", "echo libxkbcommon-x11.so.0")
        .unwrap();
    let hang = hang(&desk).unwrap();
    let folder = desk.game("herd", MAIN).unwrap();
    start(&desk, cx);
    act(wait_id("home", cx), "wrensmith::ShowComputer", cx);
    let setup = wait_words(WAITS, cx);
    // The sign that turns is smaller than the others, and the words stand in one line all the same.
    let starts = look(setup, cx, |window| {
        let names = window.find_all("name").into_iter();
        names.map(|it| it.bounds().left()).collect::<Vec<_>>()
    })
    .unwrap();
    assert_eq!(starts.len(), 4);
    assert!(starts.iter().all(|it| *it == starts[0]), "{starts:?}");
    click("stop-checking", cx);
    let setup = wait_words("Wrensmith stopped looking", cx);
    assert!(words(setup, cx).join(" ").contains("Not checked"));

    // A build needs to know it, so it looks again, and has a stop of its own.
    open_folder(&folder, cx);
    click("trust", cx);
    let project = wait_id("project", cx);
    wait_so("the card that waits", cx, |cx| {
        let said = words(project, cx).join(" ");
        said.contains("Getting ready to build") && said.contains(WAITS)
    });
    click("stop", cx);
    wait_words("The build is stopped", cx);
    click("build-again", cx);
    wait_so("the card that waits again", cx, |cx| {
        words(project, cx)
            .join(" ")
            .contains("Getting ready to build")
    });

    // Another window stops the look, and this one says why its build did not go on.
    act(project, "wrensmith::ShowComputer", cx);
    click("stop-checking", cx);
    wait_so("the reason on the card", cx, |cx| {
        let said = words(project, cx).join(" ");
        said.contains("The look at the tools of this computer was stopped")
    });
    click("build-again", cx);
    wait_so("the card that waits once more", cx, |cx| {
        let said = words(project, cx).join(" ");
        said.contains("Getting ready to build")
    });
    std::fs::remove_file(hang).unwrap();
    wait_work("The game is built", cx);
}

/// The same on each system, with a Git that the person chose.
#[gpui_kit::test]
fn a_tool_that_hangs_can_be_left_on_each_system(cx: &mut TestAppContext) {
    let desk = new_desk();
    let hang = desk.path("hang");
    write(&hang, "").unwrap();
    #[cfg(unix)]
    let git = {
        let waits = format!("while [ -f '{}' ]; do sleep 0.1; done", hang.display());
        desk.script("slow-git", &format!("{waits}\necho git version 2.50.0"))
            .unwrap();
        desk.path("slow-git")
    };
    #[cfg(windows)]
    let git = {
        let file = desk.path("slow-git.cmd");
        let ping = r"%SystemRoot%\System32\ping.exe -n 2 127.0.0.1 >nul";
        let script = format!(
            "@echo off\r\n:wait\r\nif not exist \"{}\" goto done\r\n{ping}\r\ngoto wait\r\n:done\r\n\
             echo git version 2.50.0.windows.1\r\n",
            hang.display()
        );
        write(&file, &script).unwrap();
        file
    };
    let settings = desk.folders().unwrap().settings().join("settings.toml");
    write(&settings, &format!("programs.git = '{}'\n", git.display())).unwrap();
    start(&desk, cx);
    act(wait_id("home", cx), "wrensmith::ShowComputer", cx);
    wait_work("Still waiting for: Git.", cx);
    click("stop-checking", cx);
    let setup = wait_words("Wrensmith stopped looking", cx);
    assert!(words(setup, cx).join(" ").contains("Not checked"));
    // The next look has an answer.
    fs::remove_file(&hang).unwrap();
    click("check-again", cx);
    wait_work("2.50.0", cx);
    cx.quit();
}

/// Scripts stand in for the tools, which only works on Unix.
#[cfg(unix)]
#[gpui_kit::test]
fn a_missing_tool_is_named_and_the_build_starts_when_it_is_there(cx: &mut TestAppContext) {
    use wrensmith_project::System;
    let mut desk = new_desk();
    desk.system = System::Linux;
    desk.write("os-release", "ID=ubuntu\n").unwrap();
    desk.script("tools/pkg-config", "[ \"$2\" = alsa ] && exit 1; exit 0")
        .unwrap();
    desk.script("tools/ldconfig", "echo libxkbcommon-x11.so.0")
        .unwrap();
    let folder = desk.game("herd", MAIN).unwrap();
    start(&desk, cx);
    wait_id("computer-warning", cx);
    open_folder(&folder, cx);
    click("trust", cx);
    wait_work("Not found: alsa", cx);
    assert!(!folder.join("target").exists());
    // The person installs it, and comes back to the window. Another answer takes longer this time.
    desk.script("tools/pkg-config", "exit 0").unwrap();
    let hang = hang(&desk).unwrap();
    let window = wait_id("project", cx);
    cx.update_window(window, |_, window, _| window.activate_window())
        .unwrap();
    // Nothing is missing any more, so the card names no empty list while it waits.
    wait_so("the card of the check", cx, |cx| {
        let said = words(window, cx).join(" ");
        let is_empty = said.contains("Something is missing") && !said.contains("Not found: alsa");
        assert!(!is_empty, "{said}");
        said.contains("Getting ready to build")
    });
    std::fs::remove_file(hang).unwrap();
    wait_work("The game is built", cx);
}

#[gpui_kit::test]
fn a_long_list_only_draws_what_is_in_the_window(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folders: Vec<_> = (0..100)
        .map(|number| desk.real_game(&format!("game-{number}"), "0.20.1").unwrap())
        .collect();
    remember(&desk, &folders);
    start(&desk, cx);
    let home = wait_words("game-99, ", cx);
    let rows = |cx: &mut TestAppContext| {
        look(home, cx, |window| {
            window.find_all_by_role(Role::ListItem).len()
        })
        .unwrap()
    };
    assert!((5..40).contains(&rows(cx)), "{}", rows(cx));
    // Typing searches at once, because the field has the focus.
    cx.simulate_keystrokes(home, "g a m e - 4 2");
    wait_so("one row", cx, |cx| rows(cx) == 1);
    press(home, "enter", cx);
    wait_words("Do you trust “game-42”?", cx);
}

#[expect(
    clippy::disallowed_methods,
    reason = "the sizes of windows and the places in them are pixels"
)]
/// Long words and large text stay inside the smallest window, on every screen.
#[gpui_kit::test]
fn nothing_leaves_the_smallest_window(cx: &mut TestAppContext) {
    let small = size(px(800.), px(500.));
    let desk = new_desk();
    let folder = desk.game("herd", MAIN).unwrap();
    write(&folder.join(".cargo/config.toml"), "[env]\nA = \"1\"\n").unwrap();
    start(&desk, cx);
    cx.update(|cx| {
        #[cfg(debug_assertions)]
        wrensmith::set_language("en-XA", cx).unwrap();
        let look = Look {
            size: InterfaceSize::LARGEST,
            ..Look::default()
        };
        set_look(look, cx);
    });
    let check = |what: &str, window: AnyWindowHandle, cx: &mut TestAppContext| {
        cx.simulate_window_resize(window, small);
        step(cx);
        look(window, cx, |window| {
            for role in [
                Role::Button,
                Role::Label,
                Role::TextInput,
                Role::RadioButton,
            ] {
                for it in window.find_all_by_role(role) {
                    let bounds = it.bounds();
                    // The row of the menus and the command field scroll by themselves.
                    if bounds.top() < px(100.) || bounds.size.width == px(0.) {
                        continue;
                    }
                    assert!(
                        bounds.left() >= px(0.) && bounds.right() <= small.width,
                        "{what}: {:?} is at {bounds:?}",
                        it.label()
                    );
                }
            }
        })
        .unwrap();
    };
    let home = wait_id("nothing-title", cx);
    check("the empty list", home, cx);
    act(home, "wrensmith::ShowComputer", cx);
    wait_id("part-git", cx);
    check("the computer", home, cx);
    act(home, "wrensmith::NewProject", cx);
    check("a new project", home, cx);
    act(home, "wrensmith::ShowProjects", cx);
    open_folder(&folder, cx);
    wait_id("trust", cx);
    check("the question", home, cx);
    look(home, cx, |window| {
        let trust = window.find("trust").bounds();
        assert!(
            trust.bottom() <= small.height,
            "the buttons stay: {trust:?}"
        );
    });
    let window = click("open-without-trust", cx);
    let window = wait_for("the project", cx, |it| {
        it.try_find("project").is_some() && it.window_handle() != window
    });
    check("the project", window, cx);
}

#[gpui_kit::test]
fn a_question_whose_window_closed_holds_up_nothing(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folder = desk.game("herd", MAIN).unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    click("open-without-trust", cx);
    let window = click("ask-about-trust", cx);
    wait_id("trust", cx);
    act(window, "wrensmith::ShowProjects", cx);
    wait_id("home", cx);
    cx.update_window(window, |_, window, _| window.remove_window())
        .unwrap();
    step(cx);
    open_folder(&folder, cx);
    wait_id("trust", cx);
}

/// A pull or an agent can change what Git starts, and that stops no build.
#[gpui_kit::test]
fn git_that_would_start_something_new_waits_for_an_answer(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folder = desk.game("herd", MAIN).unwrap();
    let config = folder.join(".git/config");
    write(&config, "[core]\n\trepositoryformatversion = 0\n").unwrap();
    write(&folder.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    for name in ["objects", "refs"] {
        fs::create_dir_all(folder.join(".git").join(name)).unwrap();
    }
    start(&desk, cx);
    open_folder(&folder, cx);
    click("trust", cx);
    let window = wait_work("The game is built", cx);
    let said = words(window, cx).join("\n");
    assert!(!said.contains("Git"), "Git starts nothing here: {said}");
    act(window, "wrensmith::CloseProject", cx);
    wait_id("projects", cx);
    let text = "[core]\n\trepositoryformatversion = 0\n\tfsmonitor = \"touch git-ran\"\n";
    fs::write(&config, text).unwrap();
    open_folder(&folder, cx);
    // The project is still trusted, so it builds without a question.
    wait_work("The game is built", cx);
    for answer in ["enter", "allow"] {
        let window = click("look-at-git", cx);
        wait_id("allow-git", cx);
        let said = words(window, cx).join(" ");
        assert!(said.contains("core.fsmonitor = touch git-ran"), "{said}");
        if answer == "enter" {
            press(window, "enter", cx);
        } else {
            click("allow-git", cx);
        }
        wait_so("the end of the question", cx, |cx| {
            look(window, cx, |window| window.find_all("allow-git").is_empty()) == Some(true)
        });
        let has_note = |cx: &mut TestAppContext| {
            look(window, cx, |window| !window.find_all("note-git").is_empty()) == Some(true)
        };
        if answer == "allow" {
            wait_so("the end of the note", cx, |cx| !has_note(cx));
        } else {
            for _ in 0..20 {
                step(cx);
            }
            assert!(has_note(cx), "Enter agrees to nothing");
        }
    }
    assert!(!folder.join("git-ran").exists());
}

/// Nothing of a project goes on without its window.
#[gpui_kit::test]
fn a_build_ends_with_its_window(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folder = desk.game("herd", MAIN).unwrap();
    let beats = r#"fn main() {
        for beat in 0..600 {
            std::fs::write("beat", beat.to_string()).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }"#;
    write(&folder.join("build.rs"), beats).unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    click("trust", cx);
    let beat = || fs::read_to_string(folder.join("beat")).unwrap_or_default();
    assert!(wait_until(LONG, || step(cx), || !beat().is_empty()));
    let window = wait_id("stop", cx);
    act(window, "wrensmith::CloseProject", cx);
    let mut last = (beat(), std::time::Instant::now());
    // It stands still for many times as long as one beat.
    let stands_still = wait_until(
        LONG,
        || step(cx),
        || {
            if beat() != last.0 {
                last = (beat(), std::time::Instant::now());
            }
            last.1.elapsed() > Duration::from_secs(2)
        },
    );
    assert!(stands_still && beat() != "599", "the build goes on");
}

/// The shell of the person can be broken, and then a tool can be missing without a reason.
#[cfg(unix)]
#[gpui_kit::test]
fn a_shell_that_does_not_answer_is_told(cx: &mut TestAppContext) {
    let mut desk = new_desk();
    desk.asks_the_system = true;
    desk.script("shell", "exit 1").unwrap();
    start(&desk, cx);
    wait_work("Your terminal settings are not complete here", cx);
    desk.script("shell", "for command; do :; done\neval \"$command\"")
        .unwrap();
    let window = wait_id("message", cx);
    click("look-again", cx);
    wait_so("the end of the message", cx, |cx| {
        !words(window, cx)
            .join(" ")
            .contains("Your terminal settings")
    });
}

/// This happens on each system, for example on a Linux without `/proc`.
#[gpui_kit::test]
fn an_app_that_can_start_nothing_says_so(cx: &mut TestAppContext) {
    let desk = new_desk();
    start_with(&desk, Err(io::ErrorKind::NotFound.into()), cx);
    wait_words("Wrensmith cannot start other programs", cx);
    let folder = desk.game("herd", MAIN).unwrap();
    open_folder(&folder, cx);
    // Git cannot say where the settings of the person are, so nobody can judge the project.
    wait_words("The project cannot be opened", cx);
    assert!(!folder.join("target").exists());
}

/// Only macOS needs the file of the app for every program.
#[cfg(target_os = "macos")]
#[gpui_kit::test]
fn an_app_that_was_moved_says_so(cx: &mut TestAppContext) {
    let desk = crate::desk::Desk::new("not/there".into()).unwrap();
    let folder = desk.game("herd", MAIN).unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    click("trust", cx);
    wait_words("The build did not start", cx);
}

/// A disk of a network can appear in any folder, and only the system knows in which.
#[cfg(target_os = "macos")]
#[gpui_kit::test]
fn macos_is_asked_where_its_disks_are(cx: &mut TestAppContext) {
    let desk = new_desk();
    let list = "touch \"$HOME/listed\"\necho \"nas:/games on $HOME/games (nfs, nodev)\"";
    desk.script("tools/mount", list).unwrap();
    remember(&desk, &[desk.game("herd", MAIN).unwrap()]);
    start(&desk, cx);
    wait_id("projects", cx);
    wait_so("the question", cx, |_| desk.home().join("listed").is_file());
}

/// GPUI Kit draws this menu itself on Linux. On macOS and Windows it is the system's own, which no
/// test can reach.
#[cfg(target_os = "linux")]
#[gpui_kit::test]
fn a_right_click_on_a_project_has_the_choices_of_its_button(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folder = desk.game("herd", MAIN).unwrap();
    remember(&desk, std::slice::from_ref(&folder));
    start(&desk, cx);
    let home = wait_words("herd", cx);
    let row = look(home, cx, |window| {
        let rows = window.find_all_by_role(Role::ListItem);
        rows.first().map(|row| row.bounds().center())
    });
    let row = row.flatten().unwrap();
    let mut person = gpui_kit::VisualTestContext::from_window(home, cx);
    person.simulate_mouse_down(
        row,
        gpui_kit::MouseButton::Right,
        gpui_kit::Modifiers::default(),
    );
    person.simulate_mouse_up(
        row,
        gpui_kit::MouseButton::Right,
        gpui_kit::Modifiers::default(),
    );
    let shown = words(home, cx);
    for name in ["Open", "Show the folder", "Remove from the list"] {
        assert!(shown.iter().any(|it| it == name), "{name}: {shown:?}");
    }
    assert_eq!(cx.windows().len(), 1, "the project did not open");
    // The menu has the focus, and not the list below it.
    press(home, "escape", cx);
    let shown = words(home, cx);
    assert!(!shown.iter().any(|it| it == "Remove from the list"));
}

/// Close to midnight the day of the person is another one than in universal time.
#[gpui_kit::test]
fn the_list_has_the_days_of_the_person(cx: &mut TestAppContext) {
    for (place, opened, whole) in [
        ("en-NL", "Opened 6 January 2020", "6 January 2020 at 01:30"),
        ("en-US", "Opened January 6, 2020", "January 6, 2020 at 1:30"),
    ] {
        let mut cx = cx.new_app();
        let cx = &mut cx;
        let mut desk = new_desk();
        desk.writing = Writing {
            wishes: Wishes::like(place).unwrap(),
            zone: TimeZone::fixed(jiff::tz::offset(2)),
        };
        let folder = desk.game("herd", MAIN).unwrap();
        let root = ProjectRoot::open(&folder).unwrap();
        let then = "2020-01-05T23:30:00Z".parse().unwrap();
        RecentFile::new(&desk.folders().unwrap())
            .opened(&root, "herd", "herd", then)
            .unwrap();
        start(&desk, cx);
        let home = wait_words(opened, cx);
        let said = words(home, cx).join("\n");
        assert!(said.contains(whole), "{whole}: {said}");
        cx.quit();
    }
}
