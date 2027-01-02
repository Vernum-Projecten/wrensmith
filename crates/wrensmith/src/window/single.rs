// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Windows beside the editor, of which there is one for the whole app.

use std::collections::HashMap;

use gpui_kit::assets::IconName;
use gpui_kit::component::WindowExt;
use gpui_kit::component::button::Button;
use gpui_kit::component::label::Label;
use gpui_kit::component::notification::Notification;
use gpui_kit::{
    AnyWindowHandle, App, AppContext, Bounds, Context, Global, IntoElement, OperatingSystem,
    ParentElement, Pixels, Render, Size, Styled, Window, WindowBounds, WindowId, WindowOptions,
    div, point,
};

use crate::language::Text;
use crate::menus::SYSTEM;
use crate::pieces::{Flat, WithIcon};
use crate::window::CloseWindow;
use crate::window::places::{self, Which};
use crate::{tasks, window};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) enum Single {
    About,
    Settings,
}

enum Shown {
    Opening,
    Yes(AnyWindowHandle),
}

/// Those that opened. One that closed can still be in it.
#[derive(Default)]
struct Singles(HashMap<Single, Shown>);

impl Global for Singles {}

/// Opens the window where it was, or brings the open one to the front. When it does not open, another
/// window says so with the text `failed`.
pub(crate) fn open<V: Render>(
    which: Single,
    options: WindowOptions,
    failed: Text,
    build: impl FnOnce(&mut Window, &mut Context<V>) -> V + 'static,
    cx: &mut App,
) {
    let singles = cx.default_global::<Singles>();
    match singles.0.insert(which, Shown::Opening) {
        Some(Shown::Opening) => return,
        Some(Shown::Yes(handle)) => {
            let front = handle.update(cx, |_, window, _| window.activate_window());
            if front.is_ok() {
                cx.global_mut::<Singles>()
                    .0
                    .insert(which, Shown::Yes(handle));
                return;
            }
        }
        None => {}
    }
    let place = match which {
        Single::About => Which::About,
        Single::Settings => Which::Settings,
    };
    let is_new = !places::is_known(&place, &options, cx);
    let room = if is_new {
        window::wanted_size(&options)
    } else {
        needs(which, &options)
    };
    let options = at_least(room, places::restore(&place, options, cx), cx);
    let opening = gpui_kit::open_window(options, cx, move |window, cx| {
        window.on_next_frame(move |window, cx| {
            if let Some(size) = window::make_room(room, window, cx) {
                places::grew(&place, size, cx);
            }
        });
        let shown = Shown::Yes(window.window_handle());
        cx.global_mut::<Singles>().0.insert(which, shown);
        cx.new(|cx| build(window, cx))
    });
    let task = cx.spawn(async move |cx| {
        if opening.await.is_err() {
            cx.update(|cx| {
                cx.global_mut::<Singles>().0.remove(&which);
                say(failed, cx);
            });
        }
    });
    tasks::keep(task, cx);
}

/// Returns the room for the contents of a window with the text size of now. One that was smaller opens with that
/// much.
pub(super) fn needs(which: Single, options: &WindowOptions) -> Size<Pixels> {
    match which {
        // All of its text stays in view.
        Single::About => window::wanted_size(options),
        // Its pages scroll, and no window opens smaller than its smallest size.
        Single::Settings => Size::default(),
    }
}

/// Gives the window at least this much room, and keeps it on its screen with the frame that it can get.
fn at_least(room: Size<Pixels>, options: WindowOptions, cx: &App) -> WindowOptions {
    let Some(place) = options.window_bounds else {
        return options;
    };
    let display = options.display_id.and_then(|id| cx.find_display(id));
    let Some(screen) = display.or_else(|| cx.primary_display()) else {
        return options;
    };
    let (old, screen) = (place.get_bounds(), screen.visible_bounds());
    let size = old.size.max(&room.min(&screen.size));
    let whole = old.size.max(&(room + window::largest_frame(SYSTEM, cx)));
    if whole == old.size {
        return options;
    }
    let last = screen.bottom_right() - point(whole.width, whole.height);
    let bounds = Bounds::new(old.origin.min(&last).max(&screen.origin), size);
    WindowOptions {
        window_bounds: Some(match place {
            WindowBounds::Windowed(_) => WindowBounds::Windowed(bounds),
            WindowBounds::Maximized(_) => WindowBounds::Maximized(bounds),
            WindowBounds::Fullscreen(_) => WindowBounds::Fullscreen(bounds),
        }),
        ..options
    }
}

/// Whether this window stands beside the editor. Alone it does not keep the app running.
pub(crate) fn is_one(window: WindowId, cx: &App) -> bool {
    let singles = cx.try_global::<Singles>();
    singles.is_some_and(|singles| {
        let mut all = singles.0.values();
        all.any(|shown| matches!(shown, Shown::Yes(one) if one.window_id() == window))
    })
}

/// Whether this window is that one.
pub(crate) fn is(which: Single, window: WindowId, cx: &App) -> bool {
    let shown = cx.try_global::<Singles>().and_then(|it| it.0.get(&which));
    matches!(shown, Some(Shown::Yes(one)) if one.window_id() == window)
}

fn say(failed: Text, cx: &mut App) {
    let place = cx
        .active_window()
        .or_else(|| cx.windows().into_iter().next());
    if let Some(place) = place {
        // NOTE: no specification governs this: our own design. A window that has just
        // closed has nobody left to tell.
        drop(place.update(cx, |_, window, cx| {
            window.push_notification(Notification::error(failed), cx);
        }));
    }
}

/// Returns what the options of such windows have in common.
pub(crate) fn options(title: Text, system: OperatingSystem, cx: &App) -> WindowOptions {
    let windows = system == OperatingSystem::Windows;
    let options = if windows {
        window::options_with_title_bar(title, cx)
    } else {
        window::options(title, cx)
    };
    WindowOptions {
        is_minimizable: false,
        ..options
    }
}

/// Returns the bar that we draw, with only the button that such a window needs.
pub(crate) fn title_bar(title: Text, is_narrow: bool, cx: &App) -> impl IntoElement + use<> {
    // Beside the button, large text can leave room for no letter at all.
    let title = (!is_narrow).then(|| Label::new(title).min_w_0().truncate());
    window::title_bar(cx)
        .window_controls(false)
        .child(div().flex_1().min_w_0().children(title))
        .child(
            Button::new("close-window")
                .flat(cx)
                .only_icon(IconName::WindowClose)
                // As the button of Windows itself. Escape closes too.
                .tab_stop(false)
                .accessibility_label(Text::new("menu.file.close_window"))
                .on_click(|_, window, cx| window.dispatch_action(Box::new(CloseWindow), cx)),
        )
}
