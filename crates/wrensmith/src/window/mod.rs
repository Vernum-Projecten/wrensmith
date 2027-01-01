// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What every window of the app has in common, and the commands that act on a window.

pub(crate) mod chooser;
mod main_window;
mod menu_row;
pub(crate) mod places;
pub(crate) mod questions;
pub(crate) mod reading;
pub(crate) mod single;

use gpui_kit::component::{ActiveTheme, TitleBar, window_paddings};
use gpui_kit::{
    App, Context, Decorations, FocusHandle, InteractiveElement, OperatingSystem, Pixels,
    SharedString, Size, Styled, Subscription, TitlebarOptions, Window, WindowBounds,
    WindowDecorations, WindowOptions, actions, px, size,
};

use crate::APP_ID;
use crate::app::logo;
use crate::language::{LanguageChanged, Text};
use crate::menus::{MenuName, Menus, Place, SYSTEM};
use crate::project;
use crate::theme::title_bar_height;

pub use main_window::MainWindow;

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

/// Connects what every window needs.
pub(crate) fn connect(cx: &mut App) {
    questions::connect(cx);
}

pub(crate) fn add_items(menus: &mut Menus) {
    let close = Place(MenuName::File, 80, 10);
    menus.item_with_keys(
        close,
        Text::new("menu.file.close_window"),
        CloseWindow,
        "mod-w",
    );

    let place = |order| Place(MenuName::Window, 10, order);
    if menus.is_mac() {
        menus.item_with_keys(
            place(10),
            Text::new("menu.window.minimise"),
            Minimise,
            "mod-m",
        );
    } else {
        menus.item(place(10), Text::new("menu.window.minimise"), Minimise);
    }
    // Only macOS says Zoom.
    let zoom = if menus.is_mac() {
        Text::new("menu.window.zoom")
    } else {
        Text::new("menu.window.maximise")
    };
    menus.item(place(20), zoom, Zoom);
    let keys = if menus.is_mac() { "ctrl-mod-f" } else { "f11" };
    menus.item_with_keys(
        place(30),
        Text::new("menu.window.full_screen"),
        FullScreen,
        keys,
    );
}

/// Lets an element that has the focus close its window.
pub(crate) fn closes_window<E: InteractiveElement>(element: E) -> E {
    element.on_action(|_: &CloseWindow, window, cx| {
        if !project::closes(window, cx) {
            window.remove_window();
        }
    })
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
pub(crate) fn options(title: impl Into<SharedString>, cx: &App) -> WindowOptions {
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

/// Returns the options of a window that draws its own title bar.
pub(crate) fn options_with_title_bar(title: impl Into<SharedString>, cx: &App) -> WindowOptions {
    let title = title.into();
    WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some(title.clone()),
            ..TitleBar::title_bar_options()
        }),
        app_owns_titlebar_drag: true,
        ..options(title, cx)
    }
}

/// Whether the main window has its menus in a row of its own. macOS has them at the top of
/// the screen.
///
/// A test on a Mac sees the row too, when it puts empty [`Menus`] of another system there before the app starts.
pub(crate) fn has_menu_row(cx: &App) -> bool {
    !cx.try_global::<Menus>()
        .map_or(SYSTEM == OperatingSystem::Mac, Menus::is_mac)
}

/// Returns the title bar that we draw, in the colour of the designs.
///
/// GPUI Kit gives it one height for every text size, and the menus in it grow with the text.
pub(crate) fn title_bar(cx: &App) -> TitleBar {
    TitleBar::new()
        .h(title_bar_height(cx))
        .bg(cx.theme().title_bar)
}

/// Whether a window without menus still draws its title bar itself.
///
/// Windows colours its own title bars as the whole system, also when the person chose the
/// other brightness for the app. Linux leaves the title bar to most windows.
pub(crate) fn draws_title_bar(system: OperatingSystem, window: &Window) -> bool {
    system == OperatingSystem::Windows
        || matches!(window.window_decorations(), Decorations::Client { .. })
}

/// The shadow on each side of a window on Linux, which is a part of the window.
// NOTE: `SHADOW_SIZE` in `window_border.rs` of gpui-component 1.2.0, which is private.
const SHADOW: f32 = 20.;

/// Returns the smallest size of a window that has this much room inside its frame.
///
/// Who draws the frame is known only when the window is there. So on Linux a window without our frame stays a
/// little larger than it could be.
#[expect(
    clippy::disallowed_methods,
    reason = "the system limits windows in pixels"
)]
pub(crate) fn smallest(system: OperatingSystem, room: Size<Pixels>) -> Size<Pixels> {
    if system == OperatingSystem::Linux {
        room.map(|side| side + px(2. * SHADOW))
    } else {
        room
    }
}

