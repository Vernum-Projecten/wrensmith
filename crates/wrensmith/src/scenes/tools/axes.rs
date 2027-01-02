// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Whose axes the handles and the steps follow: those of the world, or those of the thing that was selected last.

use gpui_kit::assets::IconName;
use gpui_kit::component::Sizable;
use gpui_kit::component::button::Button;
use gpui_kit::component::menu::{DropdownMenu, PopupMenuItem};
use gpui_kit::{
    Action, App, Entity, FocusHandle, InteractiveElement, IntoElement, ParentElement, SharedString,
    Styled, actions, div,
};
use wrensmith_link::message::{HandleSpace, ViewChange};

use super::steady;
use crate::engine::Engine;
use crate::language::Text;
use crate::menus::{MenuName, Menus, Place, State};
use crate::pieces::{Flat, WithIcon, WithTip};
use crate::theme::scaled;

actions!(
    scene,
    [
        /// Lets the handles follow the axes of the world.
        WorldAxes,
        /// Lets the handles follow the axes of the thing.
        OwnAxes,
    ]
);

fn all() -> [(HandleSpace, Text, Box<dyn Action>); 2] {
    [
        (
            HandleSpace::World,
            Text::new("tools.world_axes"),
            Box::new(WorldAxes),
        ),
        (
            HandleSpace::Local,
            Text::new("tools.own_axes"),
            Box::new(OwnAxes),
        ),
    ]
}

pub(super) fn add_items(menus: &mut Menus) {
    for (order, (_, name, action)) in (10..).step_by(10).zip(all()) {
        menus.boxed_item(Place(MenuName::Edit, 42, order), name, action);
    }
}

pub(super) fn is_one(action: &dyn Action) -> bool {
    all().iter().any(|(_, _, own)| own.partial_eq(action))
}

pub(super) fn marks(now: Option<HandleSpace>) -> impl Iterator<Item = (Box<dyn Action>, State)> {
    all().into_iter().map(move |(space, _, action)| {
        let checked = now == Some(space);
        (action, State { checked, off: None })
    })
}

pub(super) fn handle<E: InteractiveElement>(element: E, engine: &Entity<Engine>) -> E {
    all()
        .into_iter()
        .fold(element, |element, (space, _, action)| {
            super::on(element, action.as_ref(), engine, move |engine, cx| {
                engine.change_view(ViewChange::Space(space), cx);
            })
        })
}

/// Makes the button that says whose axes they are, and opens the choice.
pub(super) fn button(
    now: HandleSpace,
    has_words: bool,
    focus: &FocusHandle,
    cx: &App,
) -> impl IntoElement + use<> {
    let short = match now {
        HandleSpace::Local => Text::new("tools.own"),
        _ => Text::new("tools.world"),
    };
    let name = Text::new("tools.axes").with(&[("now", &SharedString::from(short))]);
    let words = || {
        let all = [Text::new("tools.world"), Text::new("tools.own")];
        steady(short, all.map(Into::into))
    };
    let focus = focus.clone();
    Button::new("axes")
        .flat(cx)
        .small()
        .compact()
        .icon_first(IconName::Globe)
        .h(scaled(28., cx))
        // NOTE: gpui-component 1.2.0, `Button::render`: without any child there is no room for the arrow.
        .child(if has_words { words() } else { div() })
        .dropdown_caret(true)
        .accessibility_label(name.clone())
        .with_tip(name)
        .dropdown_menu(move |menu, _, _| {
            // The choice goes to the window, and the keys belong to the view after it.
            let menu = menu.action_context(focus.clone());
            all().into_iter().fold(menu, |menu, (space, name, action)| {
                let item = PopupMenuItem::new(name)
                    .checked(space == now)
                    .action(action);
                menu.item(item)
            })
        })
}
