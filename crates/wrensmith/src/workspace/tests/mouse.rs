// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Tabs and edges that a person moves, and the commands on what has the focus.

use gpui_kit::component::{ActiveTheme, window_paddings};
use gpui_kit::{Decorations, Tiling};

use wrensmith_desktop::look::{ChosenColours, Contrast, SystemLook};

use super::*;
use crate::theme;

/// The name that GPUI Kit gives to the button with the tabs that have no room. It comes in the language of the app.
const HIDDEN_TABS: &str = "All tabs";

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
                point(bounds.left() + px(279.5), bounds.center().y),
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
    resize_window(window, 2500., 1300., cx);
    assert_eq!(width(Side::Left, cx), Some(px(560.)));
    drag(
        window,
        // The bar with the places is 96 pixels wide here.
        point(px(655.5), px(600.)),
        point(px(696.), px(600.)),
        cx,
    );
    assert_eq!(width(Side::Left, cx), Some(px(600.)));
    cx.update(|cx| set_look(Look::default(), cx));
    cx.run_until_parked();
    assert_eq!(width(Side::Left, cx), Some(px(300.)));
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

/// The view gets all of it, and the icon in the bar brings the panel back.
#[gpui_kit::test]
fn a_hidden_bottom_leaves_nothing_behind(cx: &mut TestAppContext) {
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
        let view = places(window, &mut cx)["Game"];
        let all = cx.read(workspace_bounds);
        assert!((view.bottom() - all.bottom()).abs() <= px(1.), "{view:?}");
        cx.quit();
    }
}

/// The minus at the top of a panel is the command that hides it.
#[gpui_kit::test]
fn the_minus_hides_a_panel_and_no_other_one_comes(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    click_label("Hide Edit", window, cx);
    assert_eq!(on_screen(cx), ["scene", "view", "assets"]);
    click_label("Hide File", window, cx);
    assert_eq!(on_screen(cx), ["scene", "view"]);
    act(window, toggle("agent"), cx);
    assert_eq!(on_screen(cx), ["scene", "view", "agent"]);
}

/// A click on the button in the tabs is the same as the command.
#[gpui_kit::test]
fn the_button_that_fills_the_window_is_our_command(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    click_label("Fill the window with this panel", window, cx);
    assert_eq!(on_screen(cx), ["view"]);
    assert!(!state(&toggle("scene"), cx).checked);
    click_label("Fill the window with this panel", window, cx);
    assert_eq!(on_screen(cx), ["scene", "view", "assets", "inspector"]);
    assert!(state(&toggle("scene"), cx).checked);
}

/// GPUI Kit has an action of its own for it, which a file with shortcuts can name.
#[gpui_kit::test]
fn the_menus_follow_when_gpui_kit_puts_a_panel_back(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    act(window, toggle("agent"), cx);
    act(window, panels::FillWindow, cx);
    assert!(!state(&toggle("scene"), cx).checked);
    act(window, gpui_kit::component::dock::ToggleZoom, cx);
    assert_eq!(on_screen(cx), ["scene", "view", "assets", "agent"]);
    assert!(state(&toggle("scene"), cx).checked);
}

/// Hiding the only panel of a side leaves no tabs there to drop another one on.
#[gpui_kit::test]
fn the_mouse_brings_a_panel_to_an_empty_side(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    resize_window(window, 1440., 900., cx);
    act(window, toggle("scene"), cx);
    let before = width(Side::Right, cx);
    let tab = tab_at("Tools", window, cx);
    let bounds = cx.read(workspace_bounds);
    drag(
        window,
        tab,
        point(bounds.left() + px(12.), bounds.center().y),
        cx,
    );
    assert_eq!(side("console", cx), Some(Side::Left));
    assert!(on_screen(cx).contains(&"console"));
    assert_eq!(width(Side::Left, cx), Some(px(280.)));
    assert_eq!(width(Side::Right, cx), before, "the others keep their size");
}

