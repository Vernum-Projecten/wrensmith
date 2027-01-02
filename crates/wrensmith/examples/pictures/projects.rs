// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The start screen, the questions before a project opens, and the page of a project. Each one
//! comes from real files, tools and builds on a computer of its own.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::test::{ElementSnapshot, TestEventExt, TestWindowExt};
use gpui_kit::{
    AnyWindowHandle, HeadlessAppContext, MouseButton, Pixels, Point, Size, Window, platform, point,
    px, size,
};
use wrensmith::theme::{self, Brightness, Contrast, InterfaceSize, Look, set_look};
use wrensmith_project::recent::RecentFile;
use wrensmith_project::{ProjectRoot, System};

use super::desk::{self, Desk, LONG, wait_until};
use super::frame::type_keys;
use super::{picture, resize};

pub(crate) type Made = Result<(), Box<dyn Error>>;

/// Lets a build wait until the picture is made.
pub(crate) const WAITS: &str = "fn main() {\n    println!(\"cargo::rerun-if-changed=build.rs\");\n    \
                     for _ in 0..600 {\n        std::thread::sleep(std::time::Duration::from_millis(100));\n    }\n}\n";

/// The app on a computer of its own.
pub(crate) struct Scene {
    pub(crate) cx: HeadlessAppContext,
    /// Ends the app before its folder goes away.
    desk: Desk,
    /// The window that had what the scene waited for last.
    window: Option<AnyWindowHandle>,
    /// The 3D view is in the pictures.
    pub(crate) has_view: bool,
}

pub(crate) fn draw_all(to: &Path) -> Made {
    right_to_left(to)?;
    home(to)?;
    menu(to)?;
    computers(to)?;
    #[cfg(unix)]
    waits(to)?;
    new_project(to)?;
    refusals(to)?;
    questions(to)?;
    builds(to)?;
    chosen_cargo(to)?;
    library(to)?;
    reasons(to)?;
    games(to)
}

pub(crate) fn new_desk() -> Result<Desk, Box<dyn Error>> {
    Ok(Desk::new(std::env::current_exe()?)?)
}

impl Scene {
    pub(crate) fn open(desk: Desk) -> Result<Self, Box<dyn Error>> {
        let text = platform::current_platform(true).text_system();
        let mut cx = HeadlessAppContext::with_platform(
            text,
            Arc::new(wrensmith::Icons),
            platform::current_headless_renderer,
        );
        cx.allow_parking();
        cx.update(wrensmith::start);
        let (folders, outside) = (desk.folders()?, desk.outside());
        cx.update(|cx| {
            desk.is_used_by(cx);
            cx.set_reduce_motion(true);
            wrensmith::open_with(&folders, Ok(outside), cx);
        });
        Ok(Self {
            cx,
            desk,
            window: None,
            has_view: false,
        })
    }

    pub(crate) fn window(&mut self) -> Option<AnyWindowHandle> {
        let open = self.cx.update(|cx| cx.windows());
        let last = self.window.filter(|window| open.contains(window));
        last.or_else(|| open.last().copied())
    }

    /// Goes on until something with this id is in the window.
    pub(crate) fn wait_for(&mut self, id: &'static str) -> Made {
        self.wait(id, &|window| !window.find_all(id).is_empty())
    }

    pub(crate) fn wait(&mut self, what: &str, is_there: &dyn Fn(&Window) -> bool) -> Made {
        let mut seen_in = None;
        let cx = std::cell::RefCell::new(&mut self.cx);
        let found = wait_until(
            LONG,
            || {
                let cx = cx.borrow_mut();
                cx.run_until_parked();
                cx.advance_clock(Duration::from_millis(100));
                cx.run_until_parked();
            },
            || {
                let mut cx = cx.borrow_mut();
                let windows = cx.update(|cx| cx.windows());
                seen_in = windows.into_iter().find(|window| {
                    let seen = cx.update_window(*window, |_, window, cx| {
                        window.render_frame(cx);
                        is_there(window)
                    });
                    seen.unwrap_or(false)
                });
                seen_in.is_some()
            },
        );
        if found {
            self.window = seen_in;
            Ok(())
        } else {
            Err(format!("{what} never came").into())
        }
    }

