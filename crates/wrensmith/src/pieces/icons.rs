// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The sizes of icons in buttons, in pixels of the design. They follow the size of the text.
//!
//! `Button::icon` of GPUI Kit 1.2.0 gives its icon the size of the button and takes no other one: 13 px in a small
//! button. A child of the button keeps its own.

use gpui_kit::base::TestSupportExt;
use gpui_kit::component::button::Button;
use gpui_kit::component::{Icon, Sizable};
use gpui_kit::{
    InteractiveElement, IntoElement, ParentElement, Rems, SharedString, Styled, div, rems,
};

use crate::theme::of_design;

/// An icon that stands alone in a button.
const ALONE: f32 = 20.;

/// The button around it.
const AROUND: f32 = 28.;

/// The button around an icon inside a row, where a large one has no room.
const IN_A_ROW: f32 = 24.;

/// A button in the bar at the bottom, in root sizes. A small button of GPUI Kit with words has this height.
const AT_BOTTOM: f32 = 1.5;

/// An icon beside a word or inside a row.
pub(crate) const BESIDE: f32 = 16.;

/// The width and the height of a button with an icon inside a row, for the room that waits for one.
pub(crate) const fn icon_in_row() -> Rems {
    of_design(IN_A_ROW)
}

pub(crate) trait WithIcon: Sized {
    /// Makes it a button with only this icon.
    fn only_icon(self, icon: impl Into<Icon>) -> Self;

    /// Makes it a button with only this icon inside a row, where the large one has no room.
    fn only_icon_in_row(self, icon: impl Into<Icon>) -> Self;

    /// Makes it a button with only this icon in the bar at the bottom. It is as high there as a button with words.
    fn only_icon_at_bottom(self, icon: impl Into<Icon>) -> Self;

    /// Puts an icon before what comes next in the button.
    fn icon_first(self, icon: impl Into<Icon>) -> Self;

    /// Gives it an icon and words behind it, which end with dots when there is no room.
    fn icon_and_words(self, icon: impl Into<Icon>, words: SharedString) -> Self;
}

impl WithIcon for Button {
    fn only_icon(self, icon: impl Into<Icon>) -> Self {
        let icon = icon.into().size(of_design(ALONE));
        self.small()
            .p_0()
            .size(of_design(AROUND))
            .child(measured(icon))
    }

    fn only_icon_in_row(self, icon: impl Into<Icon>) -> Self {
        self.small()
            .p_0()
            .size(icon_in_row())
            .child(measured(beside_words(icon)))
    }

    fn only_icon_at_bottom(self, icon: impl Into<Icon>) -> Self {
        self.only_icon(icon).size(rems(AT_BOTTOM))
    }

    fn icon_first(self, icon: impl Into<Icon>) -> Self {
        self.child(measured(beside_words(icon)))
    }

    fn icon_and_words(self, icon: impl Into<Icon>, words: SharedString) -> Self {
        self.icon_first(icon)
            .child(div().min_w_0().truncate().child(words))
    }
}

/// Lets a test measure the icon of a button.
pub(super) fn measured(icon: impl IntoElement) -> impl IntoElement {
    div().id("icon").test_support().flex_shrink_0().child(icon)
}

/// Makes an icon that stands beside a word or inside a row.
pub(crate) fn beside_words(icon: impl Into<Icon>) -> Icon {
    icon.into().size(of_design(BESIDE)).flex_shrink_0()
}
