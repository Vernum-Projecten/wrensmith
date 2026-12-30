// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::sync::Arc;

use gpui_kit::base::LogicalStyledExt;
use gpui_kit::component::menu::AppMenuBar;
use gpui_kit::component::{ActiveTheme, Theme, h_flex, v_flex};
use gpui_kit::{
    AnyView, App, AppContext, Bounds, Context, Entity, FocusHandle, Image, InteractiveElement,
    IntoElement, ParentElement, Render, Styled, Subscription, Task, Window, WindowBounds,
    WindowOptions, div, img, px, rems, size,
};

use wrensmith_project::layout::LayoutOwner;

use crate::app::logo;
use crate::bars::Bars;
use crate::layouts::{self, Known};
use crate::menus::{Menus, SYSTEM, WINDOW_CONTEXT};
use crate::palette::{self, OpenPalette};
use crate::panels::{self, PanelKind};
use crate::theme::{self, TextSizes, top_bar_height};
use crate::window::places::{self, Remembered, Which};
use crate::window::{closes_window, sizes_window};
use crate::workspace::start::{Reason, Start};
use crate::workspace::{self, Workspace};
use crate::{APP_NAME, StartError, messages, preferences, window};

/// The window that holds one project: the bars, and between them the panels.
#[derive(Debug)]
#[non_exhaustive]
pub struct MainWindow {
    /// The menus inside the window. macOS has them at the top of the screen.
    menu_bar: Option<MenuBar>,
    bars: Bars,
    body: Body,
    /// The menus act on what has the focus, so something always has it.
    focus: FocusHandle,
    /// Follows where the window goes, when the app keeps that.
    _place: Option<Entity<Remembered>>,
    _subscriptions: Vec<Subscription>,
}

/// What stands between the bars.
#[derive(Debug)]
enum Body {
    Panels(Entity<Workspace>),
    /// The app has no panels, so there is nothing to arrange.
    Start(AnyView),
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
        // TODO(#88): a window with a project has the layout of that project.
        Self::open_for(LayoutOwner::App, cx)
    }

    /// Opens a window with the panels of an owner where they were the last time.
    fn open_for(owner: LayoutOwner, cx: &mut App) -> Task<Result<(), StartError>> {
        let kinds = panels::kinds(cx);
        let reading = if kinds.is_empty() {
            Task::ready(None)
        } else {
            layouts::read(owner.clone(), cx)
        };
        cx.spawn(async move |cx| {
            // The first frame then has every panel in its place.
            let known = reading.await;
            let opening = cx.update(|cx| {
                let options = places::restore(Which::Main, Self::options(cx), cx);
                gpui_kit::open_window(options, cx, |window, cx| {
                    cx.new(|cx| Self::new(kinds, owner, known, window, cx))
                })
            });
            match opening.await {
                Ok(_) => Ok(()),
                Err(error) => Err(StartError(error.into())),
            }
        })
    }

    fn new(
        kinds: Vec<PanelKind>,
        owner: LayoutOwner,
        known: Known,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let body = if kinds.is_empty() {
            Body::Start(Start::build(Reason::NoProject, cx).view)
        } else {
            let start = Start::build(Reason::NoPanel, cx);
            Body::Panels(cx.new(|cx| Workspace::new(kinds, owner, known, start, window, cx)))
        };
        let workspace = match &body {
            Body::Panels(workspace) => Some(workspace),
            Body::Start(_) => None,
        };
        let bars = Bars::new(workspace, window, cx);
        // What a command can do depends on the panels.
        let follows = workspace.map(|workspace| cx.observe(workspace, |_, _, cx| cx.notify()));
        put_window_buttons(window, cx);
        let keeps_focus = window::keep_focus(&focus, window, cx);
        let messages = messages::show_in(&focus, window, cx);
        Self {
            menu_bar: window::has_menu_row(SYSTEM).then(|| MenuBar {
                logo: logo::small(),
                menus: AppMenuBar::new(cx),
            }),
            bars,
            body,
            focus,
            _place: Remembered::new(Which::Main, window, cx),
            _subscriptions: [
                cx.observe_global_in::<Theme>(window, |_, window, cx| {
                    put_window_buttons(window, cx);
                }),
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
            ]
            .into_iter()
            .chain(follows)
            .collect(),
        }
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "the system places and limits windows in pixels"
    )]
    fn options(cx: &App) -> WindowOptions {
        let bounds = Bounds::centered(None, size(px(1440.), px(900.)), cx);
        let options = window::options_with_title_bar(APP_NAME, cx);
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(800.), px(500.))),
            ..options
        }
    }
}

/// Puts the window buttons of macOS in the middle of our bar, which grows with the text.
#[cfg(target_os = "macos")]
#[expect(
    clippy::disallowed_methods,
    reason = "macOS draws the buttons in one size and places them in pixels"
)]
fn put_window_buttons(window: &mut Window, cx: &App) {
    const HEIGHT: f32 = 14.;
    let above = (top_bar_height(cx) - px(HEIGHT)) / 2.;
    window.set_traffic_light_position(gpui_kit::point(px(HEIGHT), above));
}

/// The bar holds the window buttons itself on the other systems.
#[cfg(not(target_os = "macos"))]
fn put_window_buttons(_: &mut Window, _: &App) {}

impl Render for MainWindow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let home = self.focus.clone();
        let window = sizes_window(closes_window(v_flex()))
            .key_context(WINDOW_CONTEXT)
            .track_focus(&self.focus)
            .size_full()
            .bg(cx.theme().tab_bar)
            .text_normal()
            // GPUI Kit lets go of what a person drags at the mouse only.
            .capture_key_down(|event, window, cx| {
                if event.keystroke.key == "escape" && cx.stop_active_drag(window) {
                    cx.stop_propagation();
                }
            })
            .on_action(move |_: &OpenPalette, window, cx| palette::open(&home, window, cx));
        let top = self.bars.top(cx);
        let window = match &self.menu_bar {
            Some(bar) => window
                .child(
                    window::title_bar(cx).child(
                        h_flex()
                            .flex_row_dir(cx)
                            .h_full()
                            .gap_2()
                            .child(img(Arc::clone(&bar.logo)).size_5())
                            .child(bar.menus.clone()),
                    ),
                )
                .child(
                    h_flex()
                        .flex_shrink_0()
                        .h(top_bar_height(cx))
                        .px_2()
                        .bg(cx.theme().title_bar)
                        .border_b_1()
                        .border_color(cx.theme().title_bar_border)
                        .child(top),
                ),
            // macOS has the window buttons in this bar, and a person moves the window with it.
            None => window.child(
                window::title_bar(cx)
                    .h(top_bar_height(cx))
                    .pe(rems(0.5), cx)
                    .child(top),
            ),
        };
        let (window, body) = match &self.body {
            Body::Panels(workspace) => {
                let window = workspace::handle(workspace, window, cx);
                (window, AnyView::from(workspace.clone()))
            }
            Body::Start(start) => (window, start.clone()),
        };
        window
            .child(div().flex_1().min_h_0().child(body))
            .children(self.bars.bottom(cx))
    }
}