/// Returns what the frame of a window takes at most, before anybody knows who draws it.
#[expect(
    clippy::disallowed_methods,
    reason = "the system places windows in pixels"
)]
fn largest_frame(system: OperatingSystem, cx: &App) -> Size<Pixels> {
    if system == OperatingSystem::Linux {
        size(px(2. * SHADOW), px(2. * SHADOW) + title_bar_height(cx))
    } else {
        Size::default()
    }
}

/// Returns the size that the options ask for.
pub(crate) fn wanted_size(options: &WindowOptions) -> Size<Pixels> {
    let bounds = options.window_bounds.map(|it| it.get_bounds());
    bounds.unwrap_or_default().size
}

/// Makes a window larger when it has less than this room inside the frame that we draw on Linux, and returns
/// the size that it asked for.
///
/// Wayland says who draws the frame only after the first picture, so call it then.
pub(crate) fn make_room(room: Size<Pixels>, window: &mut Window, cx: &App) -> Option<Size<Pixels>> {
    let (Decorations::Client { tiling }, WindowBounds::Windowed(bounds)) =
        (window.window_decorations(), window.window_bounds())
    else {
        return None;
    };
    // The system chose the size of a window that stands against an edge.
    if tiling.is_tiled() {
        return None;
    }
    let shadow = window_paddings(window);
    let frame = size(
        shadow.left + shadow.right,
        shadow.top + shadow.bottom + title_bar_height(cx),
    );
    let wanted = room + frame;
    let screen = window.display(cx).map(|it| it.bounds().size);
    let wanted = screen.map_or(wanted, |screen| wanted.min(&screen));
    let wanted = wanted.max(&bounds.size);
    if wanted == bounds.size {
        return None;
    }
    window.resize(wanted);
    Some(wanted)
}

/// Keeps the title of the window in the language of the app.
pub(crate) fn follow_language(title: Text, window: &mut Window, cx: &mut App) -> Subscription {
    // The language can change between asking for the window and its opening.
    window.set_window_title(&SharedString::from(title));
    window.observe_global::<LanguageChanged>(cx, move |window, _| {
        window.set_window_title(&SharedString::from(title));
    })
}

/// Gives the focus back when the part that had it disappears.
///
/// Without this, the shortcuts and the menus of the window stop working at that moment. The
/// focus goes to the nearest part around it that is still there, or else to `home`.
pub(crate) fn keep_focus<V: 'static>(
    home: &FocusHandle,
    window: &mut Window,
    cx: &mut Context<V>,
) -> Subscription {
    let home = home.clone();
    cx.on_focus_lost(window, move |_, window, cx| {
        let target = window.focus_lost_restore_target(cx);
        target.unwrap_or_else(|| home.clone()).focus(window, cx);
    })
}

#[cfg(test)]
mod tests {
    #[cfg(target_os = "linux")]
    #[gpui_kit::test]
    #[expect(clippy::disallowed_methods, reason = "GPUI Kit has it in pixels")]
    fn the_shadow_of_gpui_kit_is_as_large_as_we_say(cx: &mut TestAppContext) {
        let window = cx.add_window(|_, _| gpui_kit::Empty);
        let tiling = gpui_kit::Tiling::default();
        let decorations = gpui_kit::Decorations::Client { tiling };
        cx.simulate_window_decorations_change(window.into(), decorations);
        let shadow = window.update(cx, |_, window, _| super::window_paddings(window));
        assert_eq!(
            shadow.unwrap(),
            gpui_kit::Edges::all(gpui_kit::px(super::SHADOW))
        );
    }

    use gpui_kit::{
        AppContext, Context, FocusHandle, InteractiveElement, IntoElement, ParentElement, Render,
        Subscription, TestAppContext, Window, WindowOptions, div,
    };

    use super::keep_focus;

    struct Panels {
        home: FocusHandle,
        panel: Option<FocusHandle>,
        _keeps_focus: Subscription,
    }

    impl Render for Panels {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let panel = self.panel.iter().map(|panel| div().track_focus(panel));
            div().track_focus(&self.home).children(panel)
        }
    }

    #[gpui_kit::test]
    async fn the_focus_comes_back_when_its_panel_disappears(cx: &mut TestAppContext) {
        cx.update(crate::start);
        let opening = cx.update(|cx| {
            gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
                cx.new(|cx| {
                    let (home, panel) = (cx.focus_handle(), cx.focus_handle());
                    panel.focus(window, cx);
                    Panels {
                        _keeps_focus: keep_focus(&home, window, cx),
                        home,
                        panel: Some(panel),
                    }
                })
            })
        });
        let (window, panels) = opening.await.unwrap();
        cx.run_until_parked();
        panels.update(cx, |panels, cx| {
            panels.panel = None;
            cx.notify();
        });
        cx.run_until_parked();
        let home = panels.read_with(cx, |panels, _| panels.home.clone());
        let focused = cx.update_window(window, |_, window, _| home.is_focused(window));
        assert!(focused.unwrap());
    }
}