#[gpui_kit::test]
fn the_places_to_drop_go_when_the_person_lets_go(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    resize_window(window, 1440., 900., cx);
    act(window, toggle("scene"), cx);
    let all = cx.read(workspace_bounds);
    let tab = tab_at("Tools", window, cx);
    cx.update_window(window, |_, window, cx| {
        let on_the_way = tab + point(px(0.), px(-200.));
        window.pointer_down(tab, MouseButton::Left, cx);
        window.pointer_move(tab + point(px(8.), px(-8.)), Some(MouseButton::Left), cx);
        window.pointer_move(on_the_way, Some(MouseButton::Left), cx);
        assert_eq!(workspace_bounds(cx).left(), all.left() + px(40.));
        assert_eq!(
            workspace_bounds(cx).right(),
            all.right(),
            "that side has panels"
        );
        window.render_frame(cx);
        assert!(window.find("carried").visible(), "it has our name");
        window.press("escape", cx);
        window.pointer_up(tab, MouseButton::Left, cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(workspace_bounds(cx), all);
    })
    .unwrap();
    assert_eq!(side("console", cx), Some(Side::Bottom));
}

#[gpui_kit::test]
fn the_keys_move_the_edge_of_a_split_by_one_step(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    split_the_middle(window, cx);
    go_to("view", window, cx);
    let width = |cx: &mut TestAppContext| places(window, cx)["Game"].size.width;
    let first = width(cx);
    for step in 1..4_u16 {
        act(window, panels::Wider, cx);
        assert_eq!(width(cx), first + px(32.) * f32::from(step));
    }
    act(window, panels::Narrower, cx);
    assert_eq!(width(cx), first + px(64.));
}

/// A click on a tab, or the Tab key, puts the focus on the tab and not in its panel.
#[gpui_kit::test]
fn a_command_acts_on_the_panel_of_the_tab_with_the_focus(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    resize_window(window, 1440., 900., cx);
    let focus_the_tab = |cx: &mut TestAppContext| {
        let tab = tab_at("Edit", window, cx);
        drag(window, tab, tab, cx);
    };
    focus_the_tab(cx);
    assert_eq!(focused(window, cx), Some("inspector"));
    act(window, panels::Wider, cx);
    assert_eq!(width(Side::Right, cx), Some(px(360.)));
    act(window, panels::NextTab, cx);
    assert!(on_screen(cx).contains(&"agent"));
    act(window, panels::PreviousTab, cx);
    focus_the_tab(cx);
    cx.simulate_keystrokes(window, "f6 f6 f6");
    assert_eq!(
        focused(window, cx),
        Some("scene"),
        "the one after the inspector and the bars"
    );
    focus_the_tab(cx);
    act(window, panels::FillWindow, cx);
    assert_eq!(on_screen(cx), ["inspector"]);
    act(window, panels::FillWindow, cx);
    focus_the_tab(cx);
    act(window, panels::MoveLeft, cx);
    assert_eq!(side("inspector", cx), Some(Side::Left));
}

/// The empty middle is ours, and the dock of GPUI Kit draws the rest.
#[gpui_kit::test]
fn the_empty_middle_has_the_focus_and_takes_a_panel(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    resize_window(window, 1440., 900., cx);
    go_to("view", window, cx);
    act(window, panels::Hide, cx);
    assert!(!on_screen(cx).contains(&"view"));
    assert_eq!(
        focused(window, cx),
        Some("scene"),
        "the first one that is left"
    );
    go_to("scene", window, cx);
    cx.simulate_keystrokes(window, "f6");
    assert_eq!(focused(window, cx), None, "the empty middle is next");
    cx.simulate_keystrokes(window, "f6");
    assert_eq!(focused(window, cx), Some("assets"));
    let tab = tab_at("File", window, cx);
    drag(window, tab, point(px(700.), px(300.)), cx);
    assert_eq!(side("assets", cx), Some(Side::Middle));
    let place = places(window, cx)["File"];
    assert_eq!((place.left(), place.right()), (px(328.), px(1064.)));
}

/// The outer split and the inner one both have a hidden part, which the dock counts.
#[gpui_kit::test]
fn a_split_in_a_split_fills_its_place(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    split_the_middle(window, cx);
    // The console over the inspector over the agent, beside the view.
    for (tab, y) in [("Edit", 650.), ("Task", 660.)] {
        let tab = tab_at(tab, window, cx);
        drag(window, tab, point(px(905.), px(y)), cx);
    }
    go_to("console", window, cx);
    act(window, panels::Taller, cx);
    let all = places(window, cx);
    let column = ["Tools", "Edit", "Task"].map(|name| all[name]);
    assert!(column.iter().all(|part| part.left() == column[0].left()));
    assert!(column.is_sorted_by(|over, under| over.bottom() <= under.top()));
    go_to("inspector", window, cx);
    act(window, panels::Hide, cx);
    let without = places(window, cx);
    wait(cx);
    save_as_mine(window, cx);
    act(window, named("Mine"), cx);
    assert_same(&places(window, cx), &without);
    go_to("console", window, cx);
    act(window, panels::Taller, cx);
    let taller = places(window, cx);
    let height = |of: &Places| of["Tools"].size.height;
    assert_eq!(height(&taller), height(&without) + px(32.));
    // The last part has the room of the hidden one too, so it can give all of that.
    for _ in 0..20 {
        act(window, panels::Taller, cx);
    }
    // The tabs above it are in the least size too.
    let task = places(window, cx)["Task"];
    assert_eq!(
        task.bottom() - places(window, cx)["Tools"].bottom(),
        px(100.)
    );
}

/// Without any panel the empty middle is all that can have the focus.
#[gpui_kit::test]
fn the_empty_middle_gets_the_focus_after_the_last_panel(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    for kind in kinds() {
        go_to(kind.name(), window, cx);
        act(window, panels::Hide, cx);
    }
    assert_eq!(on_screen(cx), [""; 0]);
    let start = workspace(cx).read_with(cx, |it, _| it.start.focus.clone());
    let has_focus = cx.update_window(window, |_, window, _| start.is_focused(window));
    assert!(has_focus.unwrap());
}

/// On Linux the app draws the shadow of its window itself.
#[gpui_kit::test]
fn the_panels_leave_the_shadow_free(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    let workspace = workspace(cx);
    resize_window(window, 1000., 700., cx);
    let before = cx.read(|cx| workspace.read(cx).room.unwrap().size);
    let tiling = Tiling::default();
    cx.simulate_window_decorations_change(window, Decorations::Client { tiling });
    let shadow = cx.update_window(window, |_, window, _| {
        // GPUI Kit does this by itself on Linux only.
        window.set_client_inset(px(20.));
        window_paddings(window)
    });
    resize_window(window, 1001., 700., cx);
    let shadow = shadow.unwrap();
    assert!(shadow.left > Pixels::ZERO);
    let after = cx.read(|cx| workspace.read(cx).room.unwrap().size);
    assert_eq!(
        after.width,
        before.width + px(1.) - shadow.left - shadow.right
    );
    assert_eq!(after.height, before.height - shadow.top - shadow.bottom);
}

/// The dock counts the size of a hidden part, and nobody sees it.
#[gpui_kit::test]
fn a_hidden_part_of_a_split_takes_no_room(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    split_the_middle(window, cx);
    let tab = tab_at("Edit", window, cx);
    drag(window, tab, point(px(1045.), px(350.)), cx);
    go_to("console", window, cx);
    act(window, panels::Hide, cx);
    let before = places(window, cx);
    assert_eq!(before["Game"].top(), before["Edit"].top());
    assert_eq!(before["Game"].right(), before["Edit"].left());
    wait(cx);
    save_as_mine(window, cx);
    act(window, named("Mine"), cx);
    assert_eq!(places(window, cx), before);
    go_to("view", window, cx);
    act(window, panels::Wider, cx);
    let wider = places(window, cx)["Game"].size.width;
    assert_eq!(wider, before["Game"].size.width + px(32.));
}

/// Three parts on the right, with a hidden one between them.
fn split_the_right(window: AnyWindowHandle, cx: &mut TestAppContext) {
    resize_window(window, 1440., 900., cx);
    for (tab, y) in [("Task", 880.), ("Tools", 455.)] {
        let tab = tab_at(tab, window, cx);
        drag(window, tab, point(px(1228.), px(y)), cx);
    }
    let all = places(window, cx);
    let [first, second, third] = ["Edit", "Tools", "Task"].map(|name| all[name]);
    assert!(first.bottom() <= second.top() && second.bottom() <= third.top());
    go_to("inspector", window, cx);
    act(window, panels::Taller, cx);
    go_to("console", window, cx);
    act(window, panels::Hide, cx);
}

/// A side has no sizes while it is closed, so its parts get theirs when it opens.
#[gpui_kit::test]
fn a_side_that_opens_later_has_the_sizes_of_the_last_time(cx: &mut TestAppContext) {
    for width_at_the_start in [1440., 800.] {
        let around = tempfile::tempdir().unwrap();
        let mut first = cx.new_app();
        let window = start(around.path(), &mut first);
        split_the_right(window, &mut first);
        let before = places(window, &mut first);
        let has_room = width_at_the_start > 1000.;
        if has_room {
            act(window, panels::ToggleRightSide, &mut first);
        } else {
            // The left side opened last, so the right one closes when there is no room.
            for _ in 0..2 {
                act(window, panels::ToggleLeftSide, &mut first);
            }
        }
        wait(&mut first);
        save_as_mine(window, &mut first);
        act(window, CloseWindow, &mut first);
        first.quit();
        let mut second = cx.new_app();
        let window = start(around.path(), &mut second);
        resize_window(window, width_at_the_start, 900., &mut second);
        act(window, named("Mine"), &mut second);
        assert_eq!(width(Side::Right, &second), None);
        resize_window(window, 1440., 900., &mut second);
        if has_room {
            act(window, panels::ToggleRightSide, &mut second);
        }
        assert_same(&places(window, &mut second), &before);
        second.quit();
    }
}

/// The parts of a split keep their shares in every window, also with a hidden one between them.
#[gpui_kit::test]
fn a_window_of_another_size_keeps_the_shares(cx: &mut TestAppContext) {
    for hides in [false, true] {
        let around = tempfile::tempdir().unwrap();
        let mut first = cx.new_app();
        let window = start(around.path(), &mut first);
        split_the_middle(window, &mut first);
        let tab = tab_at("Edit", window, &mut first);
        drag(window, tab, point(px(1090.), px(350.)), &mut first);
        go_to("view", window, &mut first);
        act(window, panels::Wider, &mut first);
        if hides {
            go_to("console", window, &mut first);
            act(window, panels::Hide, &mut first);
        }
        let before = places(window, &mut first);
        resize_window(window, 1200., 700., &mut first);
        wait(&mut first);
        let smaller = places(window, &mut first);
        resize_window(window, 1440., 900., &mut first);
        assert_eq!(places(window, &mut first), before, "hides: {hides}");
        act(window, CloseWindow, &mut first);
        first.quit();
        let mut second = cx.new_app();
        let window = start(around.path(), &mut second);
        resize_window(window, 1200., 700., &mut second);
        assert_eq!(places(window, &mut second), smaller, "hides: {hides}");
        second.quit();
    }
}

/// Five panels want to stand beside each other in a side that has room for three.
#[gpui_kit::test]
fn a_side_grows_for_its_parts_and_then_takes_tabs(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    resize_window(window, 1440., 900., cx);
    let drop = |tab: &str, cx: &mut TestAppContext| {
        let at = tab_at(tab, window, cx);
        drag(window, at, point(px(1385.), px(500.)), cx);
        places(window, cx)
    };
    for (count, tab) in ["Task", "Tools", "File", "Add"].into_iter().enumerate() {
        let all = drop(tab, cx);
        let on_the_right = all.values().filter(|it| it.left() >= all["Game"].right());
        assert_eq!(on_the_right.count(), count + 2, "{all:?}");
        assert_no_overlap(&all, 1440., 900.);
    }
    assert_eq!(width(Side::Right, cx), Some(px(500.)));
    // The parts that have no room in a small window come back later.
    let before = places(window, cx);
    resize_window(window, 800., 500., cx);
    let small = places(window, cx);
    assert_no_overlap(&small, 800., 500.);
    assert!(small.len() < before.len());
    // A part that is not there joins the tabs of the one beside it.
    act(window, toggle("scene"), cx);
    assert_eq!(focused(window, cx), Some("scene"));
    assert_no_overlap(&places(window, cx), 800., 500.);
    let tab = tab_at("Game", window, cx);
    drag(window, tab, point(px(790.), px(250.)), cx);
    assert_eq!(focused(window, cx), Some("view"));
    assert_no_overlap(&places(window, cx), 800., 500.);
}

#[gpui_kit::test]
fn the_focus_goes_with_a_dropped_panel(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    resize_window(window, 1440., 900., cx);
    // Beside the view, and then as a tab with it.
    for to in [point(px(1000.), px(200.)), point(px(500.), px(400.))] {
        let tab = tab_at("Tools", window, cx);
        drag(window, tab, to, cx);
        assert_eq!(side("console", cx), Some(Side::Middle));
        assert_eq!(focused(window, cx), Some("console"));
    }
    act(window, panels::Hide, cx);
    assert!(!on_screen(cx).contains(&"console"));
}

#[gpui_kit::test]
fn the_focus_stays_in_the_window_when_a_command_hides_a_panel(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    go_to("inspector", window, cx);
    act(window, toggle("inspector"), cx);
    assert!(!on_screen(cx).contains(&"inspector"));
    assert_eq!(focused(window, cx), Some("view"), "the view gets the room");
    act(window, toggle("inspector"), cx);
    assert_eq!(focused(window, cx), Some("inspector"));
}

#[gpui_kit::test]
fn escape_lets_go_of_a_panel(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    resize_window(window, 1440., 900., cx);
    let tab = tab_at("Tools", window, cx);
    cx.update_window(window, |_, window, cx| {
        window.pointer_down(tab, MouseButton::Left, cx);
        for to in [point(px(900.), px(300.)), point(px(1000.), px(200.))] {
            window.pointer_move(to, Some(MouseButton::Left), cx);
            window.render_frame(cx);
        }
        assert!(cx.has_active_drag());
    })
    .unwrap();
    let marks = |cx: &mut TestAppContext| {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            let colour = cx.theme().drop_target.into();
            let quads = window.painted_quads().into_iter();
            quads.filter(|quad| quad.background == colour).count()
        })
        .unwrap()
    };
    assert!(marks(cx) > 0);
    cx.simulate_keystrokes(window, "escape");
    assert!(!cx.update(|cx| cx.has_active_drag()));
    assert_eq!(marks(cx), 0);
    cx.update_window(window, |_, window, cx| {
        window.pointer_up(point(px(1000.), px(200.)), MouseButton::Left, cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(side("console", cx), Some(Side::Bottom));
}

/// A person sees where the focus is, also when it is on the empty middle.
#[gpui_kit::test]
fn the_empty_middle_shows_a_ring(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    resize_window(window, 1440., 900., cx);
    go_to("view", window, cx);
    act(window, panels::Hide, cx);
    go_to("scene", window, cx);
    cx.simulate_keystrokes(window, "f6");
    let has_ring = cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        let ring = cx.theme().ring;
        let scale = window.scale_factor();
        // The middle has what the sides and their bars leave.
        let is_middle = |width: f32| (width / scale - 736.).abs() < 1.;
        let quads = window.painted_quads().into_iter();
        let mut rings = quads.filter(|quad| quad.border_color == ring);
        rings.any(|quad| is_middle(quad.bounds.size.width.as_f32()))
    });
    assert!(has_ring.unwrap());
}

