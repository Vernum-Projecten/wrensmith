// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The panels in a real window: moving, hiding, sizes, and coming back after a restart.

#![expect(
    clippy::disallowed_methods,
    reason = "windows have their size in pixels"
)]

mod bars;
mod below;
mod mouse;
mod random;
mod saved;

use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::test::{TestEventExt, TestQueryExt, TestWindowExt};
use gpui_kit::{
    Action, AnyWindowHandle, App, AppContext, Bounds, Context, Entity, Focusable, IntoElement,
    MouseButton, Pixels, Point, Render, Role, TestAppContext, Window, div, point, px, size,
};
use wrensmith_project::ProjectRoot;
use wrensmith_project::layout::{Layout, LayoutFiles, LayoutOwner};

use super::{QUIET, Workspace};
use crate::CloseWindow;
use crate::bars::{Spot, add as add_to_bar};
use crate::layouts::{self, Delete, Reset, Save, Use};
use crate::menus::{Menus, State};
use crate::messages::Topic;
use crate::messages::tests::{live_words, open_topics};
use crate::panels::tests::{add_all, kinds};
use crate::panels::{self, BottomPlace, Side, Toggle};
use crate::process::tests::{folders, open_window, project, start_app_with, start_in_front};
use crate::theme::{InterfaceSize, Look, set_look};
use crate::window::questions;

fn start(around: &Path, cx: &mut TestAppContext) -> AnyWindowHandle {
    start_in_front(around, add_all, cx)
}

fn workspace(cx: &TestAppContext) -> Entity<Workspace> {
    cx.read(|cx| layouts::open_windows(cx).pop()).unwrap()
}

/// Runs an action where the focus is, as a key or a menu does.
fn act(window: AnyWindowHandle, action: impl Action, cx: &mut TestAppContext) {
    cx.dispatch_action(window, action);
    cx.run_until_parked();
}

fn toggle(panel: &'static str) -> Toggle {
    Toggle {
        panel: panel.into(),
    }
}

fn side(name: &str, cx: &TestAppContext) -> Option<Side> {
    let workspace = workspace(cx);
    cx.read(|cx| workspace.read(cx).side_of(name, cx))
}

fn on_screen(cx: &TestAppContext) -> Vec<&'static str> {
    let workspace = workspace(cx);
    cx.read(|cx| {
        let workspace = workspace.read(cx);
        let names = kinds().into_iter().map(|kind| kind.name());
        names
            .filter(|name| workspace.is_on_screen(name, cx))
            .collect()
    })
}

fn focused(window: AnyWindowHandle, cx: &mut TestAppContext) -> Option<&'static str> {
    let workspace = workspace(cx);
    cx.update_window(window, |_, window, cx| {
        let slots = workspace.read(cx).slots.clone();
        kinds().into_iter().map(|kind| kind.name()).find(|name| {
            let slot = slots.get(name).unwrap();
            slot.read(cx).has_focus(window, cx)
        })
    })
    .unwrap()
}

fn width(of: Side, cx: &TestAppContext) -> Option<Pixels> {
    let workspace = workspace(cx);
    cx.read(|cx| workspace.read(cx).applied.unwrap().get(of))
}

fn resize_window(window: AnyWindowHandle, width: f32, height: f32, cx: &mut TestAppContext) {
    cx.simulate_window_resize(window, size(px(width), px(height)));
    cx.run_until_parked();
}

fn can(window: AnyWindowHandle, action: &dyn Action, cx: &mut TestAppContext) -> bool {
    cx.update_window(window, |_, window, cx| {
        window.draw(cx).clear(cx);
        window.is_action_available(action, cx)
    })
    .unwrap()
}

/// Lets the layout settle and be saved.
fn wait(cx: &mut TestAppContext) {
    cx.executor().advance_clock(QUIET * 2);
    cx.run_until_parked();
}

/// The project whose window [`start`] opens.
fn owner(around: &Path) -> LayoutOwner {
    fs::create_dir_all(project(around)).unwrap();
    LayoutOwner::Project(ProjectRoot::open(project(around)).unwrap())
}

