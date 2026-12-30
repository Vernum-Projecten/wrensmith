// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A window with a terminal in it. Nothing here reads the home folder or the shell of the user.

use std::error::Error;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use gpui_kit::component::{Root, Theme, ThemeMode};
use gpui_kit::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
    TestAppContext, VisualTestContext, Window, div,
};
use serde_json::Value;
use wrensmith_process::{Environment, Folder, Program, Programs, Setup, Start, UserChoice, Word};
use wrensmith_terminal::{Run, State, TerminalEvent, TerminalPanel};

/// Longer than anything here needs. It only runs out when a test fails.
const LONG: Duration = Duration::from_secs(40);

pub(crate) const HELPER: &str = env!("CARGO_BIN_EXE_wrensmith_terminal_helper");

/// The panel with something else beside it that can have the focus, as in the app.
pub(crate) struct Page {
    pub(crate) panel: Entity<TerminalPanel>,
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.panel.clone())
    }
}

pub(crate) struct Terminal {
    pub(crate) panel: Entity<TerminalPanel>,
    pub(crate) events: Arc<std::sync::Mutex<Vec<TerminalEvent>>>,
    pub(crate) programs: Arc<Programs>,
    pub(crate) folder: tempfile::TempDir,
}

/// Opens a window with this program in a terminal.
pub(crate) fn open(
    cx: &mut TestAppContext,
    start: impl FnOnce(&std::path::Path) -> Result<Start, Box<dyn Error>>,
) -> (Terminal, &mut VisualTestContext) {
    // The programs run on real threads.
    cx.executor().allow_parking();
    let folder = tempfile::tempdir().unwrap();
    let programs = Arc::new(Programs::open(setup(folder.path())).unwrap());
    let start = start(folder.path()).unwrap();
    let run = Run::new(Arc::clone(&programs), "Test", move || start.clone());
    cx.update(|cx| {
        gpui_kit::init(cx);
        wrensmith_terminal::init(cx);
        Theme::change(ThemeMode::Dark, None, cx);
    });
    let mut panel = None;
    let window = cx.add_window(|window, cx| {
        let made = cx.new(|cx| TerminalPanel::new(run, window, cx));
        panel = Some(made.clone());
        let page = cx.new(|_| Page { panel: made });
        Root::new(page, window, cx)
    });
    let panel = panel.unwrap();
    let events = Arc::new(std::sync::Mutex::new(Vec::new()));
    let heard = Arc::clone(&events);
    cx.update(|cx| {
        cx.subscribe(&panel, move |_, event: &TerminalEvent, _| {
            heard.lock().unwrap().push(*event);
        })
        .detach();
    });
    let cx = VisualTestContext::from_window(window.into(), cx).into_mut();
    cx.simulate_accessibility_activation();
    let focus = panel.clone();
    cx.update(|window, cx| {
        let handle = gpui_kit::Focusable::focus_handle(focus.read(cx), cx);
        window.focus(&handle, cx);
        window.activate_window();
    });
    let terminal = Terminal {
        panel,
        events,
        programs,
        folder,
    };
    (terminal, cx)
}

fn setup(folder: &std::path::Path) -> Setup {
    let mut variables: Vec<(OsString, OsString)> = vec![("HOME".into(), folder.into())];
    if cfg!(unix) {
        variables.push(("PATH".into(), "/usr/bin:/bin".into()));
        variables.push(("SHELL".into(), "/bin/sh".into()));
    } else {
        // Without these, Windows itself cannot start a program.
        for name in ["SystemRoot", "PATH", "PATHEXT", "ComSpec", "TEMP"] {
            variables.extend(std::env::var_os(name).map(|value| (name.into(), value)));
        }
    }
    let environment: Environment = variables.into_iter().collect();
    let mut setup = Setup::new(environment, HELPER.into(), folder.join("records"));
    setup.shell_limit = LONG;
    setup
}

/// Returns lines with a number each, and with this behind it.
pub(crate) fn numbered(count: u32, end: &str) -> String {
    (0..count).fold(String::new(), |lines, number| {
        lines + &format!("line {number}{end}\r\n")
    })
}

/// Describes the start of the helper.
pub(crate) fn helper(
    folder: &std::path::Path,
    task: &'static str,
) -> Result<Start, Box<dyn Error>> {
    let program = Program::chosen(UserChoice::made_by_the_user(HELPER.to_owned()));
    Ok(Start::new(program, Folder::elsewhere(folder)?).argument(Word::fixed(task)))
}

/// Describes a program that writes these bytes and then writes down what it hears.
pub(crate) fn show(
    folder: &std::path::Path,
    bytes: impl AsRef<[u8]>,
) -> Result<Start, Box<dyn Error>> {
    let file: PathBuf = folder.join("bytes");
    std::fs::write(&file, bytes)?;
    Ok(helper(folder, "show")?.argument(Word::path(&file)?))
}

