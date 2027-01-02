// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a person does in the window and finds there, for the tests of the screens.

use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{fs, io};

use gpui_kit::component::{ActiveTheme, WindowExt};
use gpui_kit::test::{ElementSnapshot, TestEventExt, TestQueryExt, TestWindowExt};
use gpui_kit::{
    AnyWindowHandle, AppContext, Bounds, ElementId, MouseButton, OwnedMenu, OwnedMenuItem, Pixels,
    Point, Role, ScaledPixels, TestAppContext, VisualTestContext, Window,
};
use wrensmith::Outside;
use wrensmith::theme::{look as look_of, told};
use wrensmith_desktop::look::{ChosenColours, Contrast, SystemLook};
use wrensmith_project::recent::RecentFile;
use wrensmith_project::{ProjectRoot, readable};

use crate::desk::{Desk, LONG, wait_until, write};

/// Enough for the disk and the window of a busy computer, where no program has to end.
pub(crate) const SOON: Duration = Duration::from_secs(40);

pub(crate) const MAIN: &str = "fn main() { bevy::run() }\n";

/// A build script that leaves a trace, and waits until the test lets it go on.
pub(crate) const TRAP: &str = r#"fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    std::fs::write("ran", "").unwrap();
    for _ in 0..3000 {
        if std::path::Path::new("go").exists() { return; }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}
"#;

pub(crate) fn new_desk() -> Desk {
    Desk::new(env!("CARGO_BIN_EXE_wrensmith").into()).unwrap()
}

/// Changes the size of the text in the settings file, as a person does. The app reads that file again at times, so a
/// size that is only in the window does not stay. It follows the file while a window is in front.
pub(crate) fn size_text(
    percent: u16,
    desk: &Desk,
    window: AnyWindowHandle,
    cx: &mut TestAppContext,
) {
    crate::scenes::activate(window, cx);
    let file = desk.folders().unwrap().settings().join("settings.toml");
    write(&file, &format!("interface.text_size = {percent}\n")).unwrap();
    wait_so("the size of the text", cx, |cx| {
        cx.update(|cx| look_of(cx).size.percent() == percent)
    });
}

pub(crate) fn start(desk: &Desk, cx: &mut TestAppContext) {
    start_with(desk, Ok(desk.outside()), cx);
}

pub(crate) fn start_with(desk: &Desk, outside: io::Result<Outside>, cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    // GPUI draws by chance how many steps the end of the app waits, and a few are too short for a save.
    cx.executor().set_block_on_ticks(1000..=1000);
    cx.update(wrensmith::start);
    let folders = desk.folders().unwrap();
    cx.update(|cx| {
        desk.is_used_by(cx);
        cx.set_reduce_motion(true);
        wrensmith::open_with(&folders, outside, cx);
    });
    cx.run_until_parked();
}

pub(crate) fn step(cx: &TestAppContext) {
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(100));
    cx.run_until_parked();
}

