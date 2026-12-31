// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The window with the editor settings, with the files that a person can have.

use std::error::Error;
use std::fs;
use std::path::Path;

use gpui_kit::test::{TestEventExt, TestQueryExt, TestWindowExt};
use gpui_kit::{AnyWindowHandle, HeadlessAppContext, MouseButton, px, size};
use wrensmith::EditorSettings;

use crate::desk;
use crate::messages::{Made, open};
use crate::projects::{Scene, new_desk};
use crate::{newest, picture, resize};

const KEYS: &str = "[shortcuts]\n\"wrensmith::Larger\" = \"banana\"\n\
                    \"wrensmith::Smaller\" = [\"ctrl-alt-l\", \"ctrl-k ctrl-m\"]\n\
                    \"wrensmith::NormalSize\" = \"ctrl-alt-l\"\n";
/// Shortcuts that belong to no command.
const LOST: &str = "[shortcuts]\n\"wrensmith::Gone\" = 5\n\"wrensmith::Old\" = \"banana\"\n\
                    \"wrensmith::Duplicat\" = \"ctrl-alt-d\"\n";
const PROGRAMS: &str = "[programs]\ngit = \"/not/there/git\"\ncargo = \"cargo\"\n";

/// What is wrong stands on another page, so a message says it.
const ELSEWHERE: &str = "[programs]\ngit = \"git\"\n[interface]\nlanguage = \"xx\"\n";

/// The name of a picture, the settings file, the page, and what a person does there.
const FILES: [(&str, &str, &str, &[&str]); 11] = [
    ("nothing-chosen", "", "General", &[]),
    ("dark", "[interface]\ntheme = \"dark\"\n", "General", &[]),
    (
        "light-wrong",
        "[interface]\ntheme = \"light\"\ntext_size = \"huge\"\nlanguage = \"nl\"\n",
        "General",
        &[],
    ),
    (
        "dark-strong",
        "[interface]\ntheme = \"dark\"\ncontrast = \"strong\"\n",
        "General",
        &[],
    ),
    ("shortcuts", "", "Shortcuts", &[]),
    ("shortcuts-chosen", KEYS, "Shortcuts", &["search"]),
    ("shortcut-taken", KEYS, "Shortcuts", &["search", "ask"]),
    ("shortcuts-lost", LOST, "Shortcuts", &[]),
    ("programs", "", "Programs", &[]),
    ("message", ELSEWHERE, "General", &[]),
    ("programs-gone", PROGRAMS, "Programs", &[]),
];

pub(crate) fn draw_all(to: &Path) -> Made {
    for (name, text, page, steps) in FILES {
        one(to, name, text, page, steps)?;
        if matches!(page, "General") && !matches!(name, "dark" | "message") {
            continue;
        }
        // The same with the largest text, in the smallest window too.
        let large = if text.contains("[interface]") {
            text.replace("[interface]\n", "[interface]\ntext_size = 200\n")
        } else {
            format!("{text}[interface]\ntext_size = 200\n")
        };
        // With large text the row stands below the window, where nothing can click it.
        if steps.contains(&"ask") {
            continue;
        }
        one(to, &format!("{name}-200"), &large, page, steps)?;
        one(to, &format!("{name}-smallest-200"), &large, page, steps)?;
    }
    programs_that_do_not_work(to)
}

/// Two programs that are gone, and a Git that is another program, as the check of the computer finds them.
fn programs_that_do_not_work(to: &Path) -> Made {
    let other = if cfg!(windows) {
        r"C:\Windows\System32\whoami.exe"
    } else {
        "/bin/echo"
    };
    let gone = if cfg!(windows) {
        r"C:\gone\git.exe"
    } else {
        "/gone/git"
    };
    let both = format!(
        "[programs]\ngit = '{gone}'\ncargo = '{}'\n",
        gone.replace("git", "cargo")
    );
    let one = format!("[programs]\ngit = '{other}'\n");
    for (name, text, count) in [("gone", both, 2), ("another", one, 1)] {
        let desk = new_desk()?;
        desk::write(&desk.folders()?.settings().join("settings.toml"), &text)?;
        let mut scene = Scene::open(desk)?;
        scene.wait_for("home")?;
        scene.run("wrensmith::EditorSettings", None)?;
        scene.wait_for("text-size")?;
        let window = scene.window().ok_or("no window")?;
        click("Programs", window, &mut scene.cx)?;
        scene.wait("the words", &|window| {
            window.find_all("does-not-work").len() >= count
        })?;
        scene.draw(&format!("settings-program-{name}"), to)?;
    }
    Ok(())
}

#[expect(clippy::disallowed_methods, reason = "the sizes of windows are pixels")]
fn one(to: &Path, name: &str, text: &str, page: &str, steps: &[&str]) -> Made {
    let around = tempfile::tempdir()?;
    fs::create_dir_all(around.path().join("settings"))?;
    fs::write(around.path().join("settings/settings.toml"), text)?;
    let mut cx = open(around.path());
    newest(&mut cx, 1)?;
    cx.update(|cx| cx.dispatch_action(&EditorSettings));
    let window = newest(&mut cx, 2)?;
    if name.contains("smallest") {
        resize(&mut cx, window, size(px(640.), px(440.)))?;
    }
    if steps.contains(&"search") {
        press(&["e", "r"], window, &mut cx)?;
    }
    click(page, window, &mut cx)?;
    if steps.contains(&"ask") {
        click("Change the shortcut: Larger", window, &mut cx)?;
        press(&["ctrl-alt-l"], window, &mut cx)?;
    }
    picture(&mut cx, window, &to.join(format!("settings-{name}.png")))
}

fn click(name: &str, window: AnyWindowHandle, cx: &mut HeadlessAppContext) -> Made {
    cx.run_until_parked();
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.render_frame(cx);
        let place = window.find_by_label(name).bounds().center();
        window.pointer_down(place, MouseButton::Left, cx);
        window.pointer_up(place, MouseButton::Left, cx);
    })?;
    cx.run_until_parked();
    Ok::<_, Box<dyn Error>>(())
}

fn press(keys: &[&str], window: AnyWindowHandle, cx: &mut HeadlessAppContext) -> Made {
    for key in keys {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.press(key, cx);
        })?;
        cx.run_until_parked();
    }
    Ok(())
}
