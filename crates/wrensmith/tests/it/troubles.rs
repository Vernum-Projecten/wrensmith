// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the app says when a folder, a tool or the shell does not do what it should, and how it
//! works from right to left and with large text.

#![expect(
    clippy::disallowed_methods,
    reason = "windows have their size in pixels"
)]

use std::fs;
#[cfg(unix)]
use std::path::PathBuf;

use gpui_kit::test::{TestQueryExt, TestWindowExt};
use gpui_kit::{
    AnyWindowHandle, AppContext, Bounds, Pixels, TestAppContext, VisualTestContext, px, size,
};
use wrensmith::theme::{InterfaceSize, Look, set_look};

use crate::desk::write;
use crate::person::*;

fn bounds(
    id: &'static str,
    window: AnyWindowHandle,
    cx: &mut TestAppContext,
) -> Option<Bounds<Pixels>> {
    look(window, cx, |window| Some(window.try_find(id)?.bounds())).flatten()
}

/// A file that the person chose and that is gone: nothing else starts in its place, and putting it
/// back finds the one of the system.
#[gpui_kit::test]
fn a_chosen_cargo_that_is_gone_is_named_until_it_is_put_back(cx: &mut TestAppContext) {
    let desk = new_desk();
    let gone = desk.home().join("gone").join("cargo");
    let settings = desk.folders().unwrap().settings().join("settings.toml");
    write(
        &settings,
        &format!("programs.cargo = '{}'\n", gone.display()),
    )
    .unwrap();
    start(&desk, cx);
    let home = wait_id("home", cx);
    act(home, "wrensmith::EditorSettings", cx);
    let window = wait_id("text-size", cx);
    // The list of pages.
    click_name("Programs", window, cx);
    wait_work("Nothing is built until you choose another one.", cx);
    assert!(says("Chosen by you", window, cx));
    click_name("Put back: Cargo", window, cx);
    wait_work("With Rust ", cx);
    assert!(!says("Nothing is built until", window, cx));
    assert!(!says("Chosen by you", window, cx));
    cx.quit();
}

/// Another program ends well too, and then nobody knows of a game.
#[cfg(unix)]
#[gpui_kit::test]
fn a_program_that_is_no_cargo_never_gives_a_built_game(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folder = desk.game("herd", MAIN).unwrap();
    let settings = desk.folders().unwrap().settings().join("settings.toml");
    write(&settings, "programs.cargo = '/bin/echo'\n").unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    click("trust", cx);
    wait_work("It is not clear whether the game is built", cx);
    wait_id("build-again", cx);
    wait_words("You chose /bin/echo as Cargo", cx);
    click("open-settings", cx);
    wait_id("text-size", cx);
}

/// It ends with an error and says nothing, so there are no details to point to.
#[cfg(unix)]
#[gpui_kit::test]
fn a_program_that_fails_without_a_word_is_named_in_the_project(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folder = desk.game("herd", MAIN).unwrap();
    let settings = desk.folders().unwrap().settings().join("settings.toml");
    write(&settings, "programs.cargo = '/usr/bin/false'\n").unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    click("trust", cx);
    let window = wait_work("Cargo ended with an error and did not say why.", cx);
    assert!(says("You chose /usr/bin/false as Cargo", window, cx));
    assert!(!says("The details show", window, cx));
}

/// Nothing that a person installs takes the place of the file that they chose.
#[gpui_kit::test]
fn a_chosen_cargo_that_is_gone_asks_for_no_installation(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folder = desk.game("herd", MAIN).unwrap();
    let gone = desk.home().join("gone").join("cargo");
    let settings = desk.folders().unwrap().settings().join("settings.toml");
    write(
        &settings,
        &format!("programs.cargo = '{}'\n", gone.display()),
    )
    .unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    click("trust", cx);
    let window = wait_work(
        "Choose another program, and the build starts by itself.",
        cx,
    );
    assert!(!says("Install this", window, cx));
    assert!(!says("rustup", window, cx));
    click("open-settings", cx);
    let settings = wait_id("text-size", cx);
    click_name("Programs", settings, cx);
    wait_words("Put back: Cargo", cx);
    click_name("Put back: Cargo", settings, cx);
    // The usual one is there, and nobody had to press anything in the project.
    wait_work("The game is built", cx);
}

