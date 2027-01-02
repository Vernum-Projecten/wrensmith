// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Menus, lists and tips at each edge of the window, on a screen that shows all at 150%.

#![expect(
    clippy::disallowed_methods,
    reason = "windows have their size in pixels"
)]

use std::time::Duration;

use gpui_kit::component::Root;
use gpui_kit::component::menu::AppMenuBar;
use gpui_kit::test::{TestEventExt, TestQueryExt, TestWindowExt};
use gpui_kit::{
    AnyWindowHandle, AppContext, Bounds, Context, Entity, IntoElement, ParentElement, Pixels,
    Point, Render, Role, Styled, TestAppContext, Window, div, point, px, size,
};

use crate::desk::{Desk, write};
use crate::person::{
    MAIN, act, click, click_at, look, new_desk, open_folder, press, read, remember, size_text,
    start, wait_id, wait_so, wait_words, wait_work, words,
};
use crate::scenes::HUT;

/// The keys of the list with every command.
const PALETTE: &str = if cfg!(target_os = "macos") {
    "cmd-shift-p"
} else {
    "ctrl-shift-p"
};

type Found = Vec<(String, Bounds<Pixels>)>;

/// Returns the name and the place of everything with this role.
fn with_role(role: Role, window: AnyWindowHandle, cx: &mut TestAppContext) -> Found {
    let found = look(window, cx, |window| {
        let all = window.find_all_by_role(role).into_iter();
        all.map(|it| (it.label().unwrap_or_default().to_owned(), it.bounds()))
            .collect()
    });
    found.unwrap()
}

/// Shows the window in its smallest and in an ordinary size, with small and large text.
fn in_each_size(
    desk: &Desk,
    window: AnyWindowHandle,
    cx: &mut TestAppContext,
    mut check: impl FnMut(&str, &mut TestAppContext),
) {
    cx.simulate_window_scale_factor_change(window, 1.5);
    for (width, height, text) in [(800., 500., 100), (800., 500., 200), (1440., 900., 150)] {
        // The first window is one of the app, and the one to check can be of the test.
        let first = *cx.windows().first().unwrap();
        size_text(text, desk, first, cx);
        cx.simulate_window_resize(window, size(px(width), px(height)));
        read(cx);
        assert_eq!(look(window, cx, Window::scale_factor), Some(1.5));
        check(&format!("{width} by {height}, text at {text}%"), cx);
    }
}

fn whole(window: AnyWindowHandle, cx: &mut TestAppContext) -> Bounds<Pixels> {
    Bounds {
        origin: Point::default(),
        size: look(window, cx, Window::viewport_size).unwrap(),
    }
}

/// Fails for a part that is not whole in the window. Half a pixel is a matter of rounding.
fn assert_inside(what: &str, part: Bounds<Pixels>, window: Bounds<Pixels>) {
    let room = window.dilate(px(0.5));
    let is_inside = room.contains(&part.origin) && room.contains(&part.bottom_right());
    assert!(is_inside, "{what} is at {part:?}, outside {window:?}");
}

/// Opens the menu of each of these buttons, and each menu inside it, and says how many there were of both.
fn open_each_menu(
    window: AnyWindowHandle,
    at: &str,
    role: Role,
    has_menu: impl Fn(&str) -> bool,
    cx: &mut TestAppContext,
) -> [usize; 2] {
    let room = whole(window, cx);
    let (mut count, mut count_inside) = (0, 0);
    for (name, place) in with_role(role, window, cx) {
        if !has_menu(&name) || !room.contains(&place.center()) {
            continue;
        }
        click_at(window, place.center(), cx);
        read(cx);
        let menus = with_role(Role::Menu, window, cx);
        // A person cannot reach a button that is scrolled out of its list.
        let Some((_, menu)) = menus.first() else {
            continue;
        };
        assert_eq!(menus.len(), 1, "{at}: the menu of {name}");
        assert_inside(&format!("{at}: the menu of {name}"), *menu, room);
        for (_, menu) in open_inner_menus(window, cx) {
            assert_inside(&format!("{at}: a menu inside {name}"), menu, room);
            count_inside += 1;
        }
        count += 1;
        // The last one inside can still be open.
        for _ in 0..3 {
            if !with_role(Role::Menu, window, cx).is_empty() {
                press(window, "escape", cx);
                read(cx);
            }
        }
        assert_eq!(
            with_role(Role::Menu, window, cx),
            Vec::new(),
            "{at}: {name}"
        );
    }
    [count, count_inside]
}