    pub(crate) fn click(&mut self, id: &'static str) -> Made {
        self.wait_for(id)?;
        let window = self.window().ok_or("no window")?;
        // A question takes no click before a person can have read it, and none while its window is behind another one.
        self.cx.update_window(window, |_, window, cx| {
            window.activate_window();
            window.render_frame(cx);
        })?;
        self.cx.run_until_parked();
        self.cx.advance_clock(Duration::from_secs(1));
        self.cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            // Several rows can have the same button, and the first one is enough.
            let place = window.find_all(id).first().map(ElementSnapshot::bounds);
            if let Some(place) = place {
                window.pointer_down(place.center(), MouseButton::Left, cx);
                window.pointer_up(place.center(), MouseButton::Left, cx);
            }
        })?;
        self.cx.run_until_parked();
        Ok(())
    }

    pub(crate) fn run(&mut self, name: &str, data: Option<serde_json::Value>) -> Made {
        let window = self.window().ok_or("no window")?;
        self.cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            let action = cx.build_action(name, data)?;
            window.dispatch_action(action, cx);
            Ok::<_, Box<dyn Error>>(())
        })??;
        self.cx.run_until_parked();
        Ok(())
    }

    /// Opens a folder as the list of projects does.
    pub(crate) fn open_folder(&mut self, folder: &Path) -> Made {
        self.wait_for("home")?;
        let folder = folder.to_str().ok_or("no text")?;
        self.run(
            "projects::OpenRecent",
            Some(serde_json::json!({ "folder": folder })),
        )
    }

    /// Lets everything find its place. The engine draws the new size in its own process.
    pub(crate) fn settle(&mut self) -> Made {
        let window = self.window().ok_or("no window")?;
        for _ in 0..if self.has_view { 40 } else { 5 } {
            self.cx.advance_clock(Duration::from_millis(100));
            self.cx.run_until_parked();
            self.cx
                .update_window(window, |_, window, cx| window.render_frame(cx))?;
            if self.has_view {
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        Ok(())
    }

    /// Makes the pictures: light and dark, and large text in the smallest window.
    #[expect(clippy::disallowed_methods, reason = "the sizes of windows are pixels")]
    pub(crate) fn draw(&mut self, name: &str, to: &Path) -> Made {
        let (large, small) = (size(px(1440.), px(900.)), size(px(800.), px(500.)));
        let usual = Contrast::Normal;
        self.draw_each(
            name,
            to,
            [
                (Brightness::Light, usual, 100, large, "light"),
                (Brightness::Dark, usual, 100, large, "dark"),
                (Brightness::Dark, usual, 100, small, "dark-smallest"),
                (Brightness::Light, usual, 200, small, "light-smallest-200"),
            ],
        )
    }

    /// Makes the window as small as it gets.
    #[expect(clippy::disallowed_methods, reason = "the sizes of windows are pixels")]
    pub(crate) fn make_smallest(&mut self) -> Made {
        let window = self.window().ok_or("no window")?;
        resize(&mut self.cx, window, size(px(800.), px(500.)))?;
        self.settle()
    }

    /// Makes the window as small as it gets, with the largest text.
    pub(crate) fn make_smallest_at_200(&mut self) -> Made {
        self.make_at_200(800., 500.)
    }

    /// Gives the window this size, with the largest text.
    #[expect(clippy::disallowed_methods, reason = "the sizes of windows are pixels")]
    pub(crate) fn make_at_200(&mut self, width: f32, height: f32) -> Made {
        let look = Look {
            brightness: Brightness::Light,
            contrast: Contrast::Normal,
            size: InterfaceSize::new(200),
        };
        self.take_look(look, size(px(width), px(height)))?;
        self.settle()
    }

    /// Makes one picture of the window as it is. Another size would take the pointer away.
    pub(crate) fn draw_now(&mut self, name: &str, to: &Path) -> Made {
        let window = self.window().ok_or("no window")?;
        picture(
            &mut self.cx,
            window,
            &to.join(format!("projects-{name}.png")),
        )
    }

    /// Makes the light and the dark picture of the usual size.
    #[expect(clippy::disallowed_methods, reason = "the sizes of windows are pixels")]
    pub(crate) fn draw_usual(&mut self, name: &str, to: &Path) -> Made {
        let (usual, large) = (Contrast::Normal, size(px(1440.), px(900.)));
        self.draw_each(
            name,
            to,
            [
                (Brightness::Light, usual, 100, large, "light"),
                (Brightness::Dark, usual, 100, large, "dark"),
            ],
        )
    }

    /// Makes the pictures of a tip, with the pointer where it belongs. It goes when the window gets another size, so the
    /// pointer comes back for each one.
    #[expect(clippy::disallowed_methods, reason = "the sizes of windows are pixels")]
    pub(crate) fn draw_each_tip(
        &mut self,
        name: &str,
        to: &Path,
        place: &dyn Fn(&Window) -> Option<Point<Pixels>>,
    ) -> Made {
        let (large, small) = (size(px(1440.), px(900.)), size(px(800.), px(500.)));
        let (light, dark) = (Brightness::Light, Brightness::Dark);
        for (brightness, contrast, percent, size, end) in [
            (light, Contrast::Normal, 100, large, "light"),
            (dark, Contrast::Normal, 100, large, "dark"),
            (dark, Contrast::Strong, 100, large, "dark-strong"),
            (light, Contrast::Normal, 200, small, "light-smallest-200"),
        ] {
            let look = Look {
                brightness,
                contrast,
                size: InterfaceSize::new(percent),
            };
            self.take_look(look, size)?;
            self.settle()?;
            let window = self.window().ok_or("no window")?;
            self.cx.update_window(window, |_, window, cx| {
                window.render_frame(cx);
                window.pointer_move(point(px(1.), px(1.)), None, cx);
                let at = place(window).ok_or("nothing to rest on")?;
                window.pointer_move(at, None, cx);
                Ok::<_, Box<dyn Error>>(())
            })??;
            self.settle()?;
            self.draw_now(&format!("{name}-{end}"), to)?;
        }
        Ok(())
    }

    /// Makes two more pictures, in the strong contrast.
    #[expect(clippy::disallowed_methods, reason = "the sizes of windows are pixels")]
    pub(crate) fn draw_strong(&mut self, name: &str, to: &Path) -> Made {
        let large = size(px(1440.), px(900.));
        self.draw_each(
            name,
            to,
            [
                (
                    Brightness::Light,
                    Contrast::Strong,
                    100,
                    large,
                    "light-strong",
                ),
                (
                    Brightness::Dark,
                    Contrast::Strong,
                    100,
                    large,
                    "dark-strong",
                ),
            ],
        )
    }

    /// Makes the picture of the smallest window with text at 200%, with something open that only this size has.
    #[expect(clippy::disallowed_methods, reason = "the sizes of windows are pixels")]
    pub(crate) fn draw_smallest(
        &mut self,
        name: &str,
        to: &Path,
        opens: impl FnOnce(&mut Self) -> Made,
    ) -> Made {
        let look = Look {
            brightness: Brightness::Dark,
            size: InterfaceSize::new(200),
            ..Look::default()
        };
        self.take_look(look, size(px(800.), px(500.)))?;
        opens(self)?;
        self.settle()?;
        self.draw_now(name, to)?;
        let window = self.window().ok_or("no window")?;
        self.cx
            .update_window(window, |_, window, cx| window.press("escape", cx))?;
        self.take_look(Look::default(), size(px(1440.), px(900.)))
    }

    fn take_look(&mut self, look_of: Look, of: Size<Pixels>) -> Made {
        let window = self.window().ok_or("no window")?;
        // The settings of the app count again after each look at their file. A person chooses
        // through them, and this does not.
        for _ in 0..50 {
            self.cx.update(|cx| set_look(look_of, cx));
            resize(&mut self.cx, window, of)?;
            self.settle()?;
            if self.cx.update(|cx| theme::look(cx)) == look_of {
                break;
            }
        }
        if self.cx.update(|cx| theme::look(cx)) != look_of {
            return Err("the look does not stay".into());
        }
        Ok(())
    }

    #[expect(clippy::disallowed_methods, reason = "the sizes of windows are pixels")]
    fn draw_each(
        &mut self,
        name: &str,
        to: &Path,
        looks: impl IntoIterator<Item = (Brightness, Contrast, u16, Size<Pixels>, &'static str)>,
    ) -> Made {
        let window = self.window().ok_or("no window")?;
        let large = size(px(1440.), px(900.));
        for (brightness, contrast, percent, of, look) in looks {
            let look_of = Look {
                brightness,
                contrast,
                size: InterfaceSize::new(percent),
            };
            self.take_look(look_of, of)?;
            picture(
                &mut self.cx,
                window,
                &to.join(format!("projects-{name}-{look}.png")),
            )?;
        }
        self.cx.update(|cx| set_look(Look::default(), cx));
        resize(&mut self.cx, window, large)
    }
}

/// Puts projects in the list, the last one first.
fn remember(desk: &Desk, folders: &[(PathBuf, &str, i64)]) -> Made {
    let file = RecentFile::new(&desk.folders()?);
    let now = jiff::Timestamp::now();
    for (folder, name, minutes) in folders.iter().rev() {
        let then = now - jiff::SignedDuration::from_mins(*minutes);
        let package = folder.file_name().and_then(|name| name.to_str());
        let package = package.ok_or("no text")?;
        file.opened(&ProjectRoot::open(folder)?, package, name, then)?;
    }
    Ok(())
}

/// The menu of projects with one, with a few and with many.
pub(crate) fn menu(to: &Path) -> Made {
    let desk = new_desk()?;
    let game = desk.game("evolution", "fn main() { bevy::run() }\n")?;
    let mut scene = Scene::open(desk)?;
    scene.open_folder(&game)?;
    scene.click("trust")?;
    scene.wait_for("project")?;
    scene.click("project-menu")?;
    scene.draw("menu-one", to)?;
    drop(scene);

    let desk = new_desk()?;
    let mut listed = Vec::new();
    for (folder, name) in [
        ("evolution", "evolution"),
        ("creature-lab", "Creature Lab"),
        ("little-world", "Little World"),
        ("space-race", "Space Race"),
        (
            "school/year-three/second-half/the-very-long-voyage-of-the-smallest-ship",
            "The Very Long Voyage of the Smallest Ship in the Widest Sea",
        ),
        ("puzzle-dungeon", "Puzzle Dungeon"),
        ("生き物", "生き物"),
    ] {
        let game = desk.game(folder, "fn main() { bevy::run() }\n")?;
        let manifest = game.join("Cargo.toml");
        let text = fs::read_to_string(&manifest)?;
        let title = format!("{text}\n[package.metadata.wrensmith]\nname = \"{name}\"\n");
        desk::write(&manifest, &title)?;
        listed.push((game, name, 60));
    }
    for number in 1..=12 {
        let game = desk.game(&format!("trial-{number}"), "fn main() {}\n")?;
        listed.push((game, "Trial", 90_000));
    }
    remember(&desk, &listed)?;
    let (gone, _, _) = listed.get(3).ok_or("no fourth project")?;
    fs::remove_dir_all(gone)?;
    let mut scene = Scene::open(desk)?;
    scene.wait_for("projects")?;
    scene.draw("menu-home", to)?;
    for (game, _, _) in listed.iter().take(2).rev() {
        let folder = game.to_str().ok_or("no text")?;
        let data = serde_json::json!({ "folder": folder });
        scene.run("projects::OpenRecent", Some(data))?;
        scene.click("trust")?;
        scene.wait_for("project")?;
        scene.settle()?;
    }
    scene.draw("menu-closed", to)?;
    scene.click("project-menu")?;
    scene.draw("menu-many", to)?;
    scene.draw_strong("menu-many", to)?;
    let window = scene.window().ok_or("no window")?;
    type_keys(&mut scene.cx, window, "l a b");
    scene.draw("menu-search", to)?;
    type_keys(&mut scene.cx, window, "x x");
    scene.draw("menu-nothing", to)
}

fn home(to: &Path) -> Made {
    let mut scene = Scene::open(new_desk()?)?;
    scene.wait_for("nothing-title")?;
    scene.draw("home-empty", to)?;
    drop(scene);

    let desk = new_desk()?;
    let mut listed = Vec::new();
    for (name, minutes) in [
        ("evolution", 10),
        ("snow-herd", 60 * 26),
        ("dune-runners", 60 * 24 * 12),
        ("night-watch", 60 * 24 * 40),
        ("old-prototype", 60 * 24 * 60),
    ] {
        listed.push((desk.real_game(name, "0.20.1")?, name, minutes));
    }
    remember(&desk, &listed)?;
    fs::remove_dir_all(desk.games().join("old-prototype"))?;
    let mut scene = Scene::open(desk)?;
    scene.wait_for("projects")?;
    scene.draw("home", to)?;
    scene.click("more")?;
    scene.draw("home-more", to)?;
    drop(scene);

    let desk = new_desk()?;
    let folders = desk.folders()?;
    desk::write(&folders.data().join("recent.toml"), "[[[")?;
    let mut scene = Scene::open(desk)?;
    scene.wait_for("nothing-title")?;
    scene.draw("home-damaged", to)
}

/// The check of the computer on each system, with nothing there and with everything.
fn computers(to: &Path) -> Made {
    let mut scene = Scene::open(new_desk()?)?;
    scene.wait_for("home")?;
    scene.run("wrensmith::ShowComputer", None)?;
    scene.wait_for("part-git")?;
    scene.wait("the answers", &|window| {
        window
            .try_find("check-again")
            .is_some_and(|it| it.disabled() != Some(true))
    })?;
    scene.draw("computer-ready", to)?;
    for (system, name) in [
        (System::MacOs, "macos"),
        (System::Windows, "windows"),
        (System::Linux, "linux"),
    ] {
        let mut desk = new_desk()?;
        desk.system = system;
        desk.set("PATH", desk.path("tools"));
        desk::write(&desk.path("os-release"), "ID=ubuntu\n")?;
        let mut scene = Scene::open(desk)?;
        scene.wait_for("computer-warning")?;
        if system == System::Linux {
            scene.draw("home-tools-missing", to)?;
        }
        scene.run("wrensmith::ShowComputer", None)?;
        scene.wait("the answers", &|window| {
            window
                .try_find("check-again")
                .is_some_and(|it| it.disabled() != Some(true))
        })?;
        scene.draw(&format!("computer-missing-{name}"), to)?;
    }
    Ok(())
}

/// A computer that holds up a tool, on the page Setup and before a build.
#[cfg(unix)]
fn waits(to: &Path) -> Made {
    let mut desk = new_desk()?;
    desk.system = System::Linux;
    desk::write(&desk.path("os-release"), "ID=ubuntu\n")?;
    desk.script("tools/cc", "exec /bin/sleep 600")?;
    let folder = desk.game("evolution", "fn main() {}\n")?;
    let mut scene = Scene::open(desk)?;
    scene.wait_for("home")?;
    scene.run("wrensmith::ShowComputer", None)?;
    scene.wait_for("stop-checking")?;
    scene.draw("computer-waits", to)?;
    scene.click("stop-checking")?;
    scene.wait_for("check-again")?;
    scene.draw("computer-stopped", to)?;
    scene.open_folder(&folder)?;
    scene.click("trust")?;
    scene.wait_for("waits-for")?;
    scene.draw("build-waits", to)
}

fn new_project(to: &Path) -> Made {
    let mut scene = Scene::open(new_desk()?)?;
    scene.click("new-project")?;
    scene.wait_for("create")?;
    scene.draw("new", to)?;
    let window = scene.window().ok_or("no window")?;
    scene.cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.input("?!", cx);
    })?;
    scene.cx.run_until_parked();
    scene.draw("new-folder-name", to)
}

