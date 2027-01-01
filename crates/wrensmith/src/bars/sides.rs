// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The bars at the left and the right of the panels (ADR 0057).
//!
//! The left one has the places for each kind of work, and below them the panels of the bottom. The
//! right one has the panels of the right side. They stand outside the dock, so no layout moves them.
//! `Sidebar` of GPUI Kit 1.2.0 folds to 48 pixels at every text size, so these are its buttons in its
//! `Toolbar`.

use std::collections::HashMap;

use gpui_kit::assets::IconName;
use gpui_kit::base::{LogicalStyledExt, TestSupportExt, Toolbar};
use gpui_kit::component::button::Button;
use gpui_kit::component::menu::ContextMenuExt;
use gpui_kit::component::separator::Separator;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme, Icon, Selectable, Sizable, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, App, Axis, Context, Div, Entity, FocusHandle, InteractiveElement, IntoElement,
    ParentElement, Pixels, Rems, Render, Role, SharedString, StatefulInteractiveElement, Styled,
    Window, actions, deferred, div, rems,
};

use crate::language::Text;
use crate::menus::{self, Menus, Place, State};
use crate::panels::Side;
use crate::pieces::{Flat, WithTip};
use crate::preferences::{self, Edit};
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
const WIDTHS: [f32; 2] = [42., 68.];
/// The width and the height of a button, in root sizes.
const BUTTON: (Rems, Rems) = (Rems(2.25), Rems(2.));
/// The same with its name below the icon.
const BUTTON_WITH_NAME: (Rems, Rems) = (Rems(3.875), Rems(2.625));

pub(crate) fn connect(cx: &mut App) {
    cx.on_action(|_: &ShowNames, cx| {
        let shows = preferences::current(cx).shows_bar_names();
        preferences::change(Edit::BarNames(!shows), cx);
    });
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
    focus: HashMap<SharedString, FocusHandle>,
}

impl SideBar {
    pub(crate) fn new(workspace: Entity<Workspace>, side: Side) -> Self {
        Self {
            workspace,
            side,
            focus: HashMap::new(),
        }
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
        let (width, height) = if shows_names {
            BUTTON_WITH_NAME
        } else {
            BUTTON
        };
        let is_place = &*item.id == PLACE;
        let focus = if is_place {
            self.workspace.read(cx).bar().clone()
        } else {
            let focus = self.focus.entry(item.id.clone());
            focus.or_insert_with(|| cx.focus_handle()).clone()
        };
        let words = if item.is_unsaved {
            Text::new("places.unsaved").with(&[("name", &item.name)])
        } else {
            item.name.clone()
        };
        let theme = cx.theme();
        let (fill, text) = if has_chosen_colours(cx) {
            (theme.sidebar_accent, theme.sidebar_accent_foreground)
        } else {
            (theme.list_active, theme.foreground)
        };
        let button = Button::new(SharedString::from(format!("bar-{}", item.id)))
            .flat(cx)
            .track_focus(&focus)
            .w(width)
            .h(height)
            .p_0()
            .accessibility_label(words.clone())
            .selected(item.is_open)
            .when(item.has_work, |it| it.bg(fill).text_color(text))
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
                    .child(Icon::new(item.icon).small())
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
        let dot = item.is_unsaved.then(|| {
            div()
                .absolute()
                .top_0()
                .inset_e(rems(0.), cx)
                .size(rems(0.5))
                .rounded_full()
                .bg(cx.theme().foreground)
        });
        // GPUI shows a tip for the pointer only.
        let has_keyboard = focus.is_focused(window) && window.last_input_was_keyboard();
        let tip = (has_keyboard && !shows_names).then(|| self.tip(words, window, cx));
        div().relative().child(button).children(dot).children(tip)
    }

    /// Draws the name beside a button, towards the middle of the window.
    fn tip(&self, words: SharedString, window: &mut Window, cx: &mut App) -> AnyElement {
        let tip = div().id("bar-tip").test_support().role(Role::Tooltip);
        let tip = tip.absolute().top(rems(-0.5)).map(|it| match self.side {
            Side::Right => it.inset_e(rems(2.25), cx),
            _ => it.inset_s(rems(2.25), cx),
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
            is_unsaved: self.workspace.read(cx).has_unsaved(cx),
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
                    .when(line, |it| it.child(Separator::horizontal().w(rems(1.5))))
                    .children(panels),
            )
            .context_menu(|menu, _, cx| {
                let shows = preferences::current(cx).shows_bar_names();
                menu.menu_with_check(
                    Text::new("menu.view.show_names"),
                    shows,
                    Box::new(ShowNames),
                )
            })
    }
}