/// The file is there and starts, and it is another program.
#[cfg(unix)]
#[gpui_kit::test]
fn a_chosen_file_that_is_no_git_is_told(cx: &mut TestAppContext) {
    use std::os::unix::fs::PermissionsExt as _;

    let desk = new_desk();
    let other = desk.home().join("other");
    write(&other, "#!/bin/sh\necho hello\n").unwrap();
    fs::set_permissions(&other, fs::Permissions::from_mode(0o755)).unwrap();
    let settings = desk.folders().unwrap().settings().join("settings.toml");
    write(
        &settings,
        &format!("programs.git = '{}'\n", other.display()),
    )
    .unwrap();
    start(&desk, cx);
    let home = wait_id("home", cx);
    act(home, "wrensmith::EditorSettings", cx);
    let window = wait_id("text-size", cx);
    click_name("Programs", window, cx);
    wait_work("Choose another file, or put the usual program back.", cx);
}

/// A build goes on with the Cargo that it has, also after the person put the usual one back.
#[cfg(unix)]
#[gpui_kit::test]
fn a_build_that_goes_on_with_another_cargo_is_told(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folder = desk.game("herd", MAIN).unwrap();
    write(&folder.join("build.rs"), TRAP).unwrap();
    // The usual one, by another way.
    let usual = PathBuf::from(env!("CARGO"));
    let settings = desk.folders().unwrap().settings().join("settings.toml");
    write(
        &settings,
        &format!("programs.cargo = '{}'\n", usual.display()),
    )
    .unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    click("trust", cx);
    let project = wait_work("Building the game", cx);
    act(project, "wrensmith::EditorSettings", cx);
    let window = wait_id("text-size", cx);
    click_name("Programs", window, cx);
    let words = "What runs now goes on with the Cargo";
    wait_work("With Rust ", cx);
    assert!(!says(words, window, cx), "it is the one that runs");
    click_name("Put back: Cargo", window, cx);
    wait_words(words, cx);
    fs::write(folder.join("go"), "").unwrap();
    // The window has to draw itself again, because nobody touches it.
    wait_so("the end of the words", cx, |cx| {
        let drawn = drawn_words(window, cx);
        !drawn.iter().any(|it| it.contains(words))
    });
}

fn says(part: &str, window: AnyWindowHandle, cx: &mut TestAppContext) -> bool {
    words(window, cx).iter().any(|words| words.contains(part))
}

#[expect(clippy::unwrap_used, reason = "a helper of a test may fail the test")]
fn click_name(name: &str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    let place = look(window, cx, |window| {
        window.find_by_label(name).bounds().center()
    });
    click_at(window, place.unwrap(), cx);
}

/// Says whether somebody else than an administrator runs the tests, who may read everything.
#[cfg(unix)]
fn has_limits(folder: &std::path::Path) -> bool {
    fs::read_dir(folder).is_err()
}

#[cfg(unix)]
#[expect(clippy::unwrap_used, reason = "a helper of a test may fail the test")]
fn allow(folder: &std::path::Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt as _;
    fs::set_permissions(folder, fs::Permissions::from_mode(mode)).unwrap();
}

#[cfg(unix)]
#[expect(clippy::unwrap_used, reason = "a helper of a test may fail the test")]
fn a_message_covers_no_button(has_projects: bool, cx: &mut TestAppContext) {
    let mut desk = new_desk();
    desk.asks_the_system = true;
    desk.script("shell", "exit 3").unwrap();
    if has_projects {
        remember(&desk, &[desk.game("herd", MAIN).unwrap()]);
    }
    start(&desk, cx);
    let page = if has_projects {
        "projects"
    } else {
        "nothing-title"
    };
    let window = wait_id(page, cx);
    cx.simulate_window_resize(window, size(px(1200.), px(760.)));
    wait_id("message", cx);
    read(cx);
    let message = bounds("message", window, cx).unwrap();
    for button in ["new-project", "open-project"] {
        let button = bounds(button, window, cx).unwrap();
        assert!(!message.intersects(&button), "{message:?} {button:?}");
    }
}

