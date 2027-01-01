// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::menu::AppMenuBar;
use gpui_kit::component::{ActiveTheme, Theme, h_flex, v_flex};
use gpui_kit::{
    Action, AnyView, App, AppContext, Bounds, Context, Entity, FocusHandle, InteractiveElement,
    IntoElement, ParentElement, Pixels, Render, Role, SharedString, Size,
    StatefulInteractiveElement, Styled, Subscription, Task, Window, WindowBounds, WindowOptions,
    div, px, rems, size,
};

use wrensmith_project::ProjectRoot;
use wrensmith_project::layout::LayoutOwner;

use crate::app::logo::Logo;
use crate::bars::Bars;
use crate::home::{self, Home};
use crate::layouts::{self, Known};
use crate::menus::{Menus, SYSTEM, WINDOW_CONTEXT};
use crate::palette::{self, OpenPalette};
use crate::panels::{self, PanelKind};
use crate::process::again;
use crate::project::{self, Project};
use crate::projects::{self, Projects};
use crate::scenes::{add, commands};
use crate::theme::{self, TextSizes, top_bar_height};
use crate::window::places::{self, Remembered, Which};
use crate::window::{closes_window, sizes_window};
use crate::workspace::start::Start;
use crate::workspace::{self, Workspace};
use crate::{APP_NAME, StartError, computer, messages, preferences, tools, updates, window};

/// The window that holds one project, or the start screen: the bars, and what is between them.
#[derive(Debug)]
#[non_exhaustive]
pub struct MainWindow {
    /// The menus inside the window. macOS has them at the top of the screen.
    menu_bar: Option<MenuBar>,
    bars: Bars,
    body: Body,
    /// Nothing in the start screen.
    project: Option<Shown>,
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
    /// The start screen.
    Start(AnyView),
}

/// The project of a window. It lives as long as the window.
#[derive(Debug)]
struct Shown {
    project: Entity<Project>,
    title: SharedString,
    _changes: Vec<Subscription>,
}

impl Shown {
    fn new(project: Entity<Project>, window: &mut Window, cx: &mut Context<MainWindow>) -> Self {
        let root = project.read(cx).root().clone();
        let handle = window.window_handle();
        projects::the(cx).update(cx, |projects, _| projects.has_window(&root, handle));
        let mut this = Self {
            _changes: [
                cx.observe_in(&project, window, |this, _, window, cx| {
                    if let Some(shown) = &mut this.project {
                        shown.show_title(window, cx);
                    }
                    // What a command can do depends on the project.
                    cx.notify();
                }),
                cx.on_release(move |_, cx| {
                    projects::the(cx).update(cx, |projects, cx| projects.closed(&root, cx));
                }),
                computer::look_again_with(window, cx),
                project::look_again_with(&project, window, cx),
            ]
            .into_iter()
            .chain(commands::follow(&project, cx))
            .collect(),
            project,
            title: SharedString::default(),
        };
        this.show_title(window, cx);
        // The close button of the system does what the command does.
        window.on_window_should_close(cx, |window, cx| !project::closes(window, cx));
        this
    }

    fn show_title(&mut self, window: &mut Window, cx: &App) {
        let title = SharedString::from(format!("{} - {APP_NAME}", self.project.read(cx).name()));
        if self.title != title {
            window.set_window_title(&title);
            self.title = title;
        }
    }
}

/// Returns the open project of a folder, or remembers a new one.
fn of(root: &ProjectRoot, cx: &mut App) -> Entity<Project> {
    let make = |cx: &mut Context<Projects>| cx.new(|cx| Project::new(root.clone(), cx));
    projects::the(cx).update(cx, |projects, cx| projects.project(root, make, cx))
}