/// Right-clicks each title and tab. Only on Linux the window draws this menu, and the system keeps the others on the
/// screen.
#[cfg(target_os = "linux")]
fn open_the_menu_of_each_head(window: AnyWindowHandle, at: &str, cx: &mut TestAppContext) {
    use gpui_kit::MouseButton;
    let room = whole(window, cx);
    let mut heads = with_role(Role::Heading, window, cx);
    heads.extend(with_role(Role::Tab, window, cx));
    let mut count = 0;
    for (name, place) in heads {
        if !room.contains(&place.center()) {
            continue;
        }
        cx.update_window(window, |_, window, cx| {
            window.pointer_down(place.center(), MouseButton::Right, cx);
            window.pointer_up(place.center(), MouseButton::Right, cx);
        })
        .unwrap();
        read(cx);
        // A page in a panel has headings too, without such a menu.
        let Some((_, menu)) = with_role(Role::Menu, window, cx).into_iter().next() else {
            continue;
        };
        assert_inside(&format!("{at}: the menu of {name}"), menu, room);
        count += 1;
        press(window, "escape", cx);
        read(cx);
        assert_eq!(
            with_role(Role::Menu, window, cx),
            Vec::new(),
            "{at}: {name}"
        );
    }
    assert!(count >= 1, "{at}: no title has a menu");
}

/// Rests the pointer on each item of the open menu, and returns the menus that opened inside it.
fn open_inner_menus(window: AnyWindowHandle, cx: &mut TestAppContext) -> Found {
    let menus = with_role(Role::Menu, window, cx);
    let menu = menus.first().unwrap().1;
    let mut found = Vec::new();
    for (_, item) in with_role(Role::MenuItem, window, cx) {
        // The names in the row of menus are items as well.
        if !menu.contains(&item.center()) {
            continue;
        }
        point_at(item.center(), window, cx);
        read(cx);
        for inner in with_role(Role::Menu, window, cx) {
            if inner.1 != menu && !found.contains(&inner) {
                found.push(inner);
            }
        }
    }
    found
}

/// Returns the place of each box in the picture of the window.
fn boxes(window: AnyWindowHandle, cx: &mut TestAppContext) -> Vec<Bounds<Pixels>> {
    let boxes = look(window, cx, |window| {
        let scale = window.scale_factor();
        let quads = window.painted_quads().into_iter();
        let places = quads.map(|quad| quad.bounds.map(|it| px(it.as_f32() / scale)));
        places.collect()
    });
    boxes.unwrap()
}

fn point_at(at: Point<Pixels>, window: AnyWindowHandle, cx: &mut TestAppContext) {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.pointer_move(at, None, cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_secs(2));
    cx.run_until_parked();
}

/// Rests the pointer on each button, and says how many tips came.
pub(crate) fn show_each_tip(window: AnyWindowHandle, at: &str, cx: &mut TestAppContext) -> usize {
    let everywhere = whole(window, cx);
    show_each_tip_in(everywhere, window, at, cx)
}

/// Does the same for the buttons in one part of the window.
fn show_each_tip_in(
    part: Bounds<Pixels>,
    window: AnyWindowHandle,
    at: &str,
    cx: &mut TestAppContext,
) -> usize {
    let room = whole(window, cx);
    let mut count = 0;
    for (name, place) in with_role(Role::Button, window, cx) {
        if !room.contains(&place.center()) || !part.contains(&place.center()) {
            continue;
        }
        point_at(point(px(0.), room.size.height / 2.), window, cx);
        let before = boxes(window, cx);
        point_at(place.center(), window, cx);
        // A tip stands beside its button, and the button itself can get another colour.
        let near = place.dilate(px(1.));
        let tips = boxes(window, cx).into_iter().filter(|it| {
            let is_button = near.contains(&it.origin) && near.contains(&it.bottom_right());
            !is_button && !before.contains(it)
        });
        let tips: Vec<_> = tips.collect();
        count += usize::from(!tips.is_empty());
        for tip in tips {
            assert_inside(&format!("{at}: the tip of {name}"), tip, room);
        }
    }
    count
}

