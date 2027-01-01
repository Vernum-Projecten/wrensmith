// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The commands in the View menu that change the look.

use gpui_kit::{Action, App, actions};

use super::{Brightness, Contrast, InterfaceSize, Look, is_strong, look};
use crate::language::Text;
use crate::menus::{MenuName, Menus, Off, Place, State, WINDOW_CONTEXT};
use crate::preferences;

actions!(
    wrensmith,
    [
        /// Makes the whole interface one step larger.
        Larger,
        /// Makes the whole interface one step smaller.
        Smaller,
        /// Gives the interface its normal size again.
        NormalSize,
        /// Makes the app light or dark as the system is.
        FollowSystem,
        /// Makes the app light.
        Light,
        /// Makes the app dark.
        Dark,
        /// Turns the strong contrast on or off.
        StrongContrast,
    ]
);

pub(super) fn connect(cx: &mut App) {
    on(cx, |_: &Larger, look| look.size = look.size.larger());
    on(cx, |_: &Smaller, look| look.size = look.size.smaller());
    on(cx, |_: &NormalSize, look| look.size = InterfaceSize::NORMAL);
    on(cx, |_: &FollowSystem, look| {
        look.brightness = Brightness::System;
    });
    on(cx, |_: &Light, look| look.brightness = Brightness::Light);
    on(cx, |_: &Dark, look| look.brightness = Brightness::Dark);
    cx.on_action(|_: &StrongContrast, cx| {
        // Also when the system turned it on.
        let contrast = if is_strong(cx) {
            Contrast::Normal
        } else {
            Contrast::Strong
        };
        let chosen = Look {
            contrast,
            ..look(cx)
        };
        preferences::choose(chosen, cx);
    });
}

fn on<A: Action>(cx: &mut App, change: impl Fn(&A, &mut Look) + 'static) {
    cx.on_action(move |action: &A, cx| {
        let mut chosen = look(cx);
        change(action, &mut chosen);
        preferences::choose(chosen, cx);
    });
}

pub(crate) fn add_items(menus: &mut Menus) {
    let size = |order| Place(MenuName::View, 80, order);
    menus.item_with_keys(size(10), Text::new("menu.view.larger"), Larger, "mod-+");
    // The key of the plus without Shift, on keyboards where the plus needs it.
    menus.shortcut("mod-=", Box::new(Larger), WINDOW_CONTEXT);
    menus.item_with_keys(size(20), Text::new("menu.view.smaller"), Smaller, "mod--");
    let normal = Text::new("menu.view.normal_size");
    menus.item_with_keys(size(30), normal, NormalSize, "mod-0");

    let brightness = |order| Place(MenuName::View, 90, order);
    let system = Text::new("menu.view.follow_system");
    menus.item(brightness(10), system, FollowSystem);
    menus.item(brightness(20), Text::new("menu.view.light"), Light);
    menus.item(brightness(30), Text::new("menu.view.dark"), Dark);
    let strong = Text::new("menu.view.strong_contrast");
    menus.item(Place(MenuName::View, 100, 10), strong, StrongContrast);

    mark(menus, Look::default(), false);
}

/// Says why the size of the text can not change in this way.
pub(crate) fn why_not(action: &dyn Action) -> Option<Text> {
    if action.partial_eq(&Larger) {
        Some(Text::new("menu.view.is_largest"))
    } else if action.partial_eq(&Smaller) {
        Some(Text::new("menu.view.is_smallest"))
    } else if action.partial_eq(&NormalSize) {
        Some(Text::new("menu.view.is_normal"))
    } else {
        None
    }
}

/// Shows the current look in the menu. The contrast can be strong because the system has it.
pub(super) fn mark(menus: &mut Menus, look: Look, is_strong: bool) {
    let checked = |checked| State {
        checked,
        ..State::default()
    };
    let disabled = |is_there: bool| State {
        off: is_there.then_some(Off::Grey),
        ..State::default()
    };
    menus.mark(&Larger, disabled(look.size == InterfaceSize::LARGEST));
    menus.mark(&Smaller, disabled(look.size == InterfaceSize::SMALLEST));
    menus.mark(&NormalSize, disabled(look.size == InterfaceSize::NORMAL));
    let brightness = |one| checked(look.brightness == one);
    menus.mark(&FollowSystem, brightness(Brightness::System));
    menus.mark(&Light, brightness(Brightness::Light));
    menus.mark(&Dark, brightness(Brightness::Dark));
    menus.mark(&StrongContrast, checked(is_strong));
}
