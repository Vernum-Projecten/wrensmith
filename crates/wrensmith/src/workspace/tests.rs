// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The panels in a real window: moving, hiding, sizes, and coming back after a restart.

#![expect(
    clippy::disallowed_methods,
    reason = "windows have their size in pixels"
)]

use std::cell::Cell;
use std::fs;
use std::path::Path;
use std::rc::Rc;

use gpui_kit::test::{TestEventExt, TestQueryExt, TestWindowExt};
use gpui_kit::{
    Action, AnyWindowHandle, App, AppContext, Bounds, Context, Entity, Focusable, IntoElement,
    MouseButton, Pixels, Point, Render, Role, TestAppContext, Window, div, point, px, size,
};
use wrensmith_project::layout::{Layout, LayoutFiles, LayoutOwner};

use super::{QUIET, Workspace};
use crate::bars::{self, Spot};
use crate::layouts::{self, Delete, Reset, Save, Use};
use crate::menus::Menus;
use crate::messages::Topic;
use crate::messages::tests::open_topics;
use crate::panels::tests::{add_all, kinds};
use crate::panels::{self, Side, Toggle};
use crate::process::tests::{folders, start_app_with};
use crate::theme::{InterfaceSize, Look, set_look};
use crate::{CloseWindow, MainWindow};

fn start(around: &Path, cx: &mut TestAppContext) -> AnyWindowHandle {
    start_app_with(around, add_all, cx)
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
            slot.focus_handle(cx).contains_focused(window, cx)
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

fn saved(around: &Path) -> Option<Layout> {
    let files = LayoutFiles::new(&folders(around));
    files.read(&LayoutOwner::App).unwrap()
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
    assert_eq!(width(Side::Left, cx), Some(px(260.)));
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
    for _ in 0..5 {
        cx.simulate_keystrokes(window, "f6");
        cx.run_until_parked();
        went.extend(focused(window, cx));
    }
    assert_eq!(went, ["scene", "view", "assets", "inspector", "scene"]);
    cx.simulate_keystrokes(window, "shift-f6");
    cx.run_until_parked();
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
    assert_eq!(width(Side::Right, cx), Some(px(352.)));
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

#[gpui_kit::test]
fn the_mouse_moves_an_edge_and_a_tab(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    resize_window(window, 1440., 900., cx);
    let (from, to) = cx
        .update_window(window, |_, window, cx| {
            window.render_frame(cx);
            let bounds = workspace_bounds(cx);
            (
                point(bounds.left() + px(259.5), bounds.center().y),
                point(bounds.left() + px(330.), bounds.center().y),
            )
        })
        .unwrap();
    drag(window, from, to, cx);
    assert_eq!(width(Side::Left, cx), Some(px(330.)));
    wait(cx);
    let text = saved(around.path()).unwrap().panels;
    assert!(text.contains("330"), "{text}");
}

/// A layout keeps the sizes of a text size of 100%, so they fit when the text changes.
#[gpui_kit::test]
fn an_edge_that_moved_at_large_text_keeps_its_place(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    let look = Look {
        size: InterfaceSize::new(200),
        ..Look::default()
    };
    cx.update(|cx| set_look(look, cx));
    resize_window(window, 2400., 1300., cx);
    assert_eq!(width(Side::Left, cx), Some(px(520.)));
    drag(
        window,
        point(px(519.5), px(600.)),
        point(px(600.), px(600.)),
        cx,
    );
    assert_eq!(width(Side::Left, cx), Some(px(600.)));
    cx.update(|cx| set_look(Look::default(), cx));
    cx.run_until_parked();
    assert_eq!(width(Side::Left, cx), Some(px(300.)));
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

/// GPUI Kit keeps the last panel of a side where it is, and ours can leave.
#[gpui_kit::test]
fn the_mouse_takes_the_only_panel_of_a_side_away(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    resize_window(window, 1440., 900., cx);
    let bounds = cx
        .update_window(window, |_, window, cx| {
            window.render_frame(cx);
            workspace_bounds(cx)
        })
        .unwrap();
    let from = bounds.origin + point(px(24.), px(14.));
    let to = point(bounds.right() - px(100.), bounds.center().y);
    drag(window, from, to, cx);
    assert_eq!(side("scene", cx), Some(Side::Right));
    assert_eq!(width(Side::Left, cx), None);
}

/// The tabs of the closed bottom stay on the screen at every text size.
#[gpui_kit::test]
fn a_click_on_a_tab_opens_the_closed_bottom(cx: &mut TestAppContext) {
    for percent in [100, 200] {
        let around = tempfile::tempdir().unwrap();
        let mut cx = cx.new_app();
        let window = start(around.path(), &mut cx);
        let look = Look {
            size: InterfaceSize::new(percent),
            ..Look::default()
        };
        cx.update(|cx| set_look(look, cx));
        resize_window(window, 1440., 1200., &mut cx);
        act(window, panels::ToggleBottom, &mut cx);
        assert_eq!(width(Side::Bottom, &cx), None);
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            let tabs = window.find_all_by_role(Role::Tab).into_iter();
            let tab = tabs.map(|tab| tab.bounds()).max_by_key(Bounds::top);
            let tab = tab.unwrap();
            assert!(tab.bottom() <= window.viewport_size().height + px(1.));
            window.pointer_down(tab.center(), MouseButton::Left, cx);
            window.pointer_up(tab.center(), MouseButton::Left, cx);
        })
        .unwrap();
        cx.run_until_parked();
        assert!(width(Side::Bottom, &cx).is_some(), "{percent}");
        cx.quit();
    }
}

#[gpui_kit::test]
fn the_smallest_window_and_large_text_keep_room_for_the_middle(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    resize_window(window, 800., 500., cx);
    assert_eq!(width(Side::Left, cx), None);
    assert_eq!(width(Side::Right, cx), Some(px(320.)));
    act(window, panels::ToggleLeftSide, cx);
    assert_eq!(width(Side::Left, cx), Some(px(260.)));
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
    assert_eq!(widths, [260., 320., 220.].map(|size| Some(px(size))));
}

#[gpui_kit::test]
fn the_layout_comes_back_after_a_restart(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    act(window, toggle("agent"), cx);
    act(window, panels::MoveLeft, cx);
    act(window, panels::Wider, cx);
    act(window, toggle("assets"), cx);
    let shown = on_screen(cx);
    // Closing the window saves what did not settle yet.
    act(window, CloseWindow, cx);
    cx.quit();
    let mut cx = cx.new_app();
    start(around.path(), &mut cx);
    assert_eq!(on_screen(&cx), shown);
    assert_eq!(side("agent", &cx), Some(Side::Left));
    assert_eq!(width(Side::Left, &cx), Some(px(292.)));
}

#[gpui_kit::test]
fn a_panel_that_is_gone_leaves_the_rest_and_keeps_its_place(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    act(window, toggle("agent"), cx);
    act(window, panels::MoveLeft, cx);
    wait(cx);
    cx.quit();
    // This app has every panel but the agent.
    let mut cx = cx.new_app();
    let fewer = |cx: &mut App| {
        for kind in kinds() {
            if kind.name() != "agent" {
                panels::add(kind, cx);
            }
        }
    };
    let window = start_app_with(around.path(), fewer, &mut cx);
    let shown = cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.find_all_by_role(Role::Tab).len()
    });
    assert_eq!(shown.unwrap(), 5, "nobody sees the one that is gone");
    act(window, toggle("console"), &mut cx);
    wait(&mut cx);
    cx.quit();
    let mut cx = cx.new_app();
    start(around.path(), &mut cx);
    assert_eq!(side("agent", &cx), Some(Side::Left));
    assert!(on_screen(&cx).contains(&"console"));
}