pub(crate) fn look<R>(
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
pub(crate) fn wait_for(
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

pub(crate) fn all_words(cx: &mut TestAppContext) -> Vec<String> {
    let windows = cx.windows().into_iter();
    windows.flat_map(|window| words(window, cx)).collect()
}

pub(crate) fn wait_id(id: impl Into<ElementId>, cx: &mut TestAppContext) -> AnyWindowHandle {
    let id = id.into();
    wait_for(&format!("{id:?}"), cx, |window| {
        !window.find_all(id.clone()).is_empty()
    })
}

/// Waits until a screen reader finds a text in a window.
pub(crate) fn wait_words(text: &str, cx: &mut TestAppContext) -> AnyWindowHandle {
    wait_words_for(SOON, text, cx)
}

/// Waits for a text that comes when another program did its work, such as Cargo.
pub(crate) fn wait_work(text: &str, cx: &mut TestAppContext) -> AnyWindowHandle {
    wait_words_for(LONG, text, cx)
}

pub(crate) fn wait_words_for(
    limit: Duration,
    text: &str,
    cx: &mut TestAppContext,
) -> AnyWindowHandle {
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
pub(crate) fn shown(desk: &Desk, folder: &Path) -> String {
    match folder.strip_prefix(desk.home()) {
        Ok(inside) if cfg!(unix) => format!("~/{}", inside.display()),
        _ => readable(folder).display().to_string(),
    }
}

/// Goes on until this is so.
pub(crate) fn wait_so(
    what: &str,
    cx: &mut TestAppContext,
    is_so: impl Fn(&mut TestAppContext) -> bool,
) {
    let cell = std::cell::RefCell::new(&mut *cx);
    let came = wait_until(
        SOON,
        || step(&cell.borrow_mut()),
        || is_so(&mut cell.borrow_mut()),
    );
    assert!(came, "{what} never came: {:?}", all_words(cx));
}

/// Returns everything that a screen reader finds in a window.
pub(crate) fn words(window: AnyWindowHandle, cx: &mut TestAppContext) -> Vec<String> {
    cx.run_until_parked();
    if !cx.windows().contains(&window) {
        // It closed at this moment, such as the start screen behind a project.
        return Vec::new();
    }
    VisualTestContext::from_window(window, cx).simulate_accessibility_activation();
    cx.run_until_parked();
    // An answer of a thread can close it here too.
    drop(cx.update_window(window, |_, window, cx| window.render_frame(cx)));
    drawn_words(window, cx)
}

/// Returns what [`words`] returns, and leaves it to the window to draw itself.
pub(crate) fn drawn_words(window: AnyWindowHandle, cx: &mut TestAppContext) -> Vec<String> {
    let tree = cx.update_window(window, |_, window, _| window.debug_a11y_tree_json());
    let Ok(Some(tree)) = tree else {
        return Vec::new();
    };
    let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
    let nodes = tree["nodes"].as_object().unwrap();
    let texts = nodes.values().flat_map(|node| {
        let aria = &node["aria"];
        [&aria["label"], &aria["value"]].map(|text| text.as_str().map(ToOwned::to_owned))
    });
    texts.flatten().collect()
}

/// Fails when a window changed and did not draw itself again. Call [`words`] once before the change, because that
/// turns the tree for a screen reader on.
pub(crate) fn assert_is_drawn(window: AnyWindowHandle, cx: &mut TestAppContext) {
    cx.run_until_parked();
    let itself = drawn_words(window, cx);
    cx.update_window(window, |_, window, cx| window.render_frame(cx))
        .unwrap();
    assert_eq!(itself, drawn_words(window, cx));
}

/// Brings a window to the front, as a click does. A command can go to the window in front, and that one is busy
/// with the click.
///
/// The only window was in front all the time. Here it would hear of it now, and look at its project again.
fn work_in(window: AnyWindowHandle, cx: &mut TestAppContext) {
    if cx.windows().len() < 2 || cx.update(|cx| cx.active_window()) == Some(window) {
        return;
    }
    cx.update_window(window, |_, window, _| window.activate_window())
        .unwrap();
}

/// Clicks the first thing with this id in the window that has it.
pub(crate) fn click(id: &'static str, cx: &mut TestAppContext) -> AnyWindowHandle {
    let window = wait_id(id, cx);
    work_in(window, cx);
    read_what_is_new(window, cx);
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

/// Returns the keys of this system for a shortcut.
pub(crate) fn keys(mac: &'static str, others: &'static str) -> &'static str {
    if cfg!(target_os = "macos") {
        mac
    } else {
        others
    }
}

pub(crate) fn press(window: AnyWindowHandle, key: &str, cx: &mut TestAppContext) {
    work_in(window, cx);
    if matches!(key, "enter" | "space") {
        read_what_is_new(window, cx);
    }
    cx.update_window(window, |_, window, cx| window.press(key, cx))
        .unwrap();
    cx.run_until_parked();
}

pub(crate) fn act(window: AnyWindowHandle, name: &str, cx: &mut TestAppContext) {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        let action = cx.build_action(name, None).unwrap();
        window.dispatch_action(action, cx);
    })
    .unwrap();
    cx.run_until_parked();
}

/// Opens a folder as a person does: the button, and the dialog of the system.
pub(crate) fn open_folder(folder: &Path, cx: &mut TestAppContext) {
    let home = wait_id("home", cx);
    act(home, "wrensmith::OpenProject", cx);
    choose_in_the_dialog(folder, cx);
    cx.run_until_parked();
}

/// Answers the dialog of the system. It comes when the app has a window in front.
pub(crate) fn choose_in_the_dialog(path: &Path, cx: &mut TestAppContext) {
    wait_so("the dialog", cx, |cx| cx.did_prompt_for_paths());
    let path = path.to_owned();
    cx.simulate_path_prompt_response(move |_| Some(vec![path]));
}

/// Returns the items of the File menu, also those in "Open recent".
pub(crate) fn file_menu(cx: &mut TestAppContext) -> Vec<String> {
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

pub(crate) fn remember(desk: &Desk, folders: &[PathBuf]) {
    let file = RecentFile::new(&desk.folders().unwrap());
    for folder in folders {
        let name = folder.file_name().unwrap().to_str().unwrap();
        let root = ProjectRoot::open(folder).unwrap();
        file.opened(&root, name, name, jiff::Timestamp::now())
            .unwrap();
    }
}

/// Reads a question or a message first, as a person does. The app takes no press before that.
fn read_what_is_new(window: AnyWindowHandle, cx: &mut TestAppContext) {
    let asks = cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.has_active_dialog(cx) || !window.find_all("message").is_empty()
    });
    if asks.unwrap() {
        // The first press in a window that is not in front is for the window.
        cx.update_window(window, |_, window, _| window.activate_window())
            .unwrap();
        read(cx);
    }
}