/// Shows the menu of the tabs that have no room, in the narrowest part of a side.
#[gpui_kit::test]
fn a_menu_of_hidden_tabs_in_a_narrow_part_comes_to_rest(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    resize_window(window, 1440., 900., cx);
    for tab in ["Game", "Tools", "File", "Edit"] {
        let tab = tab_at(tab, window, cx);
        // The bottom goes on below this side until its last panel leaves, and then the side is higher.
        let side = workspace(cx)
            .read_with(cx, |it, _| it.extent(Side::Left))
            .unwrap();
        let middle = cx.read(workspace_bounds).top() + side.height / 2.;
        drag(window, tab, point(px(188.), middle), cx);
    }
    for _ in 0..20 {
        act(window, panels::Narrower, cx);
    }
    let items = |cx: &mut TestAppContext| {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.find_all_by_role(Role::MenuItem).len()
        })
        .unwrap()
    };
    // Windows and Linux have a row with menus, which are such items too.
    let menus = items(cx);
    let arrow = cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        let buttons = window.find_all_by_role(Role::Button);
        let button = buttons.iter().find(|it| it.label() == Some(HIDDEN_TABS));
        button.unwrap().bounds().center()
    });
    let arrow = arrow.unwrap();
    drag(window, arrow, arrow, cx);
    assert_eq!(items(cx), menus + 5, "the menu is open");
    cx.update_window(window, |_, window, cx| {
        window.pointer_move(point(arrow.x - px(17.), arrow.y + px(57.)), None, cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(items(cx), menus + 5);
}

/// The part with the focus has no room when the window gets smaller.
#[gpui_kit::test]
fn the_focus_leaves_a_part_without_room(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    resize_window(window, 1440., 900., cx);
    for tab in ["Task", "Add", "File", "Tools"] {
        let tab = tab_at(tab, window, cx);
        drag(window, tab, point(px(1385.), px(500.)), cx);
    }
    let last = focused(window, cx).unwrap();
    assert!(on_screen(cx).contains(&last));
    resize_window(window, 800., 500., cx);
    assert!(!on_screen(cx).contains(&last), "{last} has no room");
    let now = focused(window, cx).unwrap();
    assert!(on_screen(cx).contains(&now), "{now} has the focus");
}

/// The menus and the keys act on the panel that the person pressed, and not on what is around its name.
#[gpui_kit::test]
fn a_press_on_a_title_or_a_tab_goes_to_its_panel(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    act(window, toggle("agent"), cx);
    act(window, panels::MoveLeft, cx);
    let is_in = |name: &str, cx: &mut TestAppContext| {
        let slot = workspace(cx)
            .read_with(cx, |it, _| it.slots.get(name))
            .unwrap();
        cx.update_window(window, |_, window, cx| {
            slot.focus_handle(cx).contains_focused(window, cx)
        })
        .unwrap()
    };
    // "Add" is behind "Task" now.
    for (title, name, press) in [
        ("File", "assets", MouseButton::Left),
        ("Add", "scene", MouseButton::Right),
        ("Edit", "inspector", MouseButton::Right),
    ] {
        act(window, toggle("inspector"), cx);
        act(window, toggle("inspector"), cx);
        go_to("view", window, cx);
        let at = tab_at(title, window, cx);
        cx.update_window(window, |_, window, cx| {
            window.pointer_down(at, press, cx);
            window.pointer_up(at, press, cx);
        })
        .unwrap();
        cx.simulate_keystrokes(window, "escape");
        cx.run_until_parked();
        assert!(on_screen(cx).contains(&name), "{title}");
        assert!(is_in(name, cx), "{title}");
    }
}

/// The button for hidden tabs comes and goes with the room, also when the window jumps to another size.
#[gpui_kit::test]
fn the_button_for_hidden_tabs_is_there_only_when_some_are_hidden(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    resize_window(window, 1440., 900., cx);
    for tab in ["Tools", "File", "Edit", "Task"] {
        let tab = tab_at(tab, window, cx);
        drag(window, tab, point(px(600.), px(400.)), cx);
    }
    let is_there = |cx: &mut TestAppContext| {
        cx.run_until_parked();
        // Without a drawing of the test, because the app has to ask for it.
        cx.update_window(window, |_, window, _| {
            let buttons = window.find_all_by_role(Role::Button);
            buttons
                .iter()
                .any(|button| button.label() == Some(HIDDEN_TABS))
        })
        .unwrap()
    };
    assert_eq!(width(Side::Middle, cx), None);
    assert!(!is_there(cx), "the five fit");
    for (wide, some_are_hidden) in [(640., true), (1440., false)] {
        resize_window(window, wide, 900., cx);
        assert_eq!(is_there(cx), some_are_hidden, "{wide}");
    }
}

/// The tab in front stays in sight when the window gets smaller.
#[gpui_kit::test]
fn the_tab_in_front_is_in_sight_in_a_smaller_window(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    resize_window(window, 1440., 900., cx);
    for tab in ["Tools", "File", "Edit", "Task"] {
        let tab = tab_at(tab, window, cx);
        drag(window, tab, point(px(600.), px(400.)), cx);
    }
    assert_eq!(focused(window, cx), Some("agent"));
    for wide in [1000., 500., 400.] {
        resize_window(window, wide, 900., cx);
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.render_frame(cx);
            let tabs = window.find_all_by_role(Role::Tab);
            let front = tabs.iter().find(|tab| tab.label() == Some("Task")).unwrap();
            let (front, room) = (front.bounds(), workspace_bounds(cx));
            assert!(front.left() >= room.left(), "{wide}: {front:?}");
            assert!(front.right() <= room.right(), "{wide}: {front:?}");
        })
        .unwrap();
    }
}