struct MenuBar {
    logo: Logo,
    menus: Entity<AppMenuBar>,
    /// Is around the menus.
    focus: FocusHandle,
    /// The menus of the app changed since the bar took them.
    is_old: bool,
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
        home::begins(cx);
        let opening = Self::open_for(LayoutOwner::App, cx);
        cx.spawn(async move |cx| {
            let opened = opening.await;
            cx.update(|cx| {
                home::is_there(opened.is_ok(), cx);
                // Nothing of this holds up the window.
                tools::open(cx);
                updates::open(cx);
                if opened.is_ok() {
                    again::open(cx);
                }
            });
            opened
        })
    }

    /// Opens the start screen, or the window of a project with its panels where they were the
    /// last time.
    #[must_use = "the window opens later, and only the task knows whether it did"]
    pub fn open_for(owner: LayoutOwner, cx: &mut App) -> Task<Result<(), StartError>> {
        // The start screen belongs to no project, and every panel does.
        let (project, kinds) = match &owner {
            LayoutOwner::Project(root) => (Some(of(root, cx)), panels::kinds(cx)),
            LayoutOwner::App => (None, Vec::new()),
        };
        let which = match &owner {
            LayoutOwner::Project(root) => Which::Project(root.clone()),
            LayoutOwner::App => Which::Main,
        };
        let reading = if kinds.is_empty() {
            Task::ready(None)
        } else {
            layouts::read(owner.clone(), cx)
        };
        cx.spawn(async move |cx| {
            // The first frame then has every panel in its place.
            let known = reading.await;
            let opening = cx.update(|cx| {
                let options = places::restore(&which, Self::options(cx), cx);
                gpui_kit::open_window(options, cx, |window, cx| {
                    cx.new(|cx| {
                        let place = Remembered::new(which, window, cx);
                        Self::new(kinds, owner, known, (project, place), window, cx)
                    })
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
        (project, place): (Option<Entity<Project>>, Option<Entity<Remembered>>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        // The panels find their project through the window.
        let project = project.map(|project| Shown::new(project, window, cx));
        let body = if project.is_some() {
            let start = Start::build(cx);
            Body::Panels(cx.new(|cx| Workspace::new(kinds, owner, known, start, window, cx)))
        } else {
            Body::Start(Home::build(window, cx).view)
        };
        let workspace = match &body {
            Body::Panels(workspace) => Some(workspace),
            Body::Start(_) => None,
        };
        let bars = Bars::new(workspace, project.is_some(), window, cx);
        // What a command can do depends on the panels.
        let follows = workspace.map(|workspace| cx.observe(workspace, |_, _, cx| cx.notify()));
        put_window_buttons(window, cx);
        let keeps_focus = window::keep_focus(&focus, window, cx);
        let messages = messages::show_in(&focus, window, cx);
        let menus_focus = cx.focus_handle();
        Self {
            menu_bar: window::has_menu_row(cx).then(|| MenuBar {
                logo: Logo::small(),
                menus: AppMenuBar::new(cx),
                focus: menus_focus.clone(),
                is_old: false,
            }),
            bars,
            body,
            project,
            focus,
            _place: place,
            _subscriptions: [
                cx.observe_global_in::<Theme>(window, |_, window, cx| {
                    put_window_buttons(window, cx);
                }),
                keeps_focus,
                messages,
                theme::follow_system(window, cx),
                preferences::look_again_with(window, cx),
                cx.observe_global_in::<Menus>(window, |this, window, cx| {
                    if let Some(bar) = &mut this.menu_bar {
                        bar.is_old = true;
                        // The feature that adds the items is still busy with them.
                        cx.defer_in(window, Self::renew_menus);
                    }
                }),
                cx.on_focus_out(&menus_focus, window, |this, _, window, cx| {
                    this.renew_menus(window, cx);
                }),
            ]
            .into_iter()
            .chain(follows)
            .collect(),
        }
    }

    /// Gives the bar the menus as they are now, once nobody is in it with the keyboard.
    ///
    /// NOTE: gpui-component 1.2.0, `AppMenuBar::reload`: it makes every item again, and the focus is lost with them.
    /// So it waits for an open menu and the F10 key, and this waits for the Tab key.
    fn renew_menus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(bar) = &mut self.menu_bar
            && bar.is_old
            && !bar.focus.contains_focused(window, cx)
        {
            bar.is_old = false;
            bar.menus.update(cx, AppMenuBar::reload);
        }
    }

    /// Returns the smallest size that a main window can have on this system.
    #[expect(
        clippy::disallowed_methods,
        reason = "the system limits windows in pixels"
    )]
    #[must_use]
    pub fn smallest_size() -> Size<Pixels> {
        window::smallest(SYSTEM, size(px(800.), px(500.)))
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "the system places windows in pixels"
    )]
    fn options(cx: &App) -> WindowOptions {
        let bounds = Bounds::centered(None, size(px(1440.), px(900.)), cx);
        let options = window::options_with_title_bar(APP_NAME, cx);
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(Self::smallest_size()),
            ..options
        }
    }
}

/// Draws the name of the project in the room that the menus leave, and nothing when they leave none.
fn project_name(name: SharedString, cx: &App) -> impl IntoElement + use<> {
    div()
        .id("project-name")
        .test_support()
        .role(Role::Label)
        .aria_label(name.clone())
        .flex_1()
        .min_w_0()
        .text_center()
        .truncate()
        .text_color(cx.theme().muted_foreground)
        .child(name)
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
    fn render(&mut self, in_window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let home = self.focus.clone();
        let project = self.project.as_ref().map(|shown| shown.project.clone());
        let workspace = match &self.body {
            Body::Panels(workspace) => Some(workspace.clone()),
            Body::Start(_) => None,
        };
        let why_not = move |action: &dyn Action, cx: &App| {
            let of_project = project.as_ref().and_then(|it| {
                let why = it.read(cx).why_not(action);
                why.or_else(|| commands::why_not(action, it, cx))
                    .or_else(|| add::why_not(action, it, cx))
            });
            of_project.or_else(|| workspace.as_ref()?.read(cx).why_not(action, cx))
        };
        let window = sizes_window(closes_window(v_flex()))
            .key_context(WINDOW_CONTEXT)
            .track_focus(&self.focus)
            .size_full()
            .bg(cx.theme().tab_bar)
            .text_normal()
            .child(window::questions::guard(in_window, cx))
            // GPUI Kit lets go of what a person drags at the mouse only.
            .capture_key_down(|event, window, cx| {
                if event.keystroke.key == "escape" && cx.stop_active_drag(window) {
                    cx.stop_propagation();
                }
            })
            .on_action(move |_: &OpenPalette, window, cx| {
                palette::open(&home, why_not.clone(), window, cx);
            });
        let top = self.bars.top(cx);
        // A bar of the system has the name already.
        let shown = self.project.as_ref();
        let shown = shown.filter(|_| window::draws_title_bar(SYSTEM, in_window));
        let name = shown.map(|shown| project_name(shown.project.read(cx).name().clone(), cx));
        let window = match &self.menu_bar {
            Some(bar) => window
                .child(
                    window::title_bar(cx)
                        .child(
                            h_flex()
                                .flex_row_dir(cx)
                                .h_full()
                                // Menus that do not fit scroll, and never lie under the window buttons.
                                .min_w_0()
                                .gap_2()
                                .child(bar.logo.show(rems(1.25)).flex_shrink_0())
                                .child(
                                    div()
                                        .track_focus(&bar.focus)
                                        .h_full()
                                        .min_w_0()
                                        .child(bar.menus.clone()),
                                ),
                        )
                        .children(name),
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
                    // The window buttons stay at the left in every direction of reading.
                    .pr(rems(0.5))
                    .child(top),
            ),
        };
        let (window, body) = match &self.body {
            Body::Panels(workspace) => {
                let window = workspace::handle(workspace, window, cx);
                (window, AnyView::from(workspace.clone()))
            }
            Body::Start(page) => (window, page.clone()),
        };
        let window = match &self.project {
            Some(shown) => {
                let window = project::handle(window, &shown.project, cx);
                let window = commands::handle(window, &shown.project, cx);
                add::handle(window, &shown.project, cx)
            }
            None => window,
        };
        window
            .child(div().flex_1().min_h_0().child(body))
            .children(self.bars.bottom(cx))
    }
}
