// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The look of the whole app: its colours, fonts and sizes.
//!
//! [`set_look`] is the one way to change it. It takes the choice of the person as a value and
//! gives GPUI Kit our own theme, so every component follows.
//!
//! GPUI Kit has one number for all sizes, the root size. It draws normal text at 0.875 of
//! it, in buttons, fields, menus and tables, so our root size is the one that makes this 13
//! pixels. Text of its own that is smaller comes out at 11.1 pixels. [`TextSizes`] sets it to
//! 12 on every component that takes a style.

mod colours;
mod commands;
mod fonts;
mod look;
mod palette;
#[cfg(test)]
mod tests;

use gpui_kit::component::{ActiveTheme, Edges, TITLE_BAR_HEIGHT, Theme, ThemeMode};
use gpui_kit::{
    Anchor, App, Global, Hsla, Pixels, Rems, Styled, Subscription, Window, WindowAppearance, px,
    rems,
};

use crate::menus::{self, SYSTEM};
use palette::Palette;

#[cfg(test)]
pub(crate) use commands::{Dark, Larger, Light, NormalSize, Smaller, StrongContrast};
pub(crate) use commands::{add_items, why_not};
pub use look::{Brightness, Contrast, InterfaceSize, Look};

/// The normal text of the designs, in pixels at 100 percent.
const NORMAL_TEXT: f32 = 13.;
/// The smallest text of the designs, in pixels at 100 percent.
const SMALL_TEXT: f32 = 12.;
/// The part of the root size at which GPUI Kit draws normal text.
const TEXT_SM: f32 = 0.875;
/// The root size in pixels at 100 percent.
const ROOT: f32 = NORMAL_TEXT / TEXT_SM;

/// The corners of buttons and fields, and those of dialogs, in pixels at 100 percent.
const RADIUS: f32 = 5.;
const LARGE_RADIUS: f32 = 8.;

/// The title bar that we draw, in root sizes. It is 34 pixels at 100 percent.
const TITLE_BAR: f32 = 2.29;
/// The bar with the tools of the main window: its buttons in root sizes, and the space above
/// and below them in pixels. It is 38 pixels at 100 percent, and 46 with the window buttons.
const TOP_BAR: f32 = 1.5;
const TOP_BAR_SPACE: f32 = 16.;
const TOP_BAR_SPACE_WITH_BUTTONS: f32 = 24.;
/// The bar at the bottom of the main window, in root sizes. It is 26 pixels at 100 percent.
const BOTTOM_BAR: f32 = 1.75;
/// The tabs of a panel, in root sizes.
const TAB_BAR: f32 = 2.;
/// Between a message and the edge of the window, in pixels at 100 percent.
const MESSAGE_MARGIN: f32 = 16.;

/// The smallest and the largest scale, whatever the system adds to the choice.
const SCALES: (f32, f32) = (0.75, 2.);

/// The choice of the person, and what the system has.
struct Current {
    look: Look,
    system: ThemeMode,
    /// The colour of a field, for which GPUI Kit has no name.
    field: Hsla,
}

impl Global for Current {}

/// Loads the fonts and the commands, and shows the normal look. Call it after
/// `gpui_kit::init`.
pub(crate) fn connect(cx: &mut App) {
    cx.set_global(Current {
        look: Look::default(),
        system: cx.window_appearance().into(),
        field: Hsla::default(),
    });
    // NOTE: no specification governs this: our own design. A system that refuses the fonts
    // still draws every text, in a font of its own.
    let _added = fonts::add(cx);
    // At the top it would cover the buttons that a page has there.
    Theme::global_mut(cx).notification.placement = Anchor::BottomRight;
    commands::connect(cx);
    cx.on_text_scale_factor_change(apply).detach();
    apply(cx);
}

/// Returns the look that the person chose.
#[must_use]
pub fn look(cx: &App) -> Look {
    cx.global::<Current>().look
}

/// Changes the look of every window at once.
pub fn set_look(look: Look, cx: &mut App) {
    // On macOS this also colours the title bar and the menus that the system draws.
    cx.set_window_appearance(match look.brightness {
        Brightness::System => None,
        Brightness::Light => Some(WindowAppearance::Light),
        Brightness::Dark => Some(WindowAppearance::Dark),
    });
    // For another choice, the answer is that choice and says nothing about the system.
    let system = (look.brightness == Brightness::System).then(|| cx.window_appearance());
    let current = cx.global_mut::<Current>();
    current.look = look;
    if let Some(system) = system {
        current.system = system.into();
    }
    apply(cx);
    menus::add(cx, |menus| commands::mark(menus, look));
}

/// Some colours of a theme, for a small picture of it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sample {
    pub(crate) window: Hsla,
    pub(crate) panel: Hsla,
    pub(crate) accent: Hsla,
}

/// Returns colours of the light or the dark theme, with the contrast that counts now.
pub(crate) fn sample(dark: bool, cx: &App) -> Sample {
    let palette = Palette::of(dark, look(cx).contrast);
    Sample {
        window: colours::colour(palette.window),
        panel: colours::colour(palette.panel),
        accent: colours::colour(palette.accent),
    }
}