/// The places to drop make the row narrower, and the tabs stay where the person scrolled them.
#[gpui_kit::test]
fn the_tabs_stay_while_a_person_drags_one(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    resize_window(window, 1440., 900., cx);
    for tab in ["Tools", "File", "Edit", "Task"] {
        let tab = tab_at(tab, window, cx);
        drag(window, tab, point(px(600.), px(400.)), cx);
    }
    act(window, toggle("scene"), cx);
    resize_window(window, 400., 900., cx);
    // The row starts behind the place to drop.
    let first = |window: &Window, cx: &App| {
        let tabs = window.find_all_by_role(Role::Tab);
        tabs[0].bounds().left() - workspace_bounds(cx).left()
    };
    let tab = cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.render_frame(cx);
        let row = workspace_bounds(cx).origin + point(px(60.), px(16.));
        assert!(first(window, cx) < px(0.), "the last tab is in front");
        window.pointer_move(row, None, cx);
        let far = gpui_kit::ScrollDelta::Pixels(point(px(900.), px(0.)));
        let scroll = gpui_kit::ScrollEvent {
            position: row,
            delta: far,
            ..gpui_kit::ScrollEvent::default()
        };
        window.dispatch_event(gpui_kit::InputEvent::to_platform_input(scroll), cx);
        window.render_frame(cx);
        assert_eq!(first(window, cx), px(0.));
        row
    });
    let tab = tab.unwrap();
    cx.update_window(window, |_, window, cx| {
        window.pointer_down(tab, MouseButton::Left, cx);
        for down in [20., 100., 120.] {
            window.pointer_move(tab + point(px(20.), px(down)), Some(MouseButton::Left), cx);
            window.render_frame(cx);
        }
        assert!(cx.has_active_drag());
        assert!(
            workspace_bounds(cx).size.width < px(400.),
            "a place to drop"
        );
        assert_eq!(first(window, cx), px(0.));
        window.press("escape", cx);
        window.pointer_up(tab, MouseButton::Left, cx);
    })
    .unwrap();
}