/// Returns the file with the layout of that project.
fn layout_file(around: &Path) -> PathBuf {
    // Only the app knows how it names the file, so it writes one elsewhere.
    let elsewhere = tempfile::tempdir().unwrap();
    let files = LayoutFiles::new(&folders(elsewhere.path()));
    files.save(&owner(around), &Layout::default()).unwrap();
    let mut made = fs::read_dir(elsewhere.path().join("data/layouts")).unwrap();
    let name = made.next().unwrap().unwrap().file_name();
    around.join("data/layouts").join(name)
}

fn saved(around: &Path) -> Option<Layout> {
    let files = LayoutFiles::new(&folders(around));
    files.read(&owner(around)).unwrap()
}

#[gpui_kit::test]
fn every_panel_is_at_its_side_at_first(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    start(around.path(), cx);
    for kind in kinds() {
        assert_eq!(side(kind.name(), cx), Some(kind.side()), "{kind:?}");
    }
    assert_eq!(on_screen(cx), ["scene", "view", "assets", "inspector"]);
    wait(cx);
    assert_eq!(saved(around.path()), None, "nobody changed anything");
}

#[gpui_kit::test]
fn a_panel_moves_to_every_side_and_takes_the_focus_along(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    act(window, toggle("agent"), cx);
    assert_eq!(focused(window, cx), Some("agent"));
    assert!(!can(window, &panels::MoveRight, cx), "it is there already");
    act(window, panels::MoveLeft, cx);
    assert_eq!(side("agent", cx), Some(Side::Left));
    act(window, panels::MoveDown, cx);
    assert_eq!(side("agent", cx), Some(Side::Bottom));
    act(window, panels::MoveToMiddle, cx);
    assert_eq!(side("agent", cx), Some(Side::Middle));
    act(window, panels::MoveRight, cx);
    assert_eq!(side("agent", cx), Some(Side::Right));
    assert_eq!(focused(window, cx), Some("agent"));
    assert!(on_screen(cx).contains(&"agent"));
}

#[gpui_kit::test]
fn a_hidden_panel_comes_back_in_its_place(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    act(window, toggle("scene"), cx);
    assert_eq!(on_screen(cx), ["view", "assets", "inspector"]);
    assert_eq!(width(Side::Left, cx), None, "an empty side takes no room");
    assert!(!can(window, &panels::ToggleLeftSide, cx));
    act(window, toggle("scene"), cx);
    assert_eq!(on_screen(cx), ["scene", "view", "assets", "inspector"]);
    assert_eq!(focused(window, cx), Some("scene"));
    act(window, panels::Hide, cx);
    assert!(!on_screen(cx).contains(&"scene"));
    assert!(focused(window, cx).is_some(), "another panel has the focus");
}

#[gpui_kit::test]
fn an_empty_side_opens_again_when_something_moves_there(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    // The only panel of the left side goes, and the side goes with it.
    act(window, toggle("scene"), cx);
    act(window, toggle("scene"), cx);
    act(window, panels::MoveRight, cx);
    assert_eq!(width(Side::Left, cx), None);
    act(window, panels::MoveLeft, cx);
    assert_eq!(width(Side::Left, cx), Some(px(280.)));
    assert!(on_screen(cx).contains(&"scene"));
}

#[gpui_kit::test]
fn an_empty_middle_says_what_to_do(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    act(window, toggle("view"), cx);
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("find").visible());
        window.click("reset", cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(on_screen(cx), ["scene", "view", "assets", "inspector"]);
}

#[gpui_kit::test]
fn the_keys_go_through_the_panels_and_their_tabs(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    let mut went = Vec::new();
    for _ in 0..7 {
        cx.simulate_keystrokes(window, "f6");
        cx.run_until_parked();
        // The bars are no panels.
        went.push(focused(window, cx).unwrap_or("bar"));
    }
    let all = ["bar", "scene", "view", "assets", "inspector", "bar", "bar"];
    assert_eq!(went, all);
    for _ in 0..2 {
        cx.simulate_keystrokes(window, "shift-f6");
        cx.run_until_parked();
    }
    assert_eq!(focused(window, cx), Some("inspector"));
    act(window, panels::NextTab, cx);
    assert_eq!(focused(window, cx), Some("agent"));
    act(window, panels::NextTab, cx);
    assert_eq!(focused(window, cx), Some("inspector"));
    act(window, panels::PreviousTab, cx);
    assert_eq!(focused(window, cx), Some("agent"));
    act(window, toggle("scene"), cx);
    act(window, toggle("scene"), cx);
    assert!(!can(window, &panels::NextTab, cx), "it is the only tab");
}