fn many_projects(desk: &Desk) {
    let folders = (0..12).map(|number| {
        let name = format!("game-with-a-rather-long-name-{number}");
        desk.game(&name, MAIN).unwrap()
    });
    remember(desk, &folders.collect::<Vec<_>>());
}

#[gpui_kit::test]
fn what_opens_over_the_start_screen_stays_in_the_window(cx: &mut TestAppContext) {
    let desk = new_desk();
    many_projects(&desk);
    start(&desk, cx);
    let window = wait_words("game-with-a-rather-long-name-3", cx);
    let (mut menus, mut tips) = (0, 0);
    in_each_size(&desk, window, cx, |at, cx| {
        menus += open_each_menu(window, at, Role::Button, |it| it.contains("game-with"), cx)[0];
        tips += show_each_tip(window, at, cx);
    });
    assert!(menus >= 3, "only {menus} menus opened");
    assert!(tips >= 9, "only {tips} tips came");
}

#[gpui_kit::test]
fn what_opens_over_a_project_stays_in_the_window(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folder = desk.game("herd", MAIN).unwrap();
    write(&folder.join("assets/island.bsn"), HUT).unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    click("trust", cx);
    wait_words("island.bsn", cx);
    // The page changes until the build is over, and then every box in it is new.
    let window = wait_work("The game is built", cx);
    let (mut menus, mut tips) = (0, 0);
    let has_menu = |name: &str| name == "Settings" || name == "Scene";
    let mut inside = 0;
    in_each_size(&desk, window, cx, |at, cx| {
        let [some, some_inside] = open_each_menu(window, at, Role::Button, has_menu, cx);
        menus += some;
        inside += some_inside;
        tips += show_each_tip(window, at, cx);
        #[cfg(target_os = "linux")]
        open_the_menu_of_each_head(window, at, cx);
        // The list with every command.
        press(window, PALETTE, cx);
        read(cx);
        let room = whole(window, cx);
        let dialog = with_role(Role::Dialog, window, cx);
        let rows = with_role(Role::ListBoxOption, window, cx);
        assert!(!dialog.is_empty() && !rows.is_empty(), "{at}: the palette");
        // The rows after the last one in sight are further down in the list.
        for (_, part) in dialog.into_iter().chain(rows.into_iter().take(1)) {
            assert_inside(&format!("{at}: the list with commands"), part, room);
        }
        press(window, "escape", cx);
        read(cx);
    });
    assert!(menus >= 4, "only {menus} menus opened");
    assert!(
        inside >= 9,
        "only {inside} menus opened inside the one of the cog"
    );
    assert!(tips >= 12, "only {tips} tips came");
}

/// The reason why a button is off is the longest tip.
#[gpui_kit::test]
fn what_opens_over_a_project_without_trust_stays_in_the_window(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folder = desk.game("herd", MAIN).unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    click("open-without-trust", cx);
    let window = wait_id("bar-run", cx);
    let (mut tips, mut in_dialogs) = (0, 0);
    in_each_size(&desk, window, cx, |at, cx| {
        tips += show_each_tip(window, at, cx);
        act(window, "layout::Save", cx);
        read(cx);
        let dialog = with_role(Role::Dialog, window, cx);
        let [(_, dialog)] = dialog.as_slice() else {
            panic!("{at}: {dialog:?}");
        };
        let at = format!("{at}, in a dialog");
        in_dialogs += show_each_tip_in(*dialog, window, &at, cx);
        press(window, "escape", cx);
        read(cx);
    });
    assert!(tips >= 12, "only {tips} tips came");
    assert!(in_dialogs >= 3, "only {in_dialogs} tips came in dialogs");
}

#[gpui_kit::test]
fn the_lists_of_the_settings_stay_in_the_window(cx: &mut TestAppContext) {
    let desk = new_desk();
    start(&desk, cx);
    let home = wait_id("home", cx);
    act(home, "wrensmith::EditorSettings", cx);
    let window = wait_id("text-size", cx);
    let mut lists = 0;
    let is_list = |name: &str| name.starts_with("Text size:") || name.starts_with("Language:");
    in_each_size(&desk, window, cx, |at, cx| {
        lists += open_each_menu(window, at, Role::Button, is_list, cx)[0];
    });
    assert!(lists >= 3, "only {lists} lists opened");
}