/// Strong contrast and the themes of Windows have another kind of tab.
#[gpui_kit::test]
fn no_part_of_a_tab_or_a_title_lies_over_another_in_any_contrast(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    resize_window(window, 1440., 900., cx);
    for tab in ["Tools", "Task"] {
        let tab = tab_at(tab, window, cx);
        drag(window, tab, point(px(600.), px(400.)), cx);
    }
    let chosen = ChosenColours {
        background: [32, 32, 32],
        text: [255, 255, 255],
        link: [117, 233, 252],
        disabled: [166, 166, 166],
        selection: [142, 227, 240],
        selected_text: [38, 59, 80],
        button: [32, 32, 32],
        button_text: [255, 255, 255],
    };
    for (contrast, percent) in [
        (Contrast::Normal, 100),
        (Contrast::Strong, 100),
        (Contrast::Strong, 200),
        (Contrast::Chosen(chosen), 100),
        (Contrast::Chosen(chosen), 200),
    ] {
        cx.update(|cx| {
            let size = InterfaceSize::new(percent);
            set_look(
                Look {
                    size,
                    ..Look::default()
                },
                cx,
            );
            let now = SystemLook {
                contrast,
                ..SystemLook::default()
            };
            theme::told(now, cx);
        });
        cx.run_until_parked();
        let at = format!("{contrast:?} at {percent}%");
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            let all = |id: &'static str| {
                let found = window.find_all(id).into_iter();
                found.map(|it| it.bounds()).collect::<Vec<_>>()
            };
            let tabs = window.find_all_by_role(Role::Tab);
            let (icons, names) = (all("tab-icon"), all("tab-name"));
            assert!(!tabs.is_empty() && icons.len() == tabs.len(), "{at}");
            assert_eq!(names.len(), tabs.len(), "{at}");
            for ((tab, icon), name) in tabs.iter().zip(icons).zip(names) {
                let tab = tab.bounds();
                let in_order = [tab.left(), icon.left(), icon.right(), name.left()];
                assert!(in_order.is_sorted(), "{at}: {tab:?} {icon:?} {name:?}");
                assert!(name.right() <= tab.right(), "{at}: {tab:?} {name:?}");
                assert!(icon.top() >= tab.top() && icon.bottom() <= tab.bottom());
            }
            // The line below them goes on under the buttons at the end.
            for buttons in all("tab-buttons") {
                let beside = tabs
                    .iter()
                    .filter(|tab| tab.bounds().top() == buttons.top());
                assert!(beside.count() > 0, "{at}: {buttons:?}");
                assert_eq!(buttons.size.height, theme::tab_bar_height(cx), "{at}");
            }
            let titles = window.find_all_by_role(Role::Heading);
            assert!(!titles.is_empty(), "{at}");
            for title in titles {
                let place = title.bounds();
                let hide = format!("Hide {}", title.label().unwrap());
                let hide = window.find_by_label(&hide).bounds();
                assert!(place.right() <= hide.left(), "{at}: {place:?} {hide:?}");
                assert!(hide.bottom() <= place.top() + theme::tab_bar_height(cx));
            }
        })
        .unwrap();
    }
}

