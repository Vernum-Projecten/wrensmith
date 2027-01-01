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

mod chosen;
mod colours;
mod commands;
mod fonts;
mod look;
mod palette;
mod system;
#[cfg(test)]
pub(crate) mod tests;
mod tints;

use gpui_kit::component::tab::TabVariant;
use gpui_kit::component::{ActiveTheme, Edges, TITLE_BAR_HEIGHT, Theme, ThemeMode};
use gpui_kit::{
    Anchor, App, Context, Global, Hsla, Pixels, Rems, Styled, Subscription, Window,
    WindowAppearance, px, rems,
};

use wrensmith_desktop::look::{self as desktop, SystemLook};

use crate::menus;
use crate::window::has_menu_row;
use chosen::Strength;

#[cfg(test)]
pub(crate) use commands::{Dark, Larger, Light, NormalSize, Smaller, StrongContrast};
pub(crate) use commands::{add_items, why_not};
pub use look::{Brightness, Contrast, InterfaceSize, Look};
pub(crate) use system::follow;
pub(crate) use tints::{TINTS, tint};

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
/// The tabs of a panel, in root sizes, and those with a line below the open one.
const TAB_BAR: f32 = 2.;
const TAB_BAR_WITH_LINE: f32 = 2.25;
/// Between a message and the edge of the window, in pixels at 100 percent.
const MESSAGE_MARGIN: f32 = 16.;

/// The smallest and the largest scale, whatever the system adds to the choice. The most that Windows has is 2.25.
const SCALES: (f32, f32) = (0.75, 2.25);

/// The choice of the person, and what the system has.
struct Current {
    look: Look,
    system: ThemeMode,
    /// What GPUI does not know of the system.
    told: SystemLook,
    /// Whether the system said anything yet.
    has_told: bool,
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
        told: SystemLook::default(),
        has_told: false,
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
    mark(cx);
    // The choice before this one could hide whether the system is light or dark.
    system::ask_again(cx);
}

fn mark(cx: &mut App) {
    let (look, is_strong) = (look(cx), is_strong(cx));
    menus::add(cx, |menus| commands::mark(menus, look, is_strong));
}

/// Returns which colours count for the contrast now.
fn strength(current: &Current) -> Strength {
    match (current.look.contrast, current.told.contrast) {
        (Contrast::Strong, _) | (Contrast::System, desktop::Contrast::Strong) => Strength::Strong,
        (Contrast::System, desktop::Contrast::Chosen(colours)) => Strength::Chosen(colours),
        (Contrast::Normal, _)
        | (Contrast::System, desktop::Contrast::Normal | desktop::Contrast::Unknown) => {
            Strength::Normal
        }
    }
}

/// Whether the app has a strong contrast now, because the person or the system wants it.
pub(crate) fn is_strong(cx: &App) -> bool {
    strength(cx.global::<Current>()) != Strength::Normal
}

/// Whether the app has the colours of a contrast theme of Windows. Light and dark are then no choice.
pub(crate) fn has_chosen_colours(cx: &App) -> bool {
    matches!(strength(cx.global::<Current>()), Strength::Chosen(_))
}

/// Whether the person follows a system that does not tell its contrast, as KDE does not.
pub(crate) fn lacks_contrast(cx: &App) -> bool {
    let current = cx.global::<Current>();
    current.look.contrast == Contrast::System
        && current.has_told
        && current.told.contrast == desktop::Contrast::Unknown
}

/// Returns how tabs look. With strong contrast their backgrounds are the same, so a line says which one is open.
pub(crate) fn tab_variant(cx: &App) -> TabVariant {
    if is_strong(cx) {
        TabVariant::Underline
    } else {
        TabVariant::Tab
    }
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
    chosen::with(dark, strength(cx.global::<Current>()), |palette| Sample {
        window: colours::colour(palette.window),
        panel: colours::colour(palette.panel),
        accent: colours::colour(palette.accent),
    })
}

/// Keeps the look as the system has it, where the person chose that.
///
/// It also asks again when the window comes to the front, because not every change is told.
pub(crate) fn follow_system<V: 'static>(window: &mut Window, cx: &mut Context<V>) -> Subscription {
    system_has(window.appearance().into(), cx);
    let changes = cx.observe_window_appearance(window, |_, window, cx| {
        system_has(window.appearance().into(), cx);
        system::ask_again(cx);
    });
    let comes_back = cx.observe_window_activation(window, |_, window, cx| {
        if window.is_window_active() {
            system::ask_again(cx);
        }
    });
    Subscription::join(changes, comes_back)
}

/// Takes over what the system has, unless the person chose something else.
fn system_has(mode: ThemeMode, cx: &mut App) {
    let current = cx.global_mut::<Current>();
    if current.look.brightness == Brightness::System && current.system != mode {
        current.system = mode;
        apply(cx);
    }
}

