// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What every window of the app has in common, and the commands that act on a window.

use gpui_kit::component::{Theme, TitleBar};
use gpui_kit::{
    App, InteractiveElement, Subscription, TitlebarOptions, Window, WindowDecorations,
    WindowOptions, actions,
};

use crate::menus::{MenuName, Menus, Place};
use crate::{APP_ID, logo, texts};

actions!(
    wrensmith,
    [
        /// Closes the window in front.
        CloseWindow,
        /// Puts the window in the Dock or the taskbar.
        Minimise,
        /// Makes the window as large as is useful. macOS and Linux also put it back.
        Zoom,
        /// Fills the screen with the window, or puts it back.
        FullScreen,
    ]
);

pub(crate) fn add_items(menus: &mut Menus) {
    let close = Place(MenuName::File, 80, 10);
    menus.item_with_keys(close, texts::CLOSE_WINDOW, CloseWindow, "mod-w");

    let place = |order| Place(MenuName::Window, 10, order);
    if menus.is_mac() {
        menus.item_with_keys(place(10), texts::MINIMISE, Minimise, "mod-m");
    } else {
        menus.item(place(10), texts::MINIMISE, Minimise);
    }
    // Only macOS says Zoom.
    let zoom = if menus.is_mac() {
        texts::ZOOM
    } else {
        texts::MAXIMISE
    };
    menus.item(place(20), zoom, Zoom);
    let keys = if menus.is_mac() { "ctrl-mod-f" } else { "f11" };
    menus.item_with_keys(place(30), texts::FULL_SCREEN, FullScreen, keys);
}

/// Lets an element that has the focus close its window.
pub(crate) fn closes_window<E: InteractiveElement>(element: E) -> E {
    element.on_action(|_: &CloseWindow, window, _| window.remove_window())
}

/// Lets an element that has the focus change the size of its window.
pub(crate) fn sizes_window<E: InteractiveElement>(element: E) -> E {
    element
        .on_action(|_: &Minimise, window, _| window.minimize_window())
        .on_action(|_: &Zoom, window, _| window.zoom_window())
        .on_action(|_: &FullScreen, window, _| window.toggle_fullscreen())
}

/// Returns the options of a window with the title bar of its system.
///
/// Linux lets the app draw it, because GNOME draws none.
pub(crate) fn options(title: &'static str, cx: &App) -> WindowOptions {
    WindowOptions {
        app_id: Some(APP_ID.to_owned()),
        icon: logo::window_icon(cx),
        titlebar: Some(TitlebarOptions {
            title: Some(title.into()),
            ..TitlebarOptions::default()
        }),
        window_decorations: Some(WindowDecorations::Client),
        ..WindowOptions::default()
    }
}

/// Returns the options of a window that puts the menus in its title bar.
pub(crate) fn options_with_menu_bar(title: &'static str, cx: &App) -> WindowOptions {
    WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some(title.into()),
            ..TitleBar::title_bar_options()
        }),
        app_owns_titlebar_drag: true,
        ..options(title, cx)
    }
}

/// Keeps the colours light or dark, as the system has them.
pub(crate) fn follow_appearance(window: &mut Window, cx: &mut App) -> Subscription {
    Theme::sync_system_appearance(Some(window), cx);
    window.observe_window_appearance(|window, cx| Theme::sync_system_appearance(Some(window), cx))
}
