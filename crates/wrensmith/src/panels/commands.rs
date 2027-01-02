// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The commands that act on panels, so that everything works without a mouse.

use gpui_kit::{Action, SharedString, actions};
use schemars::JsonSchema;
use serde::Deserialize;

use super::documents::DOCUMENT_CONTEXT;
use super::{OWN, PANELS, PanelKind, SIDES};
use crate::bars;
use crate::language::Text;
use crate::menus::{MenuName, Menus, Place};

actions!(
    panel,
    [
        /// Goes to the next panel that is on the screen.
        FocusNext,
        /// Goes to the panel before it.
        FocusPrevious,
        /// Shows the next tab beside this panel.
        NextTab,
        /// Shows the tab before it.
        PreviousTab,
        /// Moves the panel to the left side.
        MoveLeft,
        /// Moves the panel to the right side.
        MoveRight,
        /// Moves the panel to the bottom.
        MoveDown,
        /// Moves the panel to the middle.
        MoveToMiddle,
        /// Makes the panel wider.
        Wider,
        /// Makes the panel narrower.
        Narrower,
        /// Makes the panel taller.
        Taller,
        /// Makes the panel shorter.
        Shorter,
        /// Lets the panel fill the window, or puts it back.
        FillWindow,
        /// Hides the panel. The View menu brings it back.
        Hide,
        /// Closes the tab of a file.
        CloseTab,
        /// Shows or hides the left side.
        ToggleLeftSide,
        /// Shows or hides the right side.
        ToggleRightSide,
        /// Shows or hides the bottom.
        ToggleBottom,
        /// Puts the bottom below the left side and the middle.
        BelowLeftAndMiddle,
        /// Puts the bottom below the middle only.
        BelowMiddle,
        /// Puts the bottom below both sides and the middle.
        BelowEverything,
    ]
);

/// Shows a panel and goes to it, or hides it when it is on the screen.
#[expect(
    clippy::unsafe_derive_deserialize,
    reason = "GPUI derives an unsafe method, which does not depend on the values"
)]
#[derive(Action, Clone, Debug, Deserialize, Eq, JsonSchema, PartialEq)]
#[action(namespace = panel)]
pub(crate) struct Toggle {
    /// The permanent name of the panel.
    pub(crate) panel: SharedString,
}

/// Adds an item for each panel.
pub(super) fn add_panels(menus: &mut Menus, kinds: &[PanelKind]) {
    for (order, kind) in (0..).zip(kinds) {
        let toggle = Toggle {
            panel: kind.name().into(),
        };
        menus.item(Place(MenuName::View, PANELS, order), kind.title(), toggle);
    }
}

/// Says why a command of a panel can do nothing now. `is_there` says whether the part with the focus can
/// run a command.
pub(crate) fn why_not(action: &dyn Action, is_there: &dyn Fn(&dyn Action) -> bool) -> Option<Text> {
    let is = |other: &dyn Action| action.partial_eq(other);
    if is(&CloseTab) {
        return Some(Text::new("panel.why.no_file"));
    }
    let of_a_place: [&dyn Action; 4] = [&MoveLeft, &MoveRight, &MoveDown, &MoveToMiddle];
    let why = if of_a_place.into_iter().any(is) {
        Text::new("panel.why.is_there")
    } else if is(&NextTab) || is(&PreviousTab) {
        Text::new("panel.why.no_other_tab")
    } else if is(&Hide) {
        Text::new("panel.why.is_a_file")
    } else if is(&Wider) || is(&Narrower) {
        Text::new("panel.why.fixed_width")
    } else if is(&Taller) || is(&Shorter) {
        Text::new("panel.why.fixed_height")
    } else if is(&FillWindow) {
        Text::new("panel.why.no_panel")
    } else {
        return None;
    };
    // Each panel can fill the window.
    Some(if is_there(&FillWindow) {
        why
    } else {
        Text::new("panel.why.no_panel")
    })
}

pub(super) fn add_items(menus: &mut Menus) {
    let close = Place(MenuName::File, 80, 5);
    menus.item(close, Text::new("menu.file.close_tab"), CloseTab);
    // The same keys close the window. The nearest part that knows them wins.
    menus.shortcut("mod-w", Box::new(CloseTab), DOCUMENT_CONTEXT);

    let side = |order| Place(MenuName::View, SIDES, order);
    let text = Text::new("menu.view.left_side");
    menus.item(side(10), text, ToggleLeftSide);
    let text = Text::new("menu.view.right_side");
    menus.item(side(20), text, ToggleRightSide);
    let text = Text::new("menu.view.bottom");
    menus.item(side(30), text, ToggleBottom);
    let place = Text::new("menu.view.bottom_place");
    let text = Text::new("menu.view.below_left_and_middle");
    menus.item_in(place, side(31), text, BelowLeftAndMiddle);
    let text = Text::new("menu.view.below_middle");
    menus.item_in(place, side(32), text, BelowMiddle);
    let text = Text::new("menu.view.below_everything");
    menus.item_in(place, side(33), text, BelowEverything);

    bars::sides::add_items(menus, side(40));

    let go = |order| Place(MenuName::Window, 60, order);
    // Windows has these two keys for the parts of a window.
    let text = Text::new("panel.next");
    menus.command_with_keys(go(10), text, FocusNext, "f6");
    let text = Text::new("panel.previous");
    menus.command_with_keys(go(20), text, FocusPrevious, "shift-f6");
    let (next, previous) = if menus.is_mac() {
        ("alt-cmd-right", "alt-cmd-left")
    } else {
        ("ctrl-pagedown", "ctrl-pageup")
    };
    menus.command_with_keys(go(30), Text::new("panel.next_tab"), NextTab, next);
    let text = Text::new("panel.previous_tab");
    menus.command_with_keys(go(40), text, PreviousTab, previous);

    // They are about the panel with the focus. A right-click on its title or its tab has them too.
    let act = |order| Place(MenuName::View, OWN, order);
    let text = Text::new("panel.fill_window");
    menus.item_with_keys(act(10), text, FillWindow, "shift-escape");
    menus.item(act(20), Text::new("panel.move_left"), MoveLeft);
    menus.item(act(30), Text::new("panel.move_right"), MoveRight);
    menus.item(act(40), Text::new("panel.move_down"), MoveDown);
    menus.item(act(50), Text::new("panel.move_to_middle"), MoveToMiddle);
    menus.item(act(60), Text::new("panel.hide"), Hide);

    // NOTE: kwin, `windowvieweffect.cpp`: Plasma takes Control with F7, F9 and F10 for itself.
    // None of the desktops takes these keys, and they are on every keyboard.
    let edge = |order| Place(MenuName::Window, 80, order);
    let text = Text::new("panel.wider");
    menus.command_with_keys(edge(10), text, Wider, "mod-shift-f8");
    let text = Text::new("panel.narrower");
    menus.command_with_keys(edge(20), text, Narrower, "mod-shift-f7");
    let text = Text::new("panel.taller");
    menus.command_with_keys(edge(30), text, Taller, "mod-shift-f6");
    let text = Text::new("panel.shorter");
    menus.command_with_keys(edge(40), text, Shorter, "mod-shift-f5");
}