/// Keeps the colours light or dark as the system has them, when the person chose that.
pub(crate) fn follow_system(window: &mut Window, cx: &mut App) -> Subscription {
    system_has(window.appearance().into(), cx);
    window.observe_window_appearance(|window, cx| system_has(window.appearance().into(), cx))
}

/// Takes over what the system has, unless the person chose something else.
fn system_has(mode: ThemeMode, cx: &mut App) {
    let current = cx.global_mut::<Current>();
    if current.look.brightness == Brightness::System && current.system != mode {
        current.system = mode;
        apply(cx);
    }
}

fn apply(cx: &mut App) {
    let current = cx.global::<Current>();
    let look = current.look;
    let dark = match look.brightness {
        Brightness::System => current.system.is_dark(),
        Brightness::Light => false,
        Brightness::Dark => true,
    };
    let scale = scale(look.size, cx.text_scale_factor());
    let palette = Palette::of(dark, look.contrast);
    cx.global_mut::<Current>().field = colours::colour(palette.field);
    Theme::update(cx, |theme| {
        colours::apply(palette, theme);
        sizes(scale, theme);
        theme.font_family = fonts::INTERFACE.into();
        theme.mono_font_family = fonts::CODE.into();
    });
}

/// Returns how much larger than the designs the interface is.
///
/// `system` is the text size of the desktop, which GPUI reads on Linux with Wayland only.
/// Elsewhere it is 1. X11 puts it in the size of the whole window. Windows has a "Text size"
/// of its own under Accessibility, which GPUI does not report, so the app does not follow it.
fn scale(size: InterfaceSize, system: f32) -> f32 {
    let (smallest, largest) = SCALES;
    (f32::from(size.percent()) / 100. * system).clamp(smallest, largest)
}

#[expect(
    clippy::disallowed_methods,
    reason = "every other size of the app follows from these"
)]
fn sizes(scale: f32, theme: &mut Theme) {
    theme.font_size = px(ROOT * scale);
    theme.mono_font_size = px(NORMAL_TEXT * scale);
    theme.radius = px(RADIUS * scale);
    theme.radius_lg = px(LARGE_RADIUS * scale);

    // GPUI Kit places these below a title bar of one height, and ours grows. The width of a
    // message stays, because a wider one leaves the smallest window when a sheet is open.
    let bar = main_bars(theme);
    let margin = px(MESSAGE_MARGIN * scale);
    theme.sheet.margin_top = bar;
    theme.notification.margins = Edges {
        top: bar + margin,
        ..Edges::all(margin)
    };
}

fn title_bar(theme: &Theme) -> Pixels {
    (theme.font_size * TITLE_BAR).max(TITLE_BAR_HEIGHT)
}

/// Returns the height of the title bar that we draw. The menus in it grow with the text.
#[must_use]
pub fn title_bar_height(cx: &App) -> Pixels {
    title_bar(cx.theme())
}

/// Returns the height of the bar with the tools of the main window.
///
/// macOS puts the window buttons in it, so it is a little higher there, as in the designs.
pub(crate) fn top_bar_height(cx: &App) -> Pixels {
    top_bar(cx.theme())
}

#[expect(
    clippy::disallowed_methods,
    reason = "the buttons grow with the text and the space around them stays"
)]
fn top_bar(theme: &Theme) -> Pixels {
    let space = if crate::window::has_menu_row(SYSTEM) {
        TOP_BAR_SPACE
    } else {
        TOP_BAR_SPACE_WITH_BUTTONS
    };
    theme.font_size * TOP_BAR + px(space)
}

/// Returns the height of everything above the panels of the main window.
fn main_bars(theme: &Theme) -> Pixels {
    let menus = if crate::window::has_menu_row(SYSTEM) {
        title_bar(theme)
    } else {
        Pixels::ZERO
    };
    menus + top_bar(theme)
}

/// Returns the height of the tabs of a panel, as GPUI Kit draws them.
pub(crate) fn tab_bar_height(cx: &App) -> Pixels {
    cx.theme().font_size * TAB_BAR
}

/// Returns the height of the bar at the bottom of the main window.
pub(crate) fn bottom_bar_height(cx: &App) -> Pixels {
    cx.theme().font_size * BOTTOM_BAR
}

/// Returns a size of the designs at the size that the person chose.
///
/// It is for the few parts of GPUI Kit that take pixels only, such as the rows of
/// a table and the width of a dialog.
/// Everything else uses the helpers in root sizes, such as `p_4` and `w_64`.
#[must_use]
pub fn scaled(pixels: f32, cx: &App) -> Pixels {
    cx.theme().font_size * (pixels / ROOT)
}

/// The two text sizes of the designs, for our own parts and for components that take a style.
pub trait TextSizes: Styled + Sized {
    /// Sets the normal text size, 13 pixels at 100 percent.
    #[must_use]
    fn text_normal(self) -> Self {
        self.text_size(rems(TEXT_SM))
    }

    /// Sets the smallest text size, 12 pixels at 100 percent.
    #[must_use]
    fn text_small(self) -> Self {
        self.text_size(SMALL)
    }

    /// Fills a part where a person types or chooses with the colour of the designs.
    #[must_use]
    fn bg_field(self, cx: &App) -> Self {
        self.bg(cx.global::<Current>().field)
    }
}

const SMALL: Rems = Rems(SMALL_TEXT / ROOT);

impl<E: Styled> TextSizes for E {}
