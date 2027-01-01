// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The colours that count now: one of our four themes, or the contrast theme that a person has in Windows.

use wrensmith_desktop::look::ChosenColours;

use super::palette::{Code, Palette};

/// Which colours count for the contrast.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Strength {
    Normal,
    Strong,
    /// Those of the contrast theme that the person has in Windows.
    Chosen(ChosenColours),
}

/// Uses the palette for these choices.
pub(super) fn with<T>(dark: bool, strength: Strength, use_it: impl FnOnce(&Palette<'_>) -> T) -> T {
    match strength {
        Strength::Normal => use_it(Palette::of(dark, false)),
        Strength::Strong => use_it(Palette::of(dark, true)),
        Strength::Chosen(colours) => with_chosen(&colours, use_it),
    }
}

/// Makes a palette of the eight colours of a contrast theme, and only from pairs that belong together.
///
/// <https://learn.microsoft.com/en-us/windows/apps/design/accessibility/high-contrast-themes>
fn with_chosen<T>(colours: &ChosenColours, use_it: impl FnOnce(&Palette<'_>) -> T) -> T {
    let [
        ground,
        text,
        link,
        off,
        selection,
        on_selection,
        button,
        on_button,
    ] = [
        colours.background,
        colours.text,
        colours.link,
        colours.disabled,
        colours.selection,
        colours.selected_text,
        colours.button,
        colours.button_text,
    ]
    .map(hex);
    let (ground, text, link, off) = (&*ground, &*text, &*link, &*off);
    let (selection, on_selection) = (&*selection, &*on_selection);
    let (button, on_button) = (&*button, &*on_button);
    // GPUI Kit has no text colour for these, so they stay near the background of the normal text.
    let light = &*hex(mixed(colours.background, colours.text, LIGHT));
    let button_light = &*hex(mixed(colours.button, colours.button_text, LIGHT));
    let item = &*hex(as_far_as_readable(colours.background, colours.text));
    let pressed = &*hex(between(colours));
    // Some older contrast themes have a dark selection on black, and a line or a switch in it would not be seen.
    let (strong, on_strong) = if contrast(colours.selection, colours.background) >= LEAST_FOR_A_LINE
    {
        (selection, on_selection)
    } else {
        (text, ground)
    };
    let strong_colour = if strong == selection {
        colours.selection
    } else {
        colours.text
    };
    let focus = &*hex(strong_as_half(strong_colour, colours.background));
    let overlay = &*format!("{ground}b3");
    use_it(&Palette {
        name: "Contrast theme of Windows",
        dark: luminance(colours.background) < luminance(colours.text),
        window: ground,
        panel: ground,
        header: ground,
        field: ground,
        segments: ground,
        editor: ground,
        editor_line: light,
        button,
        button_hover: button_light,
        button_active: pressed,
        on_button,
        flat_hover: light,
        flat_active: item,
        hover: light,
        // An item of a menu also has texts in the normal colour, such as its keys.
        item,
        on_item: text,
        side_item: selection,
        on_side_item: on_selection,
        fill: light,
        border: text,
        text,
        muted: text,
        action: strong,
        action_hover: strong,
        action_active: strong,
        accent: strong,
        on_accent: on_strong,
        mark: strong,
        focus,
        accent_text: link,
        selection: ground,
        selection_edge: strong,
        text_selection: light,
        off,
        thumb: ground,
        scrollbar: text,
        danger: text,
        success: text,
        warning: text,
        on_status: ground,
        overlay,
        code: Code {
            comment: text,
            keyword: text,
            type_name: text,
            function: text,
            number: text,
            string: text,
        },
    })
}

/// A line that says something has at least this contrast with what is behind it.
const LEAST_FOR_A_LINE: f32 = 3.;

/// Text has at least this contrast with what is behind it.
const LEAST_FOR_TEXT: f32 = 4.5;

fn hex([red, green, blue]: [u8; 3]) -> String {
    format!("#{red:02x}{green:02x}{blue:02x}")
}

/// How many parts of 256 a light fill has of the text.
const LIGHT: u16 = 32;

/// Returns a fill that stands out from the background, and on which the normal text can still be read.
fn as_far_as_readable(background: [u8; 3], text: [u8; 3]) -> [u8; 3] {
    let light = mixed(background, text, LIGHT);
    let fills = (LIGHT..256).map(|parts| mixed(background, text, parts));
    let mut fill = light;
    for next in fills.take_while(|next| contrast(*next, text) >= LEAST_FOR_TEXT) {
        fill = next;
        if contrast(fill, background) >= LEAST_FOR_A_LINE {
            break;
        }
    }
    fill
}

/// Returns the colour, or a stronger one when a ring with half of it would not be seen on the background.
fn strong_as_half(colour: [u8; 3], background: [u8; 3]) -> [u8; 3] {
    let end = if luminance(background) < luminance(colour) {
        [255; 3]
    } else {
        [0; 3]
    };
    let is_seen = |colour: &[u8; 3]| {
        contrast(mixed(background, *colour, 128), background) >= LEAST_FOR_A_LINE
    };
    let stronger = (0..=256).map(|parts| mixed(colour, end, parts));
    stronger.clone().find(is_seen).unwrap_or(end)
}

/// Returns the fill of a button while it is pressed. GPUI Kit has one for buttons with a fill and for those
/// without, and they can have a white and a black text.
fn between(colours: &ChosenColours) -> [u8; 3] {
    let fills = (LIGHT..256).map(|parts| mixed(colours.background, colours.text, parts));
    let worst =
        |fill: [u8; 3]| contrast(fill, colours.text).min(contrast(fill, colours.button_text));
    fills
        .max_by(|one, other| worst(*one).total_cmp(&worst(*other)))
        .unwrap_or(colours.button)
}

/// Returns the first colour with so many parts of 256 of the second one.
fn mixed(most: [u8; 3], some: [u8; 3], parts: u16) -> [u8; 3] {
    let ([red, green, blue], [some_red, some_green, some_blue]) = (most, some);
    let part = |most: u8, some: u8| {
        let all = (256 - parts) * u16::from(most) + parts * u16::from(some);
        u8::try_from(all >> 8).unwrap_or(u8::MAX)
    };
    [
        part(red, some_red),
        part(green, some_green),
        part(blue, some_blue),
    ]
}

/// Returns the contrast of two colours, from 1 to 21.
///
/// <https://www.w3.org/TR/WCAG22/#dfn-contrast-ratio>
fn contrast(one: [u8; 3], other: [u8; 3]) -> f32 {
    let (one, other) = (luminance(one), luminance(other));
    (one.max(other) + 0.05) / (one.min(other) + 0.05)
}

/// Returns how bright a colour is, from 0 to 1.
///
/// <https://www.w3.org/TR/WCAG22/#dfn-relative-luminance>
fn luminance(colour: [u8; 3]) -> f32 {
    let [red, green, blue] = colour.map(|part| {
        let part = f32::from(part) / 255.;
        if part <= 0.04045 {
            part / 12.92
        } else {
            ((part + 0.055) / 1.055).powf(2.4)
        }
    });
    0.0722_f32.mul_add(blue, 0.2126_f32.mul_add(red, 0.7152 * green))
}