fn refusals(to: &Path) -> Made {
    let desk = new_desk()?;
    let old = desk.real_game("old-game", "0.15")?;
    let games = desk.games().join("two-games");
    desk::write(
        &games.join("Cargo.toml"),
        "[workspace]\nmembers = [\"client\", \"tools/level-editor\"]\nresolver = \"3\"\n",
    )?;
    for name in ["client", "tools/level-editor"] {
        let last = name.rsplit('/').next().unwrap_or(name);
        desk::write(
            &games.join(name).join("Cargo.toml"),
            &format!(
                "[package]\nname = \"{last}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
                 [dependencies]\nbevy = \"0.20\"\n"
            ),
        )?;
        desk::write(&games.join(name).join("src/main.rs"), "fn main() {}\n")?;
    }
    let broken = desk.real_game("broken", "0.20")?;
    desk::write(&broken.join("Cargo.toml"), "[package\n")?;
    let folders = [
        (old, "refused-old-bevy"),
        (games.clone(), "several"),
        (games.join("client"), "refused-part-of"),
        (broken, "refused-broken"),
        (desk.games().join("not-there"), "refused-gone"),
    ];
    let mut scene = Scene::open(desk)?;
    for (folder, name) in folders {
        scene.open_folder(&folder)?;
        scene.wait_for("cancel")?;
        scene.wait("an answer", &|window| {
            window.try_find("way").is_some() || window.try_find("open").is_some()
        })?;
        scene.draw(name, to)?;
        scene.click("cancel")?;
    }
    Ok(())
}

