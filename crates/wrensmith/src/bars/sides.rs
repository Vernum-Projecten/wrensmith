// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The bars at the left and the right of the panels (ADR 0057).
//!
//! The left one has the places for each kind of work, and below them the panels of the bottom. The
//! right one has the panels of the right side. They stand outside the dock, so no layout moves them.
//! `Sidebar` of GPUI Kit 1.2.0 folds to 48 pixels at every text size, so these are its buttons in its
//! `Toolbar`.

use gpui_kit::assets::IconName;
use gpui_kit::base::{LogicalStyledExt, TestSupportExt, Toolbar};
use gpui_kit::component::button::Button;
use gpui_kit::component::menu::ShowContextMenu;
use gpui_kit::component::native_menu::NativeMenu;
use gpui_kit::component::separator::Separator;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme, Icon, Selectable, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, App, Axis, Context, Div, Entity, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Pixels, Point, Render, Role, SharedString, Size, StatefulInteractiveElement,
    Styled, Subscription, Window, actions, deferred, div, rems,
};

use crate::language::Text;
use crate::menus::{self, Menus, Place, State};
use crate::panels::Side;
use crate::pieces::{Flat, WithTip};
use crate::preferences::{self, Edit};
use crate::projects;
use crate::scenes::open::OpenScenes;
use crate::theme::{TextSizes, has_chosen_colours, scaled};
use crate::workspace::Workspace;

actions!(
    bars,
    [
        /// Shows the names below the icons of the bars at the sides, or hides them.
        ShowNames,
    ]
);

/// The width of a bar in pixels at a text size of 100%, without and with names.
const WIDTHS: [f32; 2] = [48., 72.];
/// The width and the height of a button in pixels at a text size of 100%.
const BUTTON: [f32; 2] = [40., 36.];
/// The same with its name below the icon.
const BUTTON_WITH_NAME: [f32; 2] = [64., 46.];
const ICON: f32 = 20.;
/// The dot of unsaved work with the ring around it, and that ring.
const DOT: [f32; 2] = [10., 1.5];

/// Shows the names, or hides them.
pub(crate) fn turn_names(cx: &mut App) {
    let shows = preferences::current(cx).shows_bar_names();
    preferences::change(Edit::BarNames(!shows), cx);
}

/// Opens the menu of a bar: that of the system on macOS and Windows.
fn open_menu(at: Point<Pixels>, window: &mut Window, cx: &mut App) {
    // The menu gets the focus on Linux, so the press on the bar may not take it back.
    if cfg!(target_os = "linux") {
        window.prevent_default();
    }
    let shows = preferences::current(cx).shows_bar_names();
    let text = Text::new("menu.view.show_names");
    NativeMenu::new()
        .menu_with_check(text, shows, Box::new(ShowNames))
        .show(at, window, cx);
}

pub(crate) fn add_items(menus: &mut Menus, place: Place) {
    menus.item(place, Text::new("menu.view.show_names"), ShowNames);
}

/// Shows in the View menu whether the names are there.
pub(crate) fn mark(shows_names: bool, cx: &mut App) {
    if cx.has_global::<Menus>() {
        let state = State {
            checked: shows_names,
            off: None,
        };
        menus::mark(vec![(Box::new(ShowNames), state)], cx);
    }
}

/// Returns the width of one bar. Only the person changes it.
pub(crate) fn width(cx: &App) -> Pixels {
    let [icons, names] = WIDTHS;
    let shows_names = preferences::current(cx).shows_bar_names();
    scaled(if shows_names { names } else { icons }, cx)
}

/// A window with less than this has no room for the bars, in pixels at a text size of 100%.
const LEAST_WIDTH: f32 = 480.;
/// What a bar has above and below its buttons, with the line between two groups.
const AROUND: f32 = 24.;
/// Between two buttons.
const GAP: f32 = 4.;

/// Whether both bars fit beside the panels. `count` is how many buttons the longer one has.
pub(crate) fn fit(room: Size<Pixels>, count: usize, cx: &App) -> bool {
    let shows_names = preferences::current(cx).shows_bar_names();
    let [_, button] = if shows_names {
        BUTTON_WITH_NAME
    } else {
        BUTTON
    };
    let column = (0..count).fold(AROUND, |height, _| height + button + GAP);
    room.width >= scaled(LEAST_WIDTH, cx) && room.height >= scaled(column, cx)
}