/// The row of menus at the top of a window, as it stands in the app.
struct AtTheTop(Entity<AppMenuBar>);

impl Render for AtTheTop {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let bar = div().w_full().h_10().child(self.0.clone());
        div().size_full().child(bar)
    }
}

/// macOS shows the menus of an app itself, so there the row stands in a window of the test.
fn window_with_the_row_of_menus(cx: &mut TestAppContext) -> AnyWindowHandle {
    if cfg!(target_os = "macos") {
        let window = cx.add_window(|window, cx| {
            let menus = AppMenuBar::new(cx);
            let row = cx.new(|_| AtTheTop(menus));
            Root::new(row, window, cx)
        });
        window.into()
    } else {
        wait_words("game-with-a-rather-long-name-3", cx)
    }
}

#[gpui_kit::test]
fn the_row_of_menus_stays_in_the_window(cx: &mut TestAppContext) {
    let desk = new_desk();
    many_projects(&desk);
    start(&desk, cx);
    wait_words("game-with-a-rather-long-name-3", cx);
    let window = window_with_the_row_of_menus(cx);
    let (mut menus, mut inside) = (0, 0);
    in_each_size(&desk, window, cx, |at, cx| {
        let [some, some_inside] = open_each_menu(window, at, Role::MenuItem, |_| true, cx);
        menus += some;
        inside += some_inside;
    });
    assert!(menus >= 12, "only {menus} menus opened");
    // The projects of before are a menu inside the File menu.
    assert!(inside >= 3, "only {inside} menus opened inside another one");
}

/// Large text made the last menu lie under the button that minimizes the window.
#[cfg(not(target_os = "macos"))]
#[gpui_kit::test]
fn no_menu_lies_under_the_window_buttons(cx: &mut TestAppContext) {
    let desk = new_desk();
    start(&desk, cx);
    let window = wait_words("Make your first game", cx);
    let tiling = gpui_kit::Tiling::default();
    cx.simulate_window_decorations_change(window, gpui_kit::Decorations::Client { tiling });
    size_text(200, &desk, window, cx);
    for width in [700., 760., 800., 840.] {
        cx.simulate_window_resize(window, size(px(width), px(500.)));
        cx.run_until_parked();
        let menus = look(window, cx, |window| window.find("app-menu-bar").bounds()).unwrap();
        let buttons = with_role(Role::Button, window, cx);
        let (_, button) = buttons.iter().find(|(name, _)| name == "Minimize").unwrap();
        assert!(
            menus.right() <= button.left(),
            "{width}: {menus:?} {button:?}"
        );
        assert!(menus.size.width > px(300.), "{width}: {menus:?}");
    }
}

/// The name of the project has the room that is left, and the menus never get less because of it.
#[cfg(not(target_os = "macos"))]
#[gpui_kit::test]
fn the_name_of_the_project_stands_between_the_menus_and_the_window_buttons(
    cx: &mut TestAppContext,
) {
    let desk = new_desk();
    let folder = desk.game("herd", MAIN).unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    click("open-without-trust", cx);
    let window = wait_id("bar-run", cx);
    let tiling = gpui_kit::Tiling::default();
    cx.simulate_window_decorations_change(window, gpui_kit::Decorations::Client { tiling });
    read(cx);
    in_each_size(&desk, window, cx, |at, cx| {
        let place = |id: &'static str, cx: &mut TestAppContext| {
            look(window, cx, move |window| window.find(id).bounds()).unwrap()
        };
        let (menus, name) = (place("app-menu-bar", cx), place("project-name", cx));
        let buttons = with_role(Role::Button, window, cx);
        let (_, button) = buttons.iter().find(|(name, _)| name == "Minimize").unwrap();
        assert!(
            menus.right() <= name.left() + px(0.5),
            "{at}: {menus:?} {name:?}"
        );
        assert!(
            name.right() <= button.left() + px(0.5),
            "{at}: {name:?} {button:?}"
        );
        // Only the largest text in the smallest window leaves the name no room.
        let is_gone = at.contains("200%");
        assert!(is_gone || name.size.width > px(100.), "{at}: {name:?}");
    });
    if cfg!(target_os = "linux") {
        cx.simulate_window_decorations_change(window, gpui_kit::Decorations::Server);
        read(cx);
        let labels = with_role(Role::Label, window, cx);
        assert!(labels.iter().all(|(name, _)| name != "herd"), "{labels:?}");
    }
}