/// A project that would start programs in every way that the app knows.
fn full(desk: &Desk) -> Result<PathBuf, Box<dyn Error>> {
    let folder = desk.real_game("snow-herd", "0.20.1")?;
    for (file, text) in [
        ("build.rs", "fn main() {}\n"),
        (
            ".cargo/config.toml",
            "[build]\nrustc-wrapper = \"./tools/wrapper\"\n[env]\nLOUD = \"1\"\n",
        ),
        (
            ".git/config",
            "[core]\n\trepositoryformatversion = 0\n\tfsmonitor = ./tools/watch\n\
             [remote \"origin\"]\n\turl = https://example.com/ann/snow-herd.git\n",
        ),
        (".git/HEAD", "ref: refs/heads/main\n"),
        ("AGENTS.md", "Be kind.\n"),
        (".mcp.json", "{\"mcpServers\":{}}\n"),
        (
            "wrensmith-adapters/local.toml",
            "name = \"local\"\ncommand = [\"./tools/agent\"]\n",
        ),
        (
            "rust-toolchain.toml",
            "[toolchain]\nchannel = \"1.101.0\"\n",
        ),
    ] {
        desk::write(&folder.join(file), text)?;
    }
    fs::create_dir_all(folder.join(".git/objects"))?;
    fs::create_dir_all(folder.join(".git/refs"))?;
    Ok(folder)
}