#[gpui_kit::test]
fn the_keys_move_the_edges(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    resize_window(window, 1440., 900., cx);
    act(window, toggle("agent"), cx);
    act(window, panels::Wider, cx);
    assert_eq!(width(Side::Right, cx), Some(px(360.)));
    assert!(!can(window, &panels::Taller, cx), "nothing is below it");
    for _ in 0..40 {
        act(window, panels::Wider, cx);
    }
    let widest = width(Side::Right, cx).unwrap();
    assert!(
        widest < px(1440. * 0.7),
        "the middle keeps room: {widest:?}"
    );
    act(window, panels::Narrower, cx);
    let after = width(Side::Right, cx).unwrap();
    assert_eq!(after, widest - px(32.), "it did not count the rest");
    act(window, toggle("console"), cx);
    act(window, panels::Shorter, cx);
    act(window, panels::Shorter, cx);
    assert_eq!(width(Side::Bottom, cx), Some(px(180.)), "no less than this");
}

#[gpui_kit::test]
fn a_panel_can_fill_the_window_and_goes_back(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    act(window, toggle("agent"), cx);
    act(window, panels::FillWindow, cx);
    assert_eq!(on_screen(cx), ["agent"]);
    assert_eq!(focused(window, cx), Some("agent"));
    act(window, panels::FillWindow, cx);
    assert_eq!(on_screen(cx), ["scene", "view", "assets", "agent"]);
    // Going to another panel puts it back too.
    act(window, panels::FillWindow, cx);
    act(window, toggle("scene"), cx);
    assert_eq!(on_screen(cx), ["scene", "view", "assets", "agent"]);
}

fn workspace_bounds(cx: &App) -> Bounds<Pixels> {
    let workspace = layouts::open_windows(cx).pop().unwrap();
    workspace.read(cx).bounds(cx)
}

fn drag(window: AnyWindowHandle, from: Point<Pixels>, to: Point<Pixels>, cx: &mut TestAppContext) {
    cx.update_window(window, |_, window, cx| window.drag(from, to, cx))
        .unwrap();
    cx.run_until_parked();
}

#[gpui_kit::test]
fn the_smallest_window_and_large_text_keep_room_for_the_middle(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    resize_window(window, 800., 500., cx);
    assert_eq!(width(Side::Left, cx), None);
    // The middle keeps 55% of what the bars leave.
    assert_eq!(width(Side::Right, cx), Some(px(316.8)));
    act(window, panels::ToggleLeftSide, cx);
    assert_eq!(width(Side::Left, cx), Some(px(280.)));
    assert_eq!(
        width(Side::Right, cx),
        None,
        "the last one that opened stays"
    );
    let look = Look {
        size: InterfaceSize::new(200),
        ..Look::default()
    };
    cx.update(|cx| set_look(look, cx));
    cx.run_until_parked();
    assert_eq!(width(Side::Bottom, cx), None);
    act(window, panels::ToggleBottom, cx);
    assert!(width(Side::Bottom, cx).is_some(), "the person asked for it");
    cx.update(|cx| set_look(Look::default(), cx));
    resize_window(window, 1440., 900., cx);
    // What did not fit was never forgotten.
    let widths = [Side::Left, Side::Right, Side::Bottom].map(|side| width(side, cx));
    assert_eq!(widths, [280., 328., 220.].map(|size| Some(px(size))));
}

/// A view that another layout uses too keeps what is in it, such as a running terminal.
#[gpui_kit::test]
fn the_views_stay_when_the_layout_changes(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    let views = |cx: &TestAppContext| {
        let workspace = workspace(cx);
        let slots = cx.read(|cx| workspace.read(cx).slots.all());
        cx.read(|cx| {
            slots
                .iter()
                .map(|slot| slot.focus_handle(cx))
                .collect::<Vec<_>>()
        })
    };
    let before = views(cx);
    act(window, toggle("scene"), cx);
    act(window, Reset, cx);
    assert_eq!(views(cx), before);
}

