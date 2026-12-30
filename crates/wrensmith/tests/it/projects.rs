// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! From the first start to a built game, with real files, real Cargo and real Git on a computer of
//! the test (FST-1, FST-2, FST-3, PRJ-2, PRJ-3, PRJ-4, GIT-6, DSK-5, DSK-9).

use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{fs, io};

use gpui_kit::test::{TestEventExt, TestQueryExt, TestWindowExt};
use gpui_kit::{
    AnyWindowHandle, AppContext, ElementId, MouseButton, OwnedMenu, OwnedMenuItem, Role,
    TestAppContext, VisualTestContext, Window, px, size,
};
use wrensmith::Outside;
use wrensmith::theme::{InterfaceSize, Look, set_look};
use wrensmith_project::recent::RecentFile;
use wrensmith_project::{ProjectRoot, readable};

use crate::desk::{Desk, LONG, wait_until, write};

/// Enough for the disk and the window of a busy computer, where no program has to end.
const SOON: Duration = Duration::from_secs(40);

const MAIN: &str = "fn main() { bevy::run() }\n";

/// A build script that leaves a trace, and waits until the test lets it go on.
const TRAP: &str = r#"fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    std::fs::write("ran", "").unwrap();
    for _ in 0..3000 {
        if std::path::Path::new("go").exists() { return; }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}
"#;

fn new_desk() -> Desk {
    Desk::new(env!("CARGO_BIN_EXE_wrensmith").into()).unwrap()
}

fn start(desk: &Desk, cx: &mut TestAppContext) {
    start_with(desk, Ok(desk.outside()), cx);
}

fn start_with(desk: &Desk, outside: io::Result<Outside>, cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    cx.update(wrensmith::start);
    let folders = desk.folders().unwrap();
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        wrensmith::open_with(&folders, outside, cx);
    });
    cx.run_until_parked();
}

fn step(cx: &TestAppContext) {
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(100));
    cx.run_until_parked();
}

fn look<R>(
    window: AnyWindowHandle,
    cx: &mut TestAppContext,
    look: impl FnOnce(&Window) -> R,
) -> Option<R> {
    let seen = cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        look(window)
    });
    seen.ok()
}

/// Goes on until one of the windows shows this, and returns that window.
fn wait_for(
    what: &str,
    cx: &mut TestAppContext,
    is_there: impl Fn(&Window) -> bool,
) -> AnyWindowHandle {
    let cx = std::cell::RefCell::new(cx);
    let mut found = None;
    wait_until(
        SOON,
        || step(&cx.borrow_mut()),
        || {
            let windows = cx.borrow_mut().windows();
            found = windows
                .into_iter()
                .find(|window| look(*window, &mut cx.borrow_mut(), &is_there) == Some(true));
            found.is_some()
        },
    );
    found.unwrap_or_else(|| panic!("{what} never came: {:?}", all_words(&mut cx.borrow_mut())))
}

fn all_words(cx: &mut TestAppContext) -> Vec<String> {
    let windows = cx.windows().into_iter();
    windows.flat_map(|window| words(window, cx)).collect()
}

fn wait_id(id: impl Into<ElementId>, cx: &mut TestAppContext) -> AnyWindowHandle {
    let id = id.into();
    wait_for(&format!("{id:?}"), cx, |window| {
        !window.find_all(id.clone()).is_empty()
    })
}

/// Waits until a screen reader finds a text in a window.
fn wait_words(text: &str, cx: &mut TestAppContext) -> AnyWindowHandle {
    wait_words_for(SOON, text, cx)
}

/// Waits for a text that comes when another program did its work, such as Cargo.
fn wait_work(text: &str, cx: &mut TestAppContext) -> AnyWindowHandle {
    wait_words_for(LONG, text, cx)
}

fn wait_words_for(limit: Duration, text: &str, cx: &mut TestAppContext) -> AnyWindowHandle {
    let mut found = None;
    let cell = std::cell::RefCell::new(&mut *cx);
    wait_until(
        limit,
        || step(&cell.borrow_mut()),
        || {
            let cx = &mut cell.borrow_mut();
            let windows = cx.windows();
            found = windows
                .into_iter()
                .find(|window| words(*window, cx).iter().any(|it| it.contains(text)));
            found.is_some()
        },
    );
    found.unwrap_or_else(|| panic!("{text} never came: {:?}", all_words(cx)))
}

/// Writes a folder as the app shows it: with `~` where the system has that.
fn shown(desk: &Desk, folder: &Path) -> String {
    match folder.strip_prefix(desk.home()) {
        Ok(inside) if cfg!(unix) => format!("~/{}", inside.display()),
        _ => readable(folder).display().to_string(),
    }
}