fn questions(to: &Path) -> Made {
    let desk = new_desk()?;
    let simple = desk.real_game("evolution", "0.20.1")?;
    let full = full(&desk)?;
    let unreadable = desk.real_game("dune-runners", "0.20.1")?;
    desk::write(&unreadable.join(".cargo/config.toml"), "[build\n")?;
    let mut scene = Scene::open(desk)?;
    for (folder, name) in [
        (simple, "trust"),
        (full, "trust-programs"),
        (unreadable, "trust-unreadable"),
    ] {
        scene.open_folder(&folder)?;
        scene.wait_for("trust")?;
        scene.draw(name, to)?;
        if name == "trust-programs" {
            scene.click("look-inside")?;
            scene.draw("trust-open-row", to)?;
        }
        scene.click("cancel")?;
    }
    Ok(())
}

/// Whether the page has the command that starts the game.
fn has_run(window: &Window) -> bool {
    window.try_find(("run", 0_usize)).is_some()
}

fn builds(to: &Path) -> Made {
    let desk = new_desk()?;
    let waits = desk.game("evolution", "fn main() { bevy::run() }\n")?;
    desk::write(&waits.join("build.rs"), WAITS)?;
    let mut scene = Scene::open(desk)?;
    scene.open_folder(&waits)?;
    scene.click("open-without-trust")?;
    scene.wait_for("ask-about-trust")?;
    scene.draw("project-not-trusted", to)?;
    scene.click("ask-about-trust")?;
    scene.click("trust")?;
    scene.wait("the first part", &|window| window.try_find("now").is_some())?;
    scene.draw("project-first-build", to)?;
    scene.click("details")?;
    scene.draw("project-first-build-details", to)?;
    scene.click("details")?;
    scene.click("stop")?;
    scene.wait("the end of the build", &|window| {
        window.try_find("build-again").is_some()
    })?;
    scene.draw("project-stopped", to)?;
    desk::write(
        &waits.join("build.rs"),
        "fn main() { println!(\"cargo::rerun-if-changed=build.rs\"); }\n",
    )?;
    desk::write(
        &waits.join("src/main.rs"),
        "fn main() {\n    let unused = 1;\n    bevy::run()\n}\n",
    )?;
    scene.click("build-again")?;
    scene.wait("the end of the build", &|window| has_run(window))?;
    scene.draw("project-built", to)?;
    desk::write(
        &waits.join("src/main.rs"),
        "fn main() {\n    let unused = 1;\n    let herd: u32 = \"many\";\n    bevy::walk()\n}\n",
    )?;
    scene.click("build-again")?;
    scene.wait("the mistake", &|window| {
        window.try_find("counts").is_some() && !has_run(window)
    })?;
    scene.draw("project-failed", to)?;
    // The start screen beside it shows that it is open.
    scene.run("wrensmith::ShowProjects", None)?;
    scene.wait_for("projects")?;
    scene.draw("home-open", to)?;
    git(to)?;
    let mut scene = missing_part()?;
    scene.wait_for("check-again")?;
    scene.draw("project-parts-missing", to)
}