/// Returns what a screen reader says about a place.
pub(super) fn words(name: &SharedString, is_unsaved: bool) -> SharedString {
    if is_unsaved {
        Text::new("places.unsaved").with(&[("name", name)])
    } else {
        name.clone()
    }
}

/// Draws the dot of unsaved work, so many pixels from the top and the end of what it stands on.
pub(super) fn dot(from: [f32; 2], cx: &App) -> Div {
    let [size, ring] = DOT.map(|length| scaled(length, cx));
    let [top, end] = from.map(|length| scaled(length, cx) - ring);
    div()
        .absolute()
        .top(top)
        .inset_e(end, cx)
        .size(size)
        .rounded_full()
        .border(ring)
        .border_color(cx.theme().sidebar)
        .bg(cx.theme().foreground)
}

/// One button of a bar.
struct Item {
    /// Never changes, and is the permanent name of a panel.
    id: SharedString,
    name: SharedString,
    icon: IconName,
    /// The chosen place, or a panel that is open.
    is_open: bool,
    /// The person works there now.
    has_work: bool,
    is_unsaved: bool,
}

/// The bar at one side of a window.
pub(crate) struct SideBar {
    workspace: Entity<Workspace>,
    side: Side,
    /// The scenes of the window, for the dot of unsaved work.
    scenes: Option<Entity<OpenScenes>>,
    _changes: Option<Subscription>,
}

impl SideBar {
    pub(crate) fn new(
        workspace: Entity<Workspace>,
        side: Side,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let project = projects::of_window(window, cx).filter(|_| side == Side::Left);
        let scenes = project.map(|it| it.read(cx).engine().read(cx).scenes().clone());
        let changes = scenes.as_ref();
        let changes = changes.map(|scenes| cx.observe(scenes, |_, _, cx| cx.notify()));
        Self {
            workspace,
            side,
            scenes,
            _changes: changes,
        }
    }

    /// Whether a scene has something that its file does not have, also one that is not open yet. The list of the
    /// scenes says the same.
    pub(super) fn has_unsaved(&self, cx: &App) -> bool {
        self.scenes.as_ref().is_some_and(|scenes| {
            let scenes = scenes.read(cx);
            scenes.unsaved_now().next().is_some() || scenes.kept().next().is_some()
        })
    }

    /// Returns the panels that this bar opens, in the order of their places.
    fn panels(&self, works_in: Option<&SharedString>, cx: &App) -> Vec<Item> {
        // The left side belongs to the place, and its panels are tabs there.
        let side = match self.side {
            Side::Left => Side::Bottom,
            side => side,
        };
        let panels = self.workspace.read(cx).panels_at(side, cx).into_iter();
        panels
            .map(|(kind, is_open)| Item {
                id: kind.name().into(),
                name: kind.title().into(),
                icon: kind.its_icon(),
                is_open,
                has_work: works_in.is_some_and(|name| name == kind.name()),
                is_unsaved: false,
            })
            .collect()
    }