#[gpui_kit::test]
fn a_file_that_cannot_be_used_gives_the_layout_of_the_app(cx: &mut TestAppContext) {
    for text in [
        "[[[",
        "version = 1\npanels = \"{\"\n",
        "version = 9\npanels = \"\"\n",
    ] {
        let around = tempfile::tempdir().unwrap();
        let file = around.path().join("data/layouts/app.toml");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, text).unwrap();
        let mut cx = cx.new_app();
        let window = start(around.path(), &mut cx);
        assert_eq!(on_screen(&cx), ["scene", "view", "assets", "inspector"]);
        act(window, toggle("scene"), &mut cx);
        wait(&mut cx);
        let now = fs::read_to_string(&file).unwrap();
        assert_eq!(now == text, text.contains('9'), "only a newer file stays");
        cx.quit();
    }
}

#[gpui_kit::test]
fn a_layout_with_a_name_is_saved_used_and_deleted(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    act(window, toggle("agent"), cx);
    act(window, panels::MoveLeft, cx);
    assert!(!can(window, &Delete, cx), "the one of the app has no name");
    act(window, Save, cx);
    cx.simulate_keystrokes(window, "M i n e enter");
    cx.run_until_parked();
    let named = Use {
        name: "Mine".into(),
    };
    assert!(cx.read(|cx| cx.global::<Menus>().state(&named).is_some()));
    act(window, Reset, cx);
    assert_eq!(side("agent", cx), Some(Side::Right));
    cx.quit();

    let mut cx = cx.new_app();
    let window = start(around.path(), &mut cx);
    act(window, named.clone(), &mut cx);
    assert_eq!(side("agent", &cx), Some(Side::Left));
    act(window, Delete, &mut cx);
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        let delete = window.find_by_label("Delete").bounds().center();
        window.pointer_down(delete, MouseButton::Left, cx);
        window.pointer_up(delete, MouseButton::Left, cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert!(cx.read(|cx| cx.global::<Menus>().state(&named).is_none()));
    assert_eq!(side("agent", &cx), Some(Side::Left), "the panels stay");
    assert_eq!(open_topics(&mut cx), []);
}

#[gpui_kit::test]
fn a_named_layout_that_is_not_saved_is_told(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    let file = around.path().join("data/layouts.toml");
    fs::write(&file, "version = 9\n").unwrap();
    act(window, Save, cx);
    cx.simulate_keystrokes(window, "A enter");
    cx.run_until_parked();
    assert_eq!(open_topics(cx), [Topic::LayoutNotSaved]);
    assert_eq!(fs::read_to_string(&file).unwrap(), "version = 9\n");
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
        assert!(window.find("find").visible() && window.find("guide").visible());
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
    cx.update(MainWindow::open).detach();
    cx.run_until_parked();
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
        bars::add(Spot::Work, move |_, _| Counter(Rc::clone(&counted)), cx);
    };
    let window = start_app_with(around.path(), prepare, cx);
    act(window, toggle("agent"), cx);
    wait(cx);
    let file = around.path().join("data/layouts/app.toml");
    fs::remove_file(&file).unwrap();
    let before = drawn.get();
    assert!(before > 0);
    for _ in 0..20 {
        wait(cx);
    }
    assert_eq!(drawn.get(), before);
    assert!(!file.exists(), "it wrote the same layout again");
}
