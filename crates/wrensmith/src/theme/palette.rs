// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The colours of the four themes. This is the only file with colours in it.

use super::Contrast;

/// The colours of one theme, by what they are for.
#[derive(Clone, Copy, Debug)]
pub(super) struct Palette {
    pub(super) name: &'static str,
    pub(super) dark: bool,
    pub(super) contrast: Contrast,
    /// Behind the panels, behind a whole page, and behind tabs that are not in front.
    pub(super) window: &'static str,
    /// Panels, menus and dialogs.
    pub(super) panel: &'static str,
    /// The bars at the top and bottom, and the heads of tables.
    pub(super) header: &'static str,
    /// Where a person types or chooses.
    pub(super) field: &'static str,
    /// Behind choices that stand in one bar, of which one is chosen.
    pub(super) segments: &'static str,
    pub(super) editor: &'static str,
    /// The line with the cursor in the editor.
    pub(super) editor_line: &'static str,
    pub(super) button: &'static str,
    pub(super) button_hover: &'static str,
    pub(super) button_active: &'static str,
    /// Behind the row or the item under the mouse.
    pub(super) hover: &'static str,
    pub(super) border: &'static str,
    pub(super) text: &'static str,
    pub(super) muted: &'static str,
    /// The main action.
    pub(super) action: &'static str,
    pub(super) action_hover: &'static str,
    pub(super) action_active: &'static str,
    /// What is on, checked or filled.
    pub(super) accent: &'static str,
    pub(super) on_accent: &'static str,
    /// Lines that show a value or the focus, such as a slider.
    pub(super) mark: &'static str,
    /// Links, and words that belong to the selection.
    pub(super) accent_text: &'static str,
    pub(super) selection: &'static str,
    /// Behind selected text.
    pub(super) text_selection: &'static str,
    /// A switch that is off.
    pub(super) off: &'static str,
    /// The part of a switch that moves.
    pub(super) thumb: &'static str,
    pub(super) scrollbar: &'static str,
    pub(super) danger: &'static str,
    pub(super) success: &'static str,
    pub(super) warning: &'static str,
    /// Text on a fill of `danger`, `success`, `warning` or `accent_text`.
    pub(super) on_status: &'static str,
    /// Over the window behind a dialog.
    pub(super) overlay: &'static str,
    pub(super) code: Code,
}

/// The colours of code.
#[derive(Clone, Copy, Debug)]
pub(super) struct Code {
    pub(super) comment: &'static str,
    pub(super) keyword: &'static str,
    pub(super) type_name: &'static str,
    pub(super) function: &'static str,
    pub(super) number: &'static str,
    pub(super) string: &'static str,
}

impl Palette {
    /// Every palette of the app.
    #[cfg(test)]
    pub(super) const ALL: [&'static Self; 4] = [&DARK, &LIGHT, &STRONG_DARK, &STRONG_LIGHT];

    pub(super) fn of(dark: bool, contrast: Contrast) -> &'static Self {
        match (dark, contrast) {
            (true, Contrast::Normal) => &DARK,
            (false, Contrast::Normal) => &LIGHT,
            (true, Contrast::Strong) => &STRONG_DARK,
            (false, Contrast::Strong) => &STRONG_LIGHT,
        }
    }
}

const DARK: Palette = Palette {
    name: "Wrensmith Dark",
    dark: true,
    contrast: Contrast::Normal,
    window: "#0a0a0a",
    panel: "#171717",
    header: "#202020",
    field: "#0f0f0f",
    segments: "#0f0f0f",
    editor: "#121212",
    editor_line: "#16263e",
    button: "#262626",
    button_hover: "#333333",
    button_active: "#404040",
    hover: "#262626",
    border: "#2e2e2e",
    text: "#f5f5f5",
    muted: "#a3a3a3",
    action: "#1d4ed8",
    action_hover: "#2563eb",
    action_active: "#1e40af",
    accent: "#2563eb",
    on_accent: "#ffffff",
    mark: "#3b82f6",
    accent_text: "#93c5fd",
    selection: "#1d3963",
    text_selection: "#1e4b8f",
    off: "#6b6b6b",
    thumb: "#ffffff",
    scrollbar: "#737373",
    danger: "#f87171",
    success: "#4ade80",
    warning: "#fbbf24",
    on_status: "#0a0a0a",
    overlay: "#00000099",
    code: Code {
        comment: "#949494",
        keyword: "#c4b5fd",
        type_name: "#7dd3fc",
        function: "#93c5fd",
        number: "#fdba74",
        string: "#86efac",
    },
};