/// Lets a second go by, in which a person reads.
pub(crate) fn read(cx: &mut TestAppContext) {
    step(cx);
    cx.executor().advance_clock(Duration::from_secs(1));
    step(cx);
}

/// Clicks at a place, whatever is there now.
pub(crate) fn click_at(window: AnyWindowHandle, at: Point<Pixels>, cx: &mut TestAppContext) {
    work_in(window, cx);
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.pointer_down(at, MouseButton::Left, cx);
        window.pointer_up(at, MouseButton::Left, cx);
    })
    .unwrap();
    cx.run_until_parked();
}

pub(crate) fn center(
    id: &'static str,
    window: AnyWindowHandle,
    cx: &mut TestAppContext,
) -> Point<Pixels> {
    look(window, cx, |window| window.find(id).bounds().center()).unwrap()
}

/// Makes a repository in a folder, with these settings.
pub(crate) fn repository(folder: &Path, settings: &str) {
    let config = format!("[core]\n\trepositoryformatversion = 0\n{settings}");
    write(&folder.join(".git/config"), &config).unwrap();
    write(&folder.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    for name in ["objects", "refs"] {
        fs::create_dir_all(folder.join(".git").join(name)).unwrap();
    }
}

/// Turns on a contrast theme of Windows in which no colour can stand in for another one.
pub(crate) fn use_contrast_theme(cx: &mut TestAppContext) {
    let colours = ChosenColours {
        background: [0; 3],
        text: [255; 3],
        link: [112, 235, 222],
        disabled: [166; 3],
        selection: [255, 215, 0],
        selected_text: [32, 0, 64],
        button: [255; 3],
        button_text: [0; 3],
    };
    let look = SystemLook {
        contrast: Contrast::Chosen(colours),
        ..SystemLook::default()
    };
    cx.update(|cx| told(look, cx));
    cx.run_until_parked();
}

/// Returns the rows of the tree of the scene. The assets have a tree too.
pub(crate) fn rows_of_the_scene(window: &Window) -> Vec<ElementSnapshot> {
    let mut rows = window.find_all_by_role(Role::TreeItem);
    let folders = ElementId::from("asset-folders");
    rows.retain(|row| !row.path().contains(&folders));
    rows
}

/// Returns the row of a thing in the tree of the scene. Behind the name the label can say what it is.
pub(crate) fn row_of(name: &str, window: &Window) -> Option<ElementSnapshot> {
    let mut rows = rows_of_the_scene(window).into_iter();
    rows.find(|row| {
        let after = row.label().and_then(|label| label.strip_prefix(name));
        after.is_some_and(|after| after.is_empty() || after.starts_with(", "))
    })
}

/// Returns the name of the chosen row with this role, and where it has the blue of a choice.
pub(crate) fn chosen(
    role: Role,
    window: AnyWindowHandle,
    cx: &mut TestAppContext,
) -> Option<(String, Bounds<Pixels>)> {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        let rows = window.find_all_by_role(role);
        let row = rows.iter().find(|row| row.selected() == Some(true))?;
        let (at, scale) = (row.bounds(), window.scale_factor());
        let blue = cx.theme().accent.into();
        let quads = window.painted_quads().into_iter();
        let mut fills = quads.filter(|quad| quad.background == blue);
        let is_blue = fills.any(|quad| {
            let fill = quad.bounds;
            (fill.top().as_f32() - f32::from(at.top()) * scale).abs() <= scale
                && (fill.bottom().as_f32() - f32::from(at.bottom()) * scale).abs() <= scale
        });
        is_blue.then(|| (row.label().unwrap_or_default().to_owned(), at))
    })
    .unwrap()
}

/// Fails when the chosen row of a list does not have an edge, or another one has it.
pub(crate) fn assert_edge_of_choice(window: AnyWindowHandle, cx: &mut TestAppContext) {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        let rows = window.find_all_by_role(Role::ListItem);
        let (scale, colour) = (window.scale_factor(), cx.theme().list_active_border);
        let edges = window.painted_quads().into_iter();
        // GPUI draws an edge with square corners as strips that are filled with its colour.
        let edges = edges.filter(|quad| {
            quad.border_color == colour
                && (quad.border_widths.top.as_f32() > 0. || quad.background == colour.into())
        });
        let edges: Vec<_> = edges.map(|quad| quad.bounds).collect();
        let is_near = |edge: ScaledPixels, row: Pixels| {
            (edge.as_f32() - f32::from(row) * scale).abs() <= scale
        };
        for row in &rows {
            let at = row.bounds();
            let has_edge = edges
                .iter()
                .any(|edge| is_near(edge.top(), at.top()) && is_near(edge.bottom(), at.bottom()));
            assert_eq!(Some(has_edge), row.selected(), "{:?}", row.label());
        }
        assert!(rows.iter().any(|row| row.selected() == Some(true)));
    })
    .unwrap();
}