/// A person can put two panels of the bottom beside each other.
#[gpui_kit::test]
fn the_minus_leaves_the_part_beside_it(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    resize_window(window, 1440., 900., cx);
    act(window, toggle("console"), cx);
    act(window, toggle("assets"), cx);
    let bottom = places(window, cx)["File"];
    let tools = tab_at("Tools", window, cx);
    drag(
        window,
        tools,
        point(bottom.right() - px(20.), bottom.center().y),
        cx,
    );
    act(window, toggle("assets"), cx);
    if !on_screen(cx).contains(&"assets") {
        act(window, toggle("assets"), cx);
    }
    assert!(
        ["assets", "console"]
            .iter()
            .all(|it| on_screen(cx).contains(it))
    );
    click_label("Hide Tools", window, cx);
    assert!(on_screen(cx).contains(&"assets"));
    assert!(!on_screen(cx).contains(&"console"));
    click_label("Hide File", window, cx);
    assert_eq!(width(Side::Bottom, cx), None);
}

#[gpui_kit::test]
fn the_view_menu_has_what_a_title_has(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let _window = start(around.path(), cx);
    let shown: Vec<_> = cx.read(|cx| {
        let items = cx.global::<Menus>().items().iter();
        let items = items.filter(|item| item.is_in_menu() && item.menu() == "View");
        items.map(|item| item.name().to_string()).collect()
    });
    for name in [
        "Fill the window with this panel",
        "Move this panel to the left side",
        "Move this panel to the right side",
        "Move this panel to the bottom",
        "Move this panel to the middle",
        "Hide this panel",
    ] {
        assert!(shown.iter().any(|it| it == name), "{name}: {shown:?}");
    }
}