#[cfg(not(target_os = "macos"))]
#[gpui_kit::test]
fn a_very_long_name_of_a_project_ends_before_the_window_buttons(cx: &mut TestAppContext) {
    let desk = new_desk();
    let long = "a-game-with-a-very-long-name-".repeat(6);
    let folder = desk.game(&long, MAIN).unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    click("open-without-trust", cx);
    let window = wait_id("bar-run", cx);
    let tiling = gpui_kit::Tiling::default();
    cx.simulate_window_decorations_change(window, gpui_kit::Decorations::Client { tiling });
    read(cx);
    in_each_size(&desk, window, cx, |at, cx| {
        let name = look(window, cx, |window| {
            let name = window.find("project-name");
            (name.bounds(), name.label().map(str::to_owned))
        });
        let (place, label) = name.unwrap();
        assert_eq!(
            label.as_deref(),
            Some(long.as_str()),
            "{at}: a screen reader gets all of it"
        );
        let buttons = with_role(Role::Button, window, cx);
        let (_, button) = buttons.iter().find(|(name, _)| name == "Minimize").unwrap();
        assert!(
            place.right() <= button.left() + px(0.5),
            "{at}: {place:?} {button:?}"
        );
        assert!(
            place.size.height <= button.size.height,
            "{at}: one line, {place:?}"
        );
    });
}

/// A click beside the items of a menu reaches nothing that is below it.
#[gpui_kit::test]
fn a_click_in_a_menu_stays_in_the_menu(cx: &mut TestAppContext) {
    let desk = new_desk();
    many_projects(&desk);
    start(&desk, cx);
    let window = wait_words("game-with-a-rather-long-name-3", cx);
    cx.simulate_window_resize(window, size(px(800.), px(500.)));
    read(cx);
    let before = words(window, cx);
    let buttons = with_role(Role::Button, window, cx);
    let button = buttons.iter().find(|(name, _)| name.contains("game-with"));
    let button = button.unwrap().1.center();
    click_at(window, button, cx);
    let menu = with_role(Role::Menu, window, cx)[0].1;
    let items = with_role(Role::MenuItem, window, cx);
    let mut between = 0;
    for row in 0..12_u8 {
        for column in 0..6_u8 {
            let across = menu.size.width * ((f32::from(column) + 0.5) / 6.);
            let down = menu.size.height * ((f32::from(row) + 0.5) / 12.);
            let at = menu.origin + point(across, down);
            if items.iter().any(|(_, place)| place.contains(&at)) {
                continue;
            }
            if with_role(Role::Menu, window, cx).is_empty() {
                click_at(window, button, cx);
            }
            click_at(window, at, cx);
            read(cx);
            between += 1;
            assert_eq!(
                cx.windows(),
                [window],
                "nothing opened after a click at {at:?}"
            );
        }
    }
    // The edge of a menu is thin, and a click there counts just as well.
    for at in [menu.origin, menu.bottom_right()].map(|it| {
        let middle = menu.center();
        point(
            it.x + (middle.x - it.x) * 0.02,
            it.y + (middle.y - it.y) * 0.02,
        )
    }) {
        if with_role(Role::Menu, window, cx).is_empty() {
            click_at(window, button, cx);
        }
        click_at(window, at, cx);
        read(cx);
        assert_eq!(
            cx.windows(),
            [window],
            "nothing opened after a click at {at:?}"
        );
    }
    assert!(between >= 6, "only {between} places between the items");
    while !with_role(Role::Menu, window, cx).is_empty() {
        press(window, "escape", cx);
        read(cx);
    }
    // The seconds of a test go faster than the check of the computer, which is in the list of work then.
    wait_so("the page as it was", cx, |cx| words(window, cx) == before);
    // Without the menu, a click at the same place opens a project.
    click_at(window, menu.center(), cx);
    wait_id("buttons", cx);
}
