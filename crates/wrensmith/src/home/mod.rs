// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The start screen: the projects of the person, a new project, and the check of the computer.
//!
//! It is one window. It closes when a project opens, and comes back with a command or when the
//! window of the last project closes. Closing it then ends the app.
//!
//! - `view`: the bar at the side, and the page beside it
//! - `list`: the page with the projects
//! - `new_project`: the page that makes one

mod list;
mod new_project;
mod view;

use gpui_kit::{AnyWindowHandle, App, Global, WeakEntity, Window, actions};

use crate::language::Text;
use crate::menus::{MenuName, Menus, Place};
use crate::{MainWindow, tasks};

pub(crate) use view::Home;

actions!(
    wrensmith,
    [
        /// Shows the projects of the person.
        ShowProjects,
        /// Shows the page that makes a new project.
        NewProject,
    ]
);

/// A page of the start screen.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Page {
    #[default]
    Projects,
    New,
    Computer,
}

type Then = Box<dyn FnOnce(&mut App)>;

/// Where the start screen is.
#[derive(Default)]
struct TheHome {
    page: Page,
    window: Option<(AnyWindowHandle, WeakEntity<Home>)>,
    is_opening: bool,
    /// What waits for the window.
    then: Vec<Then>,
}

impl Global for TheHome {}

pub(crate) fn add_items(menus: &mut Menus) {
    menus.item_with_keys(
        Place(MenuName::File, 10, 10),
        Text::new("menu.file.new_project"),
        NewProject,
        "mod-shift-n",
    );
    new_project::add_items(menus);
}

pub(crate) fn connect(cx: &mut App) {
    cx.on_action(|_: &ShowProjects, cx| show(Page::Projects, cx));
    cx.on_action(|_: &NewProject, cx| show(Page::New, cx));
}

/// Returns the window with the start screen, when it is open.
pub(crate) fn window(cx: &App) -> Option<AnyWindowHandle> {
    let (window, _) = cx.try_global::<TheHome>()?.window.as_ref()?;
    cx.windows()
        .iter()
        .any(|open| open.window_id() == window.window_id())
        .then_some(*window)
}

/// Shows a page of the start screen, and opens its window when there is none.
pub(crate) fn show(page: Page, cx: &mut App) {
    show_then(page, |_| {}, cx);
}

/// Does the same, and runs something when the window is there.
pub(crate) fn show_then(page: Page, then: impl FnOnce(&mut App) + 'static, cx: &mut App) {
    // The window can be busy with the click that asks for this.
    cx.defer(move |cx| {
        let open = window(cx);
        let home = cx.default_global::<TheHome>();
        home.page = page;
        if let Some(window) = open {
            let view = home.window.as_ref().and_then(|(_, view)| view.upgrade());
            cx.activate(true);
            // NOTE: no specification governs this: our own design. A window that closes at this
            // moment cannot show a page.
            drop(window.update(cx, |_, window, cx| {
                window.activate_window();
                if let Some(view) = view {
                    view.update(cx, |view, cx| view.show(page, window, cx));
                }
            }));
            return then(cx);
        }
        home.then.push(Box::new(then));
        if home.is_opening {
            return;
        }
        let opening = MainWindow::open(cx);
        let task = cx.spawn(async move |_| {
            if let Err(error) = opening.await {
                tracing::error!(%error, "the start screen did not open");
            }
        });
        tasks::keep(task, cx);
    });
}

/// Notes that the window is on its way, so that nobody asks for a second one.
pub(crate) fn begins(cx: &mut App) {
    cx.default_global::<TheHome>().is_opening = true;
}

/// Does what waited for the window. Without one it does not happen, so a person keeps the
/// project that they wanted to close.
pub(crate) fn is_there(did_open: bool, cx: &mut App) {
    let home = cx.default_global::<TheHome>();
    home.is_opening = false;
    let then = std::mem::take(&mut home.then);
    if did_open {
        for then in then {
            then(cx);
        }
    }
}

/// Closes the start screen, because a project has its own window now.
pub(crate) fn close(cx: &mut App) {
    if let Some(window) = window(cx) {
        cx.defer(move |cx| drop(window.update(cx, |_, window, _| window.remove_window())));
        return;
    }
    let home = cx.default_global::<TheHome>();
    if home.is_opening {
        home.then.push(Box::new(close));
    }
}

/// Remembers the window that has the start screen, and returns the page that it begins with.
fn opened(view: WeakEntity<Home>, window: &Window, cx: &mut App) -> Page {
    let home = cx.default_global::<TheHome>();
    home.window = Some((window.window_handle(), view));
    std::mem::take(&mut home.page)
}