#[gpui_kit::test]
fn an_app_without_panels_offers_nothing_about_them(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start_app_with(around.path(), |_| {}, cx);
    assert!(cx.read(|cx| layouts::open_windows(cx).is_empty()));
    let names: Vec<_> = cx.read(|cx| {
        let items = cx.global::<Menus>().items().iter();
        items
            .filter_map(|item| Some(item.action()?.name()))
            .collect()
    });
    assert!(!names.iter().any(|name| name.starts_with("panel::")));
    assert!(!names.iter().any(|name| name.starts_with("layout::")));
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("home").visible());
        assert!(window.find_all_by_role(Role::Tab).is_empty());
    })
    .unwrap();
    assert!(!around.path().join("data/layouts").exists());
}

#[gpui_kit::test]
fn two_windows_have_panels_of_their_own(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let first = start(around.path(), cx);
    let one = workspace(cx);
    open_window(&around.path().join("other"), cx);
    act(first, toggle("scene"), cx);
    let shown = |workspace: &Entity<Workspace>, cx: &TestAppContext| {
        cx.read(|cx| workspace.read(cx).is_on_screen("scene", cx))
    };
    let other = workspace(cx);
    assert!(!shown(&one, cx) && shown(&other, cx));
}

/// Counts how often its window is drawn.
struct Counter(Rc<Cell<u32>>);

impl Render for Counter {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.0.set(self.0.get() + 1);
        div()
    }
}

/// A window that nobody touches costs nothing.
#[gpui_kit::test]
fn a_quiet_window_does_nothing(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let drawn = Rc::new(Cell::new(0));
    let counted = Rc::clone(&drawn);
    let prepare = move |cx: &mut App| {
        add_all(cx);
        add_to_bar(Spot::Work, move |_, _| Counter(Rc::clone(&counted)), cx);
    };
    let window = start_app_with(around.path(), prepare, cx);
    act(window, toggle("agent"), cx);
    wait(cx);
    let file = layout_file(around.path());
    fs::remove_file(&file).unwrap();
    let before = drawn.get();
    assert!(before > 0);
    for _ in 0..20 {
        wait(cx);
    }
    assert_eq!(drawn.get(), before);
    assert!(!file.exists(), "it wrote the same layout again");
}

fn state(action: &dyn Action, cx: &TestAppContext) -> State {
    cx.read(|cx| cx.global::<Menus>().state(action)).unwrap()
}

fn named(name: &'static str) -> Use {
    Use { name: name.into() }
}

fn save_as_mine(window: AnyWindowHandle, cx: &mut TestAppContext) {
    act(window, Save, cx);
    cx.simulate_keystrokes(window, "M i n e enter");
    cx.run_until_parked();
}

fn click_label(label: &str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    questions::tests::read(window, cx);
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        let at = window.find_by_label(label).bounds().center();
        window.pointer_down(at, MouseButton::Left, cx);
        window.pointer_up(at, MouseButton::Left, cx);
    })
    .unwrap();
    cx.run_until_parked();
}

#[gpui_kit::test]
fn every_button_has_a_name(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    let names = |cx: &mut TestAppContext| {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            let buttons = window.find_all_by_role(Role::Button);
            let names = buttons.iter().map(|button| button.label());
            names
                .map(|name| name.unwrap_or_default().to_owned())
                .collect::<Vec<_>>()
        })
        .unwrap()
    };
    let shown = names(cx);
    assert!(!shown.contains(&String::new()), "{shown:?}");
    assert!(shown.contains(&"Hide File".to_owned()), "{shown:?}");
    act(window, toggle("agent"), cx);
    act(window, panels::FillWindow, cx);
    let filled = names(cx);
    assert!(!filled.contains(&String::new()), "{filled:?}");
    assert!(filled.contains(&"Hide Task".to_owned()), "{filled:?}");
}

/// Returns the tabs, and the titles that panels have in their place at the bottom and the right.
fn heads(window: &Window) -> Vec<gpui_kit::test::ElementSnapshot> {
    let mut heads = window.find_all_by_role(Role::Tab);
    heads.extend(window.find_all_by_role(Role::Heading));
    heads
}

