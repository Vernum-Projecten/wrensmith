// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use gpui_kit::component::ActiveTheme;
use gpui_kit::{
    App, AppContext, Bounds, Context, IntoElement, Render, Styled, Task, TitlebarOptions, Window,
    WindowBounds, WindowOptions, div, px, size,
};

use crate::{APP_ID, StartError};

/// The window that holds one project. It is empty for now.
#[derive(Debug, Default)]
#[non_exhaustive]
pub struct MainWindow;

impl MainWindow {
    /// Opens a main window in the middle of the screen.
    #[must_use = "the window opens later, and only the task knows whether it did"]
    pub fn open(cx: &mut App) -> Task<Result<(), StartError>> {
        let options = Self::options(cx);
        let opening = gpui_kit::open_window(options, cx, |_, cx| cx.new(|_| Self));
        cx.spawn(async move |_| match opening.await {
            Ok(_) => Ok(()),
            Err(error) => Err(StartError(error.into())),
        })
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "the system places and limits windows in pixels"
    )]
    fn options(cx: &App) -> WindowOptions {
        let bounds = Bounds::centered(None, size(px(1440.), px(900.)), cx);
        WindowOptions {
            app_id: Some(APP_ID.to_owned()),
            titlebar: Some(TitlebarOptions {
                title: Some("Wrensmith".into()),
                ..TitlebarOptions::default()
            }),
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(800.), px(500.))),
            ..WindowOptions::default()
        }
    }
}

impl Render for MainWindow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().bg(cx.theme().background)
    }
}