/// A Cargo that the person chose: another program, one that says nothing, and one that is gone.
fn chosen_cargo(to: &Path) -> Made {
    let windows = cfg!(windows);
    let cmd = r"C:\Windows\System32\cmd.exe";
    let echo = if windows { cmd } else { "/bin/echo" };
    let gone = if windows {
        r"C:\gone\cargo.exe"
    } else {
        "/gone/cargo"
    };
    let mut all = vec![
        ("project-not-clear", echo, "build-again"),
        ("project-chosen-gone", gone, "open-settings"),
    ];
    if !windows {
        all.push(("project-silent", "/usr/bin/false", "build-again"));
    }
    for (name, program, button) in all {
        let desk = new_desk()?;
        let folder = desk.game("evolution", "fn main() { bevy::run() }\n")?;
        let settings = desk.folders()?.settings().join("settings.toml");
        desk::write(&settings, &format!("programs.cargo = '{program}'\n"))?;
        let mut scene = Scene::open(desk)?;
        scene.open_folder(&folder)?;
        scene.click("trust")?;
        scene.wait_for(button)?;
        scene.draw(name, to)?;
    }
    Ok(())
}

/// Why the play button is off: in its tip, and in the list with every command.
#[expect(clippy::disallowed_methods, reason = "the sizes of windows are pixels")]
fn reasons(to: &Path) -> Made {
    let desk = new_desk()?;
    let folder = desk.game("evolution", "fn main() { bevy::run() }\n")?;
    let mut scene = Scene::open(desk)?;
    scene.open_folder(&folder)?;
    scene.click("open-without-trust")?;
    scene.wait_for("bar-run")?;
    scene.run("palette::OpenPalette", None)?;
    let window = scene.window().ok_or("no window")?;
    type_keys(&mut scene.cx, window, "s i d e");
    scene.draw("palette-reasons", to)?;
    type_keys(&mut scene.cx, window, "escape escape");
    scene.run("layout::Save", None)?;
    scene.draw("layout-without-a-name", to)?;
    type_keys(&mut scene.cx, window, "escape");
    resize(&mut scene.cx, window, size(px(800.), px(500.)))?;
    let look = Look {
        size: InterfaceSize::new(200),
        ..Look::default()
    };
    scene.cx.update(|cx| set_look(look, cx));
    scene.settle()?;
    scene.cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        let place = window.find("bar-run").bounds().center();
        window.pointer_move(place, None, cx);
    })?;
    scene.cx.advance_clock(Duration::from_secs(2));
    scene.settle()?;
    let file = to.join("projects-tip-with-a-reason-200.png");
    picture(&mut scene.cx, window, &file)
}