const LIGHT: Palette = Palette {
    name: "Wrensmith Light",
    dark: false,
    contrast: Contrast::Normal,
    window: "#e8e8e8",
    panel: "#ffffff",
    header: "#f3f3f3",
    field: "#f6f6f6",
    segments: "#e8e8e8",
    editor: "#ffffff",
    editor_line: "#e8f0fe",
    button: "#ececec",
    button_hover: "#dddddd",
    button_active: "#d0d0d0",
    hover: "#ececec",
    border: "#dbdbdb",
    text: "#171717",
    muted: "#525252",
    action: "#1d4ed8",
    action_hover: "#1e40af",
    action_active: "#1e3a8a",
    accent: "#2563eb",
    on_accent: "#ffffff",
    mark: "#2563eb",
    accent_text: "#1d4ed8",
    selection: "#d2e2fa",
    text_selection: "#b3d1fb",
    off: "#858585",
    thumb: "#ffffff",
    scrollbar: "#8f8f8f",
    danger: "#b91c1c",
    success: "#166534",
    warning: "#92400e",
    on_status: "#ffffff",
    overlay: "#00000066",
    code: Code {
        comment: "#5f5f5f",
        keyword: "#6d28d9",
        type_name: "#075985",
        function: "#1d4ed8",
        number: "#9a3412",
        string: "#166534",
    },
};

const STRONG_DARK: Palette = Palette {
    name: "Wrensmith Dark, strong contrast",
    dark: true,
    contrast: Contrast::Strong,
    window: "#000000",
    panel: "#000000",
    header: "#000000",
    field: "#000000",
    segments: "#404040",
    editor: "#000000",
    editor_line: "#1a1a1a",
    button: "#1a1a1a",
    button_hover: "#333333",
    button_active: "#4d4d4d",
    hover: "#404040",
    border: "#b3b3b3",
    text: "#ffffff",
    muted: "#e0e0e0",
    action: "#ffff00",
    action_hover: "#ffff80",
    action_active: "#d9d900",
    accent: "#ffff00",
    on_accent: "#000000",
    mark: "#ffff00",
    accent_text: "#bfdbfe",
    selection: "#1e3a8a",
    text_selection: "#1e3a8a",
    off: "#8c8c8c",
    thumb: "#000000",
    scrollbar: "#b3b3b3",
    danger: "#ffb3b3",
    success: "#86efac",
    warning: "#fde047",
    on_status: "#000000",
    overlay: "#000000b3",
    code: Code {
        comment: "#d4d4d4",
        keyword: "#ddd6fe",
        type_name: "#7dd3fc",
        function: "#bfdbfe",
        number: "#fdba74",
        string: "#86efac",
    },
};

const STRONG_LIGHT: Palette = Palette {
    name: "Wrensmith Light, strong contrast",
    dark: false,
    contrast: Contrast::Strong,
    window: "#ffffff",
    panel: "#ffffff",
    header: "#ffffff",
    field: "#ffffff",
    segments: "#d6d6d6",
    editor: "#ffffff",
    editor_line: "#ebebeb",
    button: "#f0f0f0",
    button_hover: "#e0e0e0",
    button_active: "#d0d0d0",
    hover: "#d6d6d6",
    border: "#4d4d4d",
    text: "#000000",
    muted: "#333333",
    action: "#1e3a8a",
    action_hover: "#1e40af",
    action_active: "#172554",
    accent: "#1e3a8a",
    on_accent: "#ffffff",
    mark: "#1e3a8a",
    accent_text: "#1e3a8a",
    selection: "#bfdbfe",
    text_selection: "#bfdbfe",
    off: "#666666",
    thumb: "#ffffff",
    scrollbar: "#4d4d4d",
    danger: "#8b0000",
    success: "#14532d",
    warning: "#663300",
    on_status: "#ffffff",
    overlay: "#00000080",
    code: Code {
        comment: "#404040",
        keyword: "#4c1d95",
        type_name: "#0c4a6e",
        function: "#1e3a8a",
        number: "#7c2d12",
        string: "#14532d",
    },
};
