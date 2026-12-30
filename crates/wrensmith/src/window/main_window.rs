// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::sync::Arc;

use gpui_kit::base::LogicalStyledExt;
use gpui_kit::component::menu::AppMenuBar;
use gpui_kit::component::{ActiveTheme, h_flex, v_flex};
use gpui_kit::{
    App, AppContext, Bounds, Context, Entity, FocusHandle, Image, InteractiveElement, IntoElement,
    OperatingSystem, ParentElement, Render, Styled, Subscription, Task, Window, WindowBounds,
    WindowOptions, img, px, size,
};

use crate::app::logo;
use crate::menus::{Menus, SYSTEM, WINDOW_CONTEXT};
use crate::theme::{self, TextSizes};
use crate::window::places::{self, Remembered, Which};
use crate::window::{closes_window, sizes_window};
use crate::{APP_NAME, StartError, messages, preferences, window};

/// The window that holds one project. It has its menus, and is empty below them for now.
#[derive(Debug)]
#[non_exhaustive]
pub struct MainWindow {
    /// The menus inside the window. macOS has them at the top of the screen.
    menu_bar: Option<MenuBar>,
    /// The menus act on what has the focus, so something always has it.
    focus: FocusHandle,
    /// Follows where the window goes, when the app keeps that.
    _place: Option<Entity<Remembered>>,
    _subscriptions: [Subscription; 5],
}

struct MenuBar {
    logo: Arc<Image>,
    menus: Entity<AppMenuBar>,
}

impl std::fmt::Debug for MenuBar {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MenuBar").finish_non_exhaustive()
    }
}

impl MainWindow {
    /// Opens a main window where it was the last time, or else in the middle of the screen.
    #[must_use = "the window opens later, and only the task knows whether it did"]
    pub fn open(cx: &mut App) -> Task<Result<(), StartError>> {
        let options = places::restore(Which::Main, Self::options(cx), cx);
        let opening =
            gpui_kit::open_window(options, cx, |window, cx| cx.new(|cx| Self::new(window, cx)));
        cx.spawn(async move |_| match opening.await {
            Ok(_) => Ok(()),
            Err(error) => Err(StartError(error.into())),
        })
    }

    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let keeps_focus = window::keep_focus(&focus, window, cx);
        let messages = messages::show_in(&focus, window, cx);
        Self {
            menu_bar: (SYSTEM != OperatingSystem::Mac).then(|| MenuBar {
                logo: logo::small(),
                menus: AppMenuBar::new(cx),
            }),
            focus,
            _place: Remembered::new(Which::Main, window, cx),
            _subscriptions: [
                keeps_focus,
                messages,
                theme::follow_system(window, cx),
                preferences::look_again_with(window, cx),
                cx.observe_global::<Menus>(|this, cx| {
                    if let Some(bar) = &this.menu_bar {
                        // The feature that adds the items is still busy with them.
                        let menus = bar.menus.clone();
                        cx.defer(move |cx| menus.update(cx, AppMenuBar::reload));
                    }
                }),
            ],
        }
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "the system places and limits windows in pixels"
    )]
    fn options(cx: &App) -> WindowOptions {
        let bounds = Bounds::centered(None, size(px(1440.), px(900.)), cx);
        let options = if SYSTEM == OperatingSystem::Mac {
            window::options(APP_NAME, cx)
        } else {
            window::options_with_title_bar(APP_NAME, cx)
        };
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(800.), px(500.))),
            ..options
        }
    }
}

impl Render for MainWindow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        sizes_window(closes_window(v_flex()))
            .key_context(WINDOW_CONTEXT)
            .track_focus(&self.focus)
            .size_full()
            .bg(cx.theme().tab_bar)
            .text_normal()
            .children(self.menu_bar.as_ref().map(|bar| {
                window::title_bar(cx).child(
                    h_flex()
                        .flex_row_dir(cx)
                        .h_full()
                        .gap_2()
                        .child(img(Arc::clone(&bar.logo)).size_5())
                        .child(bar.menus.clone()),
                )
            }))
    }
}