    fn draw(&mut self, item: &Item, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let shows_names = preferences::current(cx).shows_bar_names();
        let size = if shows_names {
            BUTTON_WITH_NAME
        } else {
            BUTTON
        };
        let [width, height] = size.map(|length| scaled(length, cx));
        let is_place = &*item.id == PLACE;
        let focus = if is_place {
            self.workspace.read(cx).bar().clone()
        } else {
            self.workspace.update(cx, |it, cx| it.icon(&item.id, cx))
        };
        let words = words(&item.name, item.is_unsaved);
        let theme = cx.theme();
        let is_chosen_by_windows = has_chosen_colours(cx);
        let (fill, text) = if is_chosen_by_windows {
            (theme.primary, theme.primary_foreground)
        } else {
            (theme.list_active, theme.foreground)
        };
        let edge = if item.is_open {
            theme.foreground
        } else {
            theme.transparent
        };
        let button = Button::new(SharedString::from(format!("bar-{}", item.id)))
            .flat(cx)
            .track_focus(&focus)
            .w(width)
            .h(height)
            .p_0()
            .accessibility_label(words.clone())
            .selected(item.is_open)
            .when(!item.is_open, |it| {
                it.text_color(cx.theme().muted_foreground)
            })
            .when(item.has_work, |it| it.bg(fill).text_color(text))
            // The fill of an open button is close to the background there.
            .when(is_chosen_by_windows, |it| it.border_1().border_color(edge))
            .map(|it| {
                if is_place {
                    it.aria_selected(true)
                } else {
                    it.toggled(item.is_open)
                }
            })
            .child(
                v_flex()
                    .items_center()
                    .max_w_full()
                    .gap_0p5()
                    .child(Icon::new(item.icon).size(scaled(ICON, cx)))
                    .when(shows_names, |it| {
                        let name = div().max_w_full().truncate().text_small();
                        it.child(name.child(item.name.clone()))
                    }),
            )
            .with_tip(words.clone())
            .on_click({
                let (workspace, panel) = (self.workspace.clone(), item.id.clone());
                move |_, window, cx| {
                    workspace.update(cx, |it, cx| {
                        if is_place {
                            it.work_in_place(window, cx);
                        } else {
                            it.toggle(&panel, window, cx);
                        }
                    });
                }
            });
        let dot = item.is_unsaved.then(|| dot([4., 5.], cx));
        // GPUI shows a tip for the pointer only.
        let has_keyboard = focus.is_focused(window) && window.last_input_was_keyboard();
        let tip = (has_keyboard && !shows_names).then(|| self.tip(words, window, cx));
        div().relative().child(button).children(dot).children(tip)
    }

    /// Draws the name beside a button, towards the middle of the window.
    fn tip(&self, words: SharedString, window: &mut Window, cx: &mut App) -> AnyElement {
        let tip = div().id("bar-tip").test_support().role(Role::Tooltip);
        let beside = scaled(BUTTON[0], cx);
        let tip = tip.absolute().top(rems(-0.5)).map(|it| match self.side {
            Side::Right => it.inset_e(beside, cx),
            _ => it.inset_s(beside, cx),
        });
        deferred(tip.child(Tooltip::new(words).build(window, cx)))
            .with_priority(1)
            .into_any_element()
    }
}

/// The name of the button of the one place that there is.
const PLACE: &str = "place-scene";

impl Render for SideBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let works_in = self
            .workspace
            .update(cx, |workspace, cx| workspace.works_in(window, cx));
        let is_left = self.side == Side::Left;
        let place = is_left.then(|| Item {
            id: PLACE.into(),
            name: Text::new("places.scene").into(),
            icon: IconName::Mountain,
            is_open: true,
            has_work: works_in.is_none(),
            is_unsaved: self.has_unsaved(cx),
        });
        let places: Vec<_> = place
            .into_iter()
            .map(|item| self.draw(&item, window, cx))
            .collect();
        let panels: Vec<_> = self
            .panels(works_in.as_ref(), cx)
            .into_iter()
            .map(|item| self.draw(&item, window, cx))
            .collect();
        let line = is_left && !panels.is_empty();
        let (id, name) = if is_left {
            ("left-bar", Text::new("places.left_bar"))
        } else {
            ("right-bar", Text::new("places.right_bar"))
        };
        let border = cx.theme().sidebar_border;
        Toolbar::new(id)
            .axis(Axis::Vertical)
            .aria_label(name)
            .flex()
            .flex_col()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .w(width(cx))
            .h_full()
            .py_1()
            .bg(cx.theme().sidebar)
            .border_color(border)
            .map(|it| match self.side {
                Side::Right => it.border_s(scaled(1., cx), cx),
                _ => it.border_e(scaled(1., cx), cx),
            })
            .when(is_left, |it| {
                it.child(v_flex().items_center().gap_1().children(places))
            })
            .child(
                v_flex()
                    .items_center()
                    .gap_1()
                    .when(line, |it| {
                        it.child(Separator::horizontal().w(scaled(24., cx)))
                    })
                    .children(panels),
            )
            .on_mouse_down(MouseButton::Right, |event, window, cx| {
                open_menu(event.position, window, cx);
            })
            .on_action({
                let (workspace, side) = (self.workspace.clone(), self.side);
                // The keys open it at the top of the bar, because it is about all of the bar.
                move |_: &ShowContextMenu, window, cx| {
                    let panels = workspace.read(cx).bounds(cx);
                    let at = match side {
                        Side::Right => panels.top_right(),
                        _ => panels.origin,
                    };
                    open_menu(at, window, cx);
                }
            })
    }
}