/// Goes on until this is so.
fn wait_so(what: &str, cx: &mut TestAppContext, is_so: impl Fn(&mut TestAppContext) -> bool) {
    let cell = std::cell::RefCell::new(&mut *cx);
    let came = wait_until(
        SOON,
        || step(&cell.borrow_mut()),
        || is_so(&mut cell.borrow_mut()),
    );
    assert!(came, "{what} never came: {:?}", all_words(cx));
}

/// Returns everything that a screen reader finds in a window.
fn words(window: AnyWindowHandle, cx: &mut TestAppContext) -> Vec<String> {
    let mut visual = VisualTestContext::from_window(window, cx);
    visual.simulate_accessibility_activation();
    visual.run_until_parked();
    let tree = visual.update(|window, cx| {
        window.render_frame(cx);
        window.debug_a11y_tree_json().unwrap()
    });
    let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
    let nodes = tree["nodes"].as_object().unwrap();
    let texts = nodes.values().flat_map(|node| {
        let aria = &node["aria"];
        [&aria["label"], &aria["value"]].map(|text| text.as_str().map(ToOwned::to_owned))
    });
    texts.flatten().collect()
}

/// Clicks the first thing with this id in the window that has it.
fn click(id: &'static str, cx: &mut TestAppContext) -> AnyWindowHandle {
    let window = wait_id(id, cx);
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        let place = window.find_all(id)[0].bounds().center();
        window.pointer_down(place, MouseButton::Left, cx);
        window.pointer_up(place, MouseButton::Left, cx);
    })
    .unwrap();
    cx.run_until_parked();
    window
}

fn press(window: AnyWindowHandle, key: &str, cx: &mut TestAppContext) {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.press(key, cx);
    })
    .unwrap();
    cx.run_until_parked();
}

fn act(window: AnyWindowHandle, name: &str, cx: &mut TestAppContext) {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        let action = cx.build_action(name, None).unwrap();
        window.dispatch_action(action, cx);
    })
    .unwrap();
    cx.run_until_parked();
}

/// Opens a folder as a person does: the button, and the dialog of the system.
fn open_folder(folder: &Path, cx: &mut TestAppContext) {
    let home = wait_id("home", cx);
    act(home, "wrensmith::OpenProject", cx);
    let folder = folder.to_owned();
    cx.simulate_path_prompt_response(move |_| Some(vec![folder]));
    cx.run_until_parked();
}

/// Returns the items of the File menu, also those in "Open recent".
fn file_menu(cx: &mut TestAppContext) -> Vec<String> {
    fn names(menu: OwnedMenu, found: &mut Vec<String>) {
        for item in menu.items {
            match item {
                OwnedMenuItem::Action { name, .. } => found.push(name),
                OwnedMenuItem::Submenu(menu) => names(menu, found),
                _ => {}
            }
        }
    }
    let menus = cx.update(|cx| cx.get_menus()).unwrap();
    let mut found = Vec::new();
    for menu in menus.into_iter().filter(|menu| menu.name == "File") {
        names(menu, &mut found);
    }
    found
}

fn remember(desk: &Desk, folders: &[PathBuf]) {
    let file = RecentFile::new(&desk.folders().unwrap());
    for folder in folders {
        let name = folder.file_name().unwrap().to_str().unwrap();
        let root = ProjectRoot::open(folder).unwrap();
        file.opened(&root, name, jiff::Timestamp::now()).unwrap();
    }
}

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
    wait_words(&shown(&desk, &desk.games()), cx);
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
    wait_words(&format!("my-game, {}", shown(&desk, &folder)), cx);
    open_folder(&folder, cx);
    let window = wait_work("The build failed", cx);
    let has_note = look(window, cx, |window| !window.find_all("note-git").is_empty());
    assert_eq!(has_note, Some(false));
    assert!(file_menu(cx).contains(&"my-game".to_owned()));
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
    press(home, "down", cx);
    press(home, "enter", cx);
    wait_words("“gone” cannot be opened", cx);
    click("forget", cx);
    wait_so("a list without it", cx, |cx| {
        let mut all = words(home, cx).into_iter().chain(file_menu(cx));
        !all.any(|text| text.contains("gone"))
    });
    assert!(file_menu(cx).contains(&"there".to_owned()));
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
    click("look-again", cx);
    wait_words("The programs that this project can start have changed", cx);
    click("trust", cx);
    wait_work("The game is built", cx);
    // The person takes it back, and it does not build any more.
    let window = wait_id("project", cx);
    act(window, "wrensmith::StopTrusting", cx);
    wait_id("ask-about-trust", cx);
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
    // The person installs it, and comes back to the window.
    desk.script("tools/pkg-config", "exit 0").unwrap();
    let window = wait_id("project", cx);
    cx.update_window(window, |_, window, _| window.activate_window())
        .unwrap();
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
    let desk = Desk::new("not/there".into()).unwrap();
    let folder = desk.game("herd", MAIN).unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    click("trust", cx);
    wait_words("The build did not start", cx);
}