/// Describes the same program in a terminal that hands on each key at once.
#[cfg(unix)]
pub(crate) fn show_raw(
    folder: &std::path::Path,
    bytes: impl AsRef<[u8]>,
) -> Result<Start, Box<dyn Error>> {
    let file: PathBuf = folder.join("bytes");
    std::fs::write(&file, bytes)?;
    let shell = Program::of_the_system(std::path::Path::new("/bin/sh"))?;
    Ok(Start::new(shell, Folder::elsewhere(folder)?)
        .argument(Word::fixed("-c"))
        .argument(Word::fixed("stty raw -echo && exec \"$0\" show \"$1\""))
        .argument(Word::path(std::path::Path::new(HELPER))?)
        .argument(Word::path(&file)?))
}

/// Describes a shell that shows a prompt and does not know pasting.
#[cfg(unix)]
pub(crate) fn shell(folder: &std::path::Path) -> Result<Start, Box<dyn Error>> {
    let shell = Program::of_the_system(std::path::Path::new("/bin/sh"))?;
    Ok(Start::new(shell, Folder::elsewhere(folder)?)
        .argument(Word::fixed("-i"))
        .set("PS1", Word::fixed("ask> ")))
}

impl Terminal {
    /// Lets the window hear and draw until something is true.
    pub(crate) fn until(
        &self,
        cx: &mut VisualTestContext,
        what: &str,
        is_true: impl FnMut(&mut VisualTestContext) -> bool,
    ) {
        self.until_with(draw, cx, what, is_true);
    }

    /// Does the same with another way to draw.
    pub(crate) fn until_with(
        &self,
        draw: fn(&mut VisualTestContext),
        cx: &mut VisualTestContext,
        what: &str,
        mut is_true: impl FnMut(&mut VisualTestContext) -> bool,
    ) {
        let begun = Instant::now();
        loop {
            draw(cx);
            if is_true(cx) {
                return;
            }
            assert!(
                begun.elapsed() < LONG,
                "waited for {what}. The state is {:?}, and the screen has {:#?}",
                self.state(cx),
                self.lines(cx),
            );
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// Waits until these words stand on the screen.
    pub(crate) fn has(&self, cx: &mut VisualTestContext, words: &str) {
        self.until(cx, words, |cx| self.lines(cx).join("\n").contains(words));
    }

    pub(crate) fn state(&self, cx: &mut VisualTestContext) -> State {
        self.panel.read_with(cx, |panel, _| panel.state().clone())
    }

    #[expect(clippy::unused_self, reason = "it is about this terminal")]
    /// Returns the lines of the screen as a screen reader gets them, without the empty ones below.
    pub(crate) fn lines(&self, cx: &mut VisualTestContext) -> Vec<String> {
        let mut lines: Vec<String> = Vec::new();
        for run in text_runs(cx) {
            lines.extend(run.split_terminator('\n').map(str::to_owned));
        }
        while lines.last().is_some_and(String::is_empty) {
            lines.pop();
        }
        lines
    }

    pub(crate) fn has_event(&self, event: TerminalEvent) -> bool {
        self.events.lock().unwrap().contains(&event)
    }
}

pub(crate) fn draw(cx: &mut VisualTestContext) {
    // Pauses of the interface pass at once.
    cx.executor().advance_clock(Duration::from_millis(100));
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

/// Draws while a program writes without a pause.
///
/// A window of a test draws each frame at once and not with a screen, so one frame leads to the next,
/// and there is always something left to do. What waits for that never comes back, as [`draw`] does.
pub(crate) fn draw_a_while(cx: &mut VisualTestContext) {
    let begun = Instant::now();
    while begun.elapsed() < Duration::from_millis(50) && cx.executor().tick() {}
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

/// Presses a key and lets it go, in a question that just opened.
pub(crate) fn answer(cx: &mut VisualTestContext, keys: &[&str]) {
    // It takes the focus after its first frame.
    draw(cx);
    draw(cx);
    for key in keys {
        cx.update(|window, cx| gpui_kit::test::TestWindowExt::press(window, key, cx));
        draw(cx);
    }
}

/// Presses keys and lets the window hear them.
pub(crate) fn press(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    draw(cx);
}

/// Returns the pieces of text below the terminal in the tree of the last frame.
fn text_runs(cx: &mut VisualTestContext) -> Vec<String> {
    let tree = cx.update(|window, _| window.debug_a11y_tree_json());
    let tree: Value = serde_json::from_str(&tree.unwrap_or_default()).unwrap_or_default();
    let nodes = &tree["nodes"];
    let terminal = nodes.as_object().and_then(|nodes| {
        nodes
            .values()
            .find(|node| node["aria"]["role"] == "Terminal")
    });
    let children = terminal.and_then(|terminal| terminal["children"].as_array());
    children
        .into_iter()
        .flatten()
        .filter_map(|child| nodes[child.as_str()?]["aria"]["value"].as_str())
        .map(str::to_owned)
        .collect()
}