/// Returns where a person takes a panel. At the bottom and the right only the one in front can be taken, so the
/// person opens it first.
fn tab_at(title: &str, window: AnyWindowHandle, cx: &mut TestAppContext) -> Point<Pixels> {
    let find = |cx: &mut TestAppContext| {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            let heads = heads(window);
            let head = heads.iter().find(|head| head.label() == Some(title));
            head.map(|head| head.bounds().center())
        })
        .unwrap()
    };
    if let Some(at) = find(cx) {
        return at;
    }
    let is_it = |kind: &panels::PanelKind| gpui_kit::SharedString::from(kind.title()) == title;
    let kind = kinds().into_iter().find(is_it).unwrap();
    act(window, toggle(kind.name()), cx);
    find(cx).unwrap()
}

/// Small text makes everything smaller, and GPUI Kit has a least size for a side.
#[gpui_kit::test]
fn the_panels_work_with_small_text(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    let look = Look {
        size: InterfaceSize::new(75),
        ..Look::default()
    };
    cx.update(|cx| set_look(look, cx));
    resize_window(window, 800., 500., cx);
    let sides = [Side::Left, Side::Right, Side::Bottom].map(|side| width(side, cx));
    assert!(
        sides.iter().all(Option::is_some),
        "there is room: {sides:?}"
    );
    act(window, toggle("agent"), cx);
    for _ in 0..20 {
        act(window, panels::Narrower, cx);
    }
    assert_eq!(width(Side::Right, cx), Some(px(135.)), "180 at 75%");
    cx.update(|cx| set_look(Look::default(), cx));
    resize_window(window, 1440., 900., cx);
    assert_eq!(width(Side::Right, cx), Some(px(180.)));
}

/// Where the panels on the screen are, by their names.
type Places = std::collections::BTreeMap<String, Bounds<Pixels>>;

fn places(window: AnyWindowHandle, cx: &mut TestAppContext) -> Places {
    let places = places_or_none(window, cx);
    assert!(!places.is_empty());
    places
}

fn places_or_none(window: AnyWindowHandle, cx: &mut TestAppContext) -> Places {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        let panels = window.find_all_by_role(Role::TabPanel);
        let named = panels
            .iter()
            .map(|panel| (panel.label().unwrap_or_default().to_owned(), panel.bounds()));
        named.collect()
    })
    .unwrap()
}

/// Rounding can move an edge by a pixel.
fn assert_same(one: &Places, other: &Places) {
    assert!(one.keys().eq(other.keys()), "{one:?} and {other:?}");
    for (name, place) in one {
        let edges = |of: &Bounds<Pixels>| [of.left(), of.top(), of.right(), of.bottom()];
        let mut pairs = edges(place).into_iter().zip(edges(&other[name]));
        let is_same = pairs.all(|(one, other)| (one - other).abs() <= px(1.));
        assert!(is_same, "{name}: {one:?} and {other:?}");
    }
}

fn assert_no_overlap(all: &Places, width: f32, height: f32) {
    for (name, place) in all {
        let is_inside = place.left() >= px(-1.)
            && place.top() >= px(-1.)
            && place.right() <= px(width + 1.)
            && place.bottom() <= px(height + 1.);
        assert!(
            is_inside,
            "{name} stands outside {width} by {height}: {all:?}"
        );
        for (other, beside) in all.iter().filter(|(other, _)| *other > name) {
            let both = place.intersect(beside).size;
            let is_free = both.width <= px(1.) || both.height <= px(1.);
            assert!(is_free, "{name} lies over {other}: {all:?}");
        }
    }
}

/// Puts the console beside the view, in the middle.
fn split_the_middle(window: AnyWindowHandle, cx: &mut TestAppContext) {
    resize_window(window, 1440., 900., cx);
    let tab = tab_at("Tools", window, cx);
    drag(window, tab, point(px(1000.), px(200.)), cx);
    assert_eq!(side("console", cx), Some(Side::Middle));
    wait(cx);
}

/// Gives the focus to a panel, also when it is on the screen already.
fn go_to(panel: &'static str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    for _ in 0..2 {
        if focused(window, cx) != Some(panel) {
            act(window, toggle(panel), cx);
        }
    }
    assert_eq!(focused(window, cx), Some(panel));
}