/// Takes over what GPUI does not know of the system. The app hears it by itself, and a picture says it here.
pub fn told(mut now: SystemLook, cx: &mut App) {
    let current = cx.global_mut::<Current>();
    let is_first = !std::mem::replace(&mut current.has_told, true);
    if current.look.brightness != Brightness::System {
        // The answer is then the choice of the person and says nothing about the system.
        now.brightness = current.told.brightness;
    }
    if current.told == now && !is_first {
        return;
    }
    current.told = now;
    apply(cx);
    mark(cx);
}

fn apply(cx: &mut App) {
    let current = cx.global::<Current>();
    let look = current.look;
    let dark = match look.brightness {
        // GPUI takes a dark Mac with more contrast for a light one.
        Brightness::System => match current.told.brightness {
            Some(brightness) => brightness == desktop::Brightness::Dark,
            None => current.system.is_dark(),
        },
        Brightness::Light => false,
        Brightness::Dark => true,
    };
    let system = match current.told.text_size {
        Some(size) => size,
        None => cx.text_scale_factor(),
    };
    let scale = scale(look.size, system);
    let has_menu_row = has_menu_row(cx);
    chosen::with(dark, strength(current), |palette| {
        cx.global_mut::<Current>().field = colours::colour(palette.field);
        Theme::update(cx, |theme| {
            colours::apply(palette, theme);
            sizes(scale, has_menu_row, theme);
            theme.font_family = fonts::INTERFACE.into();
            theme.mono_font_family = fonts::CODE.into();
        });
    });
}

/// Returns how much larger than the designs the interface is.
///
/// `system` is the text size of the system. GPUI reads it on Linux with Wayland, and we read the one of Windows.
/// On macOS it is 1, and X11 puts it in the size of the whole window.
fn scale(size: InterfaceSize, system: f32) -> f32 {
    let (smallest, largest) = SCALES;
    (f32::from(size.percent()) / 100. * system).clamp(smallest, largest)
}

#[expect(
    clippy::disallowed_methods,
    reason = "every other size of the app follows from these"
)]
fn sizes(scale: f32, has_menu_row: bool, theme: &mut Theme) {
    theme.font_size = px(ROOT * scale);
    theme.mono_font_size = px(NORMAL_TEXT * scale);
    theme.radius = px(RADIUS * scale);
    theme.radius_lg = px(LARGE_RADIUS * scale);

    // GPUI Kit places these below a title bar of one height, and ours grows. The width of a
    // message stays, because a wider one leaves the smallest window when a sheet is open.
    let bar = main_bars(theme, has_menu_row);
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
    top_bar(cx.theme(), has_menu_row(cx))
}

#[expect(
    clippy::disallowed_methods,
    reason = "the buttons grow with the text and the space around them stays"
)]
fn top_bar(theme: &Theme, has_menu_row: bool) -> Pixels {
    let space = if has_menu_row {
        TOP_BAR_SPACE
    } else {
        TOP_BAR_SPACE_WITH_BUTTONS
    };
    theme.font_size * TOP_BAR + px(space)
}

/// Returns the height of everything above the panels of the main window.
fn main_bars(theme: &Theme, has_menu_row: bool) -> Pixels {
    let menus = if has_menu_row {
        title_bar(theme)
    } else {
        Pixels::ZERO
    };
    menus + top_bar(theme, has_menu_row)
}

/// Returns the height of the tabs of a panel, as GPUI Kit draws them.
pub(crate) fn tab_bar_height(cx: &App) -> Pixels {
    let height = match tab_variant(cx) {
        TabVariant::Underline => TAB_BAR_WITH_LINE,
        _ => TAB_BAR,
    };
    cx.theme().font_size * height
}

/// Returns the edge of a card that a person can choose. The colour of the focus says only where the keyboard is.
pub(crate) fn edge_of_card(is_chosen: bool, cx: &App) -> Hsla {
    let theme = cx.theme();
    if is_chosen {
        theme.slider_bar
    } else {
        theme.border
    }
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

    /// Gives a row of a list the edge that says it is chosen.
    ///
    /// GPUI Kit 1.2.0 draws one for tables only. With usual contrast it has the colour of the fill. In a contrast
    /// theme of Windows the chosen row has no fill, and only the edge says it.
    #[must_use]
    fn edge_of_choice(self, is_chosen: bool, cx: &App) -> Self {
        let edge = if is_chosen {
            cx.theme().list_active_border
        } else {
            cx.theme().transparent
        };
        // Every row has it, so that nothing moves when another one is chosen.
        self.border_1().border_color(edge)
    }
}

const SMALL: Rems = Rems(SMALL_TEXT / ROOT);

impl<E: Styled> TextSizes for E {}