#[cfg(unix)]
#[gpui_kit::test]
fn a_message_covers_no_button_of_the_first_start(cx: &mut TestAppContext) {
    a_message_covers_no_button(false, cx);
}

#[cfg(unix)]
#[gpui_kit::test]
fn a_message_covers_no_button_of_the_list(cx: &mut TestAppContext) {
    a_message_covers_no_button(true, cx);
}

#[gpui_kit::test]
fn typing_replaces_the_name_that_the_app_chose(cx: &mut TestAppContext) {
    let desk = new_desk();
    write(&desk.games().join("my-game/notes.txt"), "").unwrap();
    start(&desk, cx);
    let window = click("new-project", cx);
    wait_words("The folder is my-game-2", cx);
    read(cx);
    VisualTestContext::from_window(window, cx).simulate_input("moon");
    wait_words("The folder is moon", cx);
}

#[gpui_kit::test]
fn a_name_without_a_letter_asks_for_a_name_of_the_folder(cx: &mut TestAppContext) {
    let desk = new_desk();
    start(&desk, cx);
    let window = click("new-project", cx);
    read(cx);
    VisualTestContext::from_window(window, cx).simulate_input("?!");
    wait_words("The folder needs a name too", cx);
    let problem = bounds("name-hint", window, cx).unwrap();
    let folder = bounds("choose", window, cx).unwrap();
    assert!(problem.bottom() <= folder.top());
    press(window, "tab", cx);
    VisualTestContext::from_window(window, cx).simulate_input("What now");
    wait_words("The folder is what-now", cx);
    press(window, "enter", cx);
    let project = wait_id("project", cx);
    assert!(desk.games().join("what-now/Cargo.toml").is_file());
    let title = VisualTestContext::from_window(project, cx).window_title();
    assert!(title.is_some_and(|title| title.starts_with("?! - ")));
}

#[gpui_kit::test]
fn escape_leaves_the_page_for_a_new_project(cx: &mut TestAppContext) {
    let desk = new_desk();
    start(&desk, cx);
    let window = click("new-project", cx);
    read(cx);
    press(window, "escape", cx);
    wait_id("nothing-title", cx);
}

#[gpui_kit::test]
fn a_project_whose_folder_is_gone_says_so(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folder = desk.game("herd", MAIN).unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    click("trust", cx);
    wait_work("The game is built", cx);
    fs::rename(&folder, desk.games().join("elsewhere")).unwrap();
    click("run-game", cx);
    wait_work("The folder of this project is not in its place now", cx);
}

#[cfg(unix)]
#[gpui_kit::test]
fn a_folder_without_rights_says_who_can_change_that(cx: &mut TestAppContext) {
    let desk = new_desk();
    let (closed, fixed) = (
        desk.game("closed", MAIN).unwrap(),
        desk.game("fixed", MAIN).unwrap(),
    );
    allow(&closed, 0o000);
    allow(&fixed, 0o555);
    if !has_limits(&closed) {
        return;
    }
    start(&desk, cx);
    open_folder(&closed, cx);
    wait_words("Wrensmith may not read this folder", cx);
    click("cancel", cx);
    open_folder(&fixed, cx);
    click("trust", cx);
    wait_work("Wrensmith may not write in the folder of the project", cx);
    for folder in [closed, fixed] {
        allow(&folder, 0o755);
    }
}