/// On Linux GPUI Kit draws the menu of the system in the window, so a test can read and use it there. The same list goes
/// to macOS and Windows.
#[cfg(target_os = "linux")]
#[gpui_kit::test]
fn a_right_click_or_the_keys_open_the_menu_of_a_panel(cx: &mut TestAppContext) {
    fn items(window: AnyWindowHandle, cx: &mut TestAppContext) -> Vec<String> {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            // The row with the menus of the app has such items too, at the very top.
            let menu = window.find_all_by_role(Role::Menu).into_iter().next_back();
            let place = menu.map_or_else(Bounds::default, |menu| menu.bounds());
            let items = window.find_all_by_role(Role::MenuItem).into_iter();
            let inside = items.filter(|item| place.contains(&item.bounds().center()));
            inside
                .filter_map(|item| Some(item.label()?.to_owned()))
                .collect()
        })
        .unwrap()
    }
    let of_a_panel = |away: &str| {
        let all = [
            "Fill the window with this panel",
            "Move this panel to the left side",
            "Move this panel to the right side",
            "Move this panel to the bottom",
            "Move this panel to the middle",
            "Hide this panel",
        ];
        all.into_iter()
            .filter(|item| !item.ends_with(away))
            .collect::<Vec<_>>()
    };
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    for (title, name, away) in [("File", "assets", "bottom"), ("Add", "scene", "left side")] {
        let at = tab_at(title, window, cx);
        cx.update_window(window, |_, window, cx| {
            window.pointer_down(at, MouseButton::Right, cx);
            window.pointer_up(at, MouseButton::Right, cx);
        })
        .unwrap();
        cx.run_until_parked();
        assert_eq!(items(window, cx), of_a_panel(away), "{title}");
        cx.simulate_keystrokes(window, "escape");
        cx.run_until_parked();
        assert_eq!(items(window, cx), [""; 0]);
        assert_eq!(focused(window, cx), Some(name));
        cx.simulate_keystrokes(window, "shift-f10");
        cx.run_until_parked();
        assert_eq!(items(window, cx), of_a_panel(away), "{title}");
        click_label("Hide this panel", window, cx);
        assert!(!on_screen(cx).contains(&name), "{title}");
    }
}