/// The game in a window of its own, and one that crashes.
fn games(to: &Path) -> Made {
    let desk = new_desk()?;
    let folder = desk.game(
        "evolution",
        "fn main() {\n    println!(\"The herd has 12 animals\");\n    \
         std::thread::sleep(std::time::Duration::from_secs(600));\n}\n",
    )?;
    let mut scene = Scene::open(desk)?;
    scene.open_folder(&folder)?;
    scene.click("trust")?;
    scene.click("run-game")?;
    scene.wait_for("stop-game")?;
    scene.draw("game-runs", to)?;
    scene.click("stop-game")?;
    scene.wait_for("run-game")?;
    desk::write(
        &folder.join("src/main.rs"),
        "fn main() {\n    let herd: Vec<u32> = Vec::new();\n    \
         println!(\"{}\", herd.first().expect(\"no animal in the herd\"));\n}\n",
    )?;
    scene.click("run-game")?;
    scene.wait_for("last-words")?;
    scene.draw("game-crashed", to)?;
    desk::write(&folder.join("build.rs"), WAITS)?;
    scene.click("build-again")?;
    scene.wait("the first part", &|window| window.try_find("now").is_some())?;
    // Closing the window stops the build, and the start screen says so.
    scene.run("wrensmith::CloseWindow", None)?;
    scene.wait_for("stopped-build")?;
    scene.draw("home-build-stopped", to)
}

fn right_to_left(to: &Path) -> Made {
    let desk = new_desk()?;
    let folder = desk.game("evolution", "fn main() { bevy::run() }\n")?;
    remember(&desk, &[(folder.clone(), "evolution", 10)])?;
    desk.speak("ar-XB")?;
    let mut scene = Scene::open(desk)?;
    scene.wait_for("projects")?;
    scene.draw("rtl-home", to)?;
    scene.click("new-project")?;
    scene.wait_for("create")?;
    scene.draw("rtl-new", to)?;
    scene.run("wrensmith::ShowProjects", None)?;
    scene.open_folder(&folder)?;
    scene.wait_for("trust")?;
    scene.draw("rtl-trust", to)?;
    scene.click("trust")?;
    scene.wait_for("run-game")?;
    scene.draw("rtl-built", to)
}