/// The question about one project never stands in the window of another.
#[gpui_kit::test]
fn a_question_has_the_start_screen_and_not_another_project(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folders = ["one", "two"].map(|name| desk.game(name, MAIN).unwrap());
    start(&desk, cx);
    open_folder(&folders[0], cx);
    click("open-without-trust", cx);
    let one = wait_id("project", cx);
    wait_so("one window", cx, |cx| cx.windows().len() == 1);
    act(one, "wrensmith::OpenProject", cx);
    choose_in_the_dialog(&folders[1], cx);
    let asks = wait_id("trust", cx);
    assert_ne!(asks, one);
    // The start screen came for the question only.
    click("cancel", cx);
    wait_so("one window", cx, |cx| cx.windows() == [one]);
    // The way back to all projects is in the window itself.
    click("all-projects", cx);
    let home = wait_id("projects", cx);
    assert!(home != one && cx.windows().len() == 2);
}

/// A tool that works in a terminal is not missing when only the start files are broken.
#[cfg(unix)]
#[gpui_kit::test]
fn a_shell_that_fails_is_named_before_a_tool_that_is_missing(cx: &mut TestAppContext) {
    let mut desk = new_desk();
    desk.asks_the_system = true;
    desk.script("shell", "exit 3").unwrap();
    desk.script(
        "tools/rustc",
        "echo \"error: rustup could not choose a version of rustc to run\" >&2; exit 1",
    )
    .unwrap();
    start(&desk, cx);
    wait_work("Your shell did not tell which variables you have set", cx);
    act(cx.windows()[0], "wrensmith::ShowComputer", cx);
    wait_work("It is here, without a version of Rust to use", cx);
    wait_words("look at the start files of your shell first", cx);
}

/// The start files of a shell say where the tools are, and the app waits for them first.
#[cfg(unix)]
#[gpui_kit::test]
fn a_slow_shell_is_not_called_a_busy_computer(cx: &mut TestAppContext) {
    let mut desk = new_desk();
    desk.asks_the_system = true;
    desk.script("shell", "exec /bin/sleep 100").unwrap();
    start(&desk, cx);
    act(wait_id("home", cx), "wrensmith::ShowComputer", cx);
    let setup = wait_words("Still waiting for your shell", cx);
    let said = words(setup, cx).join(" ");
    assert!(!said.contains("virus scanner"), "{said}");
    click("stop-checking", cx);
    wait_words("Wrensmith stopped looking", cx);
}

/// A person whose shell never ends its start files can really have no Rust, or have it where only the shell knows.
/// Nobody can tell, so the app says both, from the start screen to the build.
#[cfg(unix)]
#[gpui_kit::test]
fn a_tool_that_was_not_seen_keeps_its_help_and_its_doubt(cx: &mut TestAppContext) {
    // The app looks there too, and then it finds the Rust of this computer.
    let usual = ["/usr/bin", "/usr/local/bin", "/opt/homebrew/bin", "/bin"];
    if let Some(folder) = usual
        .iter()
        .find(|it| std::path::Path::new(it).join("rustc").exists())
    {
        eprintln!("NOT TESTED: this computer has Rust in {folder}, so the app always sees it");
        return;
    }
    let mut desk = new_desk();
    desk.asks_the_system = true;
    desk.script("shell", "exit 3").unwrap();
    desk.set("PATH", desk.path("tools"));
    let folder = desk.game("herd", MAIN).unwrap();
    start(&desk, cx);
    wait_words("Your terminal settings are not complete here", cx);
    wait_words("Wrensmith did not find something that a game needs", cx);
    act(wait_id("home", cx), "wrensmith::ShowComputer", cx);
    wait_words("Wrensmith did not find everything", cx);
    for words in [
        "Not found. It can still be here",
        "Try it in your terminal first",
        "look at the start files of your shell first",
        "https://sh.rustup.rs",
    ] {
        wait_words(words, cx);
    }
    open_folder(&folder, cx);
    click("trust", cx);
    wait_work("Wrensmith did not find what the build needs", cx);
    wait_work("https://sh.rustup.rs", cx);
    wait_work("look at the start files of your shell first", cx);
    assert!(!folder.join("target").exists());
    let window = wait_id("project", cx);
    // The bar below says the same as the card.
    let said = words(window, cx).join(" ");
    assert!(!said.contains("Something is missing"), "{said}");
    // The person repairs the shell, which knows where Rust is, and comes back to the window.
    let cargo = std::path::Path::new(env!("CARGO")).parent().unwrap();
    // The folder with the tools comes first. It has the libraries of Bevy on a Linux computer without them.
    let (tools, rest) = (desk.path("tools"), std::env::var("PATH").unwrap());
    let knows = format!(
        "export PATH='{}:{}:{rest}'",
        tools.display(),
        cargo.display()
    );
    desk.script(
        "shell",
        &format!("{knows}\nfor command; do :; done\neval \"$command\""),
    )
    .unwrap();
    cx.update_window(window, |_, window, _| window.activate_window())
        .unwrap();
    wait_work("The game is built", cx);
    let said = all_words(cx).join(" ");
    assert!(!said.contains("Your terminal settings"), "{said}");
}

