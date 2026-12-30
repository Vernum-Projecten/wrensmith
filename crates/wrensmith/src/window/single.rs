// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Windows beside the editor, of which there is one for the whole app.

use std::collections::HashMap;

use gpui_kit::component::WindowExt;
use gpui_kit::component::notification::Notification;
use gpui_kit::{
    AnyWindowHandle, App, AppContext, Context, Global, OperatingSystem, Render, Window, WindowId,
    WindowOptions,
};

use crate::language::Text;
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

/// Opens the window, or brings the open one to the front. When it does not open, another window
/// says so with the text `failed`.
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
    let opening = gpui_kit::open_window(options, cx, move |window, cx| {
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

/// Whether this window stands beside the editor. Alone it does not keep the app running.
pub(crate) fn is_one(window: WindowId, cx: &App) -> bool {
    let singles = cx.try_global::<Singles>();
    singles.is_some_and(|singles| {
        let mut all = singles.0.values();
        all.any(|shown| matches!(shown, Shown::Yes(one) if one.window_id() == window))
    })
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
        // The title bar that we draw on Windows has a button for it, which has to work.
        is_minimizable: windows,
        ..options
    }
}