/// A project that a pull changed since the person trusted it.
fn git(to: &Path) -> Made {
    let desk = new_desk()?;
    let folder = desk.game("evolution", "fn main() {}\n")?;
    let config = folder.join(".git/config");
    let text = "[core]\n\trepositoryformatversion = 0\n";
    desk::write(&config, text)?;
    desk::write(&folder.join(".git/HEAD"), "ref: refs/heads/main\n")?;
    fs::create_dir_all(folder.join(".git/objects"))?;
    fs::create_dir_all(folder.join(".git/refs"))?;
    let mut scene = Scene::open(desk)?;
    scene.open_folder(&folder)?;
    scene.click("trust")?;
    scene.wait("the end of the build", &|window| has_run(window))?;
    scene.run("wrensmith::CloseProject", None)?;
    scene.wait_for("projects")?;
    let more =
        "[filter \"lfs\"]\n\tprocess = git-lfs filter-process\n[include]\n\tpath = ../../more\n";
    fs::write(&config, format!("{text}{more}"))?;
    scene.open_folder(&folder)?;
    scene.wait_for("note-git")?;
    scene.wait("the end of the build", &|window| has_run(window))?;
    scene.draw("project-git-changed", to)?;
    scene.click("look-at-git")?;
    scene.wait_for("allow-git")?;
    scene.draw("git-question", to)?;
    scene.click("cancel")?;
    desk::write(&folder.join(".cargo/config.toml"), "[env]\nA = \"1\"\n")?;
    scene.click("build-again")?;
    scene.wait_for("look-at-folder")?;
    scene.draw("trust-ended", to)?;
    scene.click("look-at-folder")?;
    scene.wait_for("because")?;
    scene.draw("trust-again", to)
}

/// Games from another Wrensmith, with the question before their line changes.
pub(crate) fn library(to: &Path) -> Made {
    let git = "git = \"https://github.com/Vernum-Projecten/wrensmith\"";
    for (tag, note, name) in [
        ("branch = \"main\"", "project", "library-own-line"),
        ("tag = \"v9.0.0\"", "note-library", "library-newer"),
        ("tag = \"v0.0.9\"", "note-library", "library-older"),
    ] {
        let desk = new_desk()?;
        // Nothing is downloaded for a picture, so this Cargo only says that it built the game.
        #[cfg(unix)]
        desk.script(
            "tools/cargo",
            &format!(
                "if [ \"$1\" = build ]; then\n  echo '{{\"reason\":\"build-finished\",\"success\":true}}'\n  exit\nfi\n\
                 exec '{}' \"$@\"",
                std::env::var("CARGO")?
            ),
        )?;
        let folder = desk.real_game("evolution", "0.20")?;
        let file = folder.join("Cargo.toml");
        let text = fs::read_to_string(&file)?;
        fs::write(
            &file,
            format!("{text}wrensmith_loader = {{ {git}, {tag} }}\n"),
        )?;
        let mut scene = Scene::open(desk)?;
        scene.open_folder(&folder)?;
        scene.click("trust")?;
        scene.wait("the end of the build", &|window| has_run(window))?;
        scene.wait_for(note)?;
        scene.draw(name, to)?;
        if name != "library-older" {
            continue;
        }
        scene.run(
            "panel::Open",
            Some(serde_json::json!({ "tab": "problems" })),
        )?;
        scene.draw("library-problem", to)?;
        scene.run("panel::Open", Some(serde_json::json!({ "tab": "game" })))?;
        scene.click("see-library")?;
        scene.wait_for("change-line")?;
        scene.draw("library-question", to)?;
        scene.draw_strong("library-question", to)?;
        // The first press in a window that is not in front is for the window.
        let window = scene.window().ok_or("no window")?;
        scene
            .cx
            .update_window(window, |_, window, _| window.activate_window())?;
        scene.settle()?;
        fs::write(&file, format!("# mine\n{}", fs::read_to_string(&file)?))?;
        scene.click("change-line")?;
        scene.settle()?;
        scene.draw("library-question-changed", to)?;
        scene.click("change-line")?;
        scene.wait_for("take-library-back")?;
        scene.wait("the end of the build", &|window| has_run(window))?;
        scene.draw("library-given", to)?;
    }
    Ok(())
}

/// A project on a Linux without the libraries of Bevy.
fn missing_part() -> Result<Scene, Box<dyn Error>> {
    let mut desk = new_desk()?;
    desk.system = System::Linux;
    desk::write(&desk.path("os-release"), "ID=ubuntu\n")?;
    #[cfg(unix)]
    desk.script("tools/pkg-config", "[ \"$2\" = alsa ] && exit 1; exit 0")?;
    let folder = desk.game("evolution", "fn main() {}\n")?;
    let mut scene = Scene::open(desk)?;
    scene.open_folder(&folder)?;
    scene.click("trust")?;
    Ok(scene)
}

impl Drop for Scene {
    fn drop(&mut self) {
        // The folder of the scene outlives what runs in it.
        let _: &Desk = &self.desk;
        self.cx.update(|cx| cx.quit());
        self.cx.run_until_parked();
    }
}