#[gpui_kit::test]
fn the_question_tells_an_unknown_bevy_and_code_from_outside(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folder = desk.games().join("odd");
    let manifest = "[package]\nname = \"odd\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
        [dependencies]\nbevy = { git = \"https://example.com/bevy\" }\n\
        shared = { path = \"../shared\" }\n[workspace]\n";
    write(&folder.join("Cargo.toml"), manifest).unwrap();
    write(&folder.join("src/main.rs"), MAIN).unwrap();
    let shared = "[package]\nname = \"shared\"\nversion = \"0.1.0\"\n";
    write(&desk.games().join("shared/Cargo.toml"), shared).unwrap();
    write(&desk.games().join("shared/src/lib.rs"), "").unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    let window = wait_id("trust", cx);
    let said = words(window, cx);
    let has = |text: &str| said.iter().any(|it| it.contains(text));
    assert!(has("does not know which version of Bevy"), "{said:?}");
    assert!(has("It uses code from another folder"), "{said:?}");
    assert!(!has("Some files of the project cannot be read"));
    assert!(has(
        "does not ask again when its code or a build script changes"
    ));
}

/// Git that says nothing about its settings may hide a program, so the app uses no Git.
#[cfg(unix)]
#[gpui_kit::test]
fn git_without_an_answer_is_not_used_and_asked_again(cx: &mut TestAppContext) {
    let desk = new_desk();
    let git = "case \" $* \" in *\" var \"*) echo x >> \"$HOME/asked\"\n\
        [ -e \"$HOME/repaired\" ] || exit 3;; esac\nPATH=\"${PATH#*:}\" exec git \"$@\"";
    desk.script("tools/git", git).unwrap();
    let folder = desk.game("herd", MAIN).unwrap();
    repository(&folder, "");
    start(&desk, cx);
    open_folder(&folder, cx);
    wait_words("It is not known what Git starts here", cx);
    click("trust", cx);
    wait_words("Git did not say where your own settings are", cx);
    let asked = fs::read_to_string(desk.home().join("asked")).unwrap();
    assert!(
        asked.lines().count() >= 2,
        "one answer that fails is no answer"
    );
    fs::write(desk.home().join("repaired"), "").unwrap();
    click("look-at-git", cx);
    wait_so("an answer about Git", cx, |cx| {
        !all_words(cx)
            .iter()
            .any(|text| text.contains("Git did not say where"))
    });
}

/// No game goes on alone when the app is gone.
#[gpui_kit::test]
fn the_end_of_the_app_ends_what_it_started(cx: &mut TestAppContext) {
    let desk = new_desk();
    let main = "fn main() { for beat in 0..30_000 { \
        std::fs::write(\"beat\", beat.to_string()).unwrap(); \
        std::thread::sleep(std::time::Duration::from_millis(20)); } }";
    let folder = desk.game("herd", main).unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    click("trust", cx);
    wait_work("The game is built", cx);
    click("run-game", cx);
    let beat = || fs::read_to_string(folder.join("beat")).unwrap_or_default();
    wait_so("the game", cx, |_| !beat().is_empty());
    // This keeps the project and its game, so only the end of the app can end the program.
    let window = wait_id("project", cx);
    let kept = cx.update_window(window, |view, _, _| view).unwrap();
    // No background thread of GPUI has time before the end of the app.
    cx.executor().set_block_on_ticks(0..=0);
    cx.quit();
    // NOTE: this proves that the app ends the game, and not how soon. A busy computer needs a moment.
    crate::playing::wait_for_the_end(&folder, cx);
    drop(kept);
}

/// The bar at the side stands at the end of the line, and every screen draws.
///
/// A release has no language from right to left yet. The test language of a debug build is one.
#[cfg(debug_assertions)]
#[gpui_kit::test]
fn the_screens_work_from_right_to_left(cx: &mut TestAppContext) {
    use gpui_kit::base::LayoutDirection;

    let desk = new_desk();
    let folder = desk.game("herd", MAIN).unwrap();
    remember(&desk, std::slice::from_ref(&folder));
    desk.speak("ar-XB").unwrap();
    start(&desk, cx);
    assert_eq!(
        cx.update(|cx| LayoutDirection::global(cx)),
        LayoutDirection::Rtl
    );
    let is_left_of = |first, second, window, cx: &mut TestAppContext| {
        let [first, second] = [first, second].map(|id| bounds(id, window, cx).unwrap());
        assert!(first.right() <= second.left(), "{first:?} {second:?}");
    };
    let home = wait_id("projects", cx);
    // The bar at the side is at the right now.
    let list = bounds("project-list", home, cx).unwrap();
    assert!(list.left() < px(1.), "{list:?}");
    is_left_of("new-project", "open-project", home, cx);
    // It stands at the end of the bar at the top.
    let find = bounds("find-command", home, cx).unwrap();
    assert!(find.right() < list.right() / 2., "{find:?}");
    #[cfg(target_os = "macos")]
    assert!(
        find.left() >= px(80.),
        "the window buttons are there: {find:?}"
    );
    click("new-project", cx);
    wait_id("create", cx);
    is_left_of("choose", "back", home, cx);
    is_left_of("create", "back", home, cx);
    press(home, "escape", cx);
    wait_id("projects", cx);
    press(home, "enter", cx);
    let window = wait_id("trust", cx);
    is_left_of("open-without-trust", "cancel", window, cx);
    click("trust", cx);
    let window = wait_id("run-game", cx);
    is_left_of("run-game", "all-projects", window, cx);
    is_left_of("build-again", "run-game", window, cx);
}

/// Two hundred percent in the smallest window, with nothing but the keyboard.
#[gpui_kit::test]
fn a_new_project_is_made_with_the_keyboard_at_the_largest_size(cx: &mut TestAppContext) {
    let desk = new_desk();
    start(&desk, cx);
    let window = wait_id("home", cx);
    cx.simulate_window_resize(window, size(px(800.), px(500.)));
    let look_now = Look {
        size: InterfaceSize::LARGEST,
        ..Look::default()
    };
    cx.update(|cx| set_look(look_now, cx));
    cx.run_until_parked();
    let keys = if cfg!(target_os = "macos") {
        "cmd-shift-n"
    } else {
        "ctrl-shift-n"
    };
    press(window, keys, cx);
    wait_id("create", cx);
    read(cx);
    for _ in 0..30 {
        let has_focus = look(window, cx, |window| window.find("create").focused());
        if has_focus == Some(Some(true)) {
            break;
        }
        press(window, "tab", cx);
    }
    // What has the focus is in view.
    let button = bounds("create", window, cx).unwrap();
    assert!(
        button.top() >= px(0.) && button.bottom() <= px(500.),
        "{button:?}"
    );
    press(window, "enter", cx);
    wait_id("project", cx);
    assert!(desk.games().join("my-game/Cargo.toml").is_file());
}
