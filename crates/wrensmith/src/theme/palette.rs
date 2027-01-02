// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The colours of the four themes. Only this file and `chosen.rs` name colours.

#[cfg(test)]
use super::Contrast;

/// The colours of one theme, by what they are for.
#[derive(Clone, Copy, Debug)]
pub(super) struct Palette<'a> {
    pub(super) name: &'static str,
    pub(super) dark: bool,
    /// Behind the panels, behind a whole page, and behind tabs that are not in front.
    pub(super) window: &'a str,
    /// Panels, menus and dialogs.
    pub(super) panel: &'a str,
    /// The bars at the top and bottom, and the heads of tables.
    pub(super) header: &'a str,
    /// Where a person types or chooses.
    pub(super) field: &'a str,
    /// Behind choices that stand in one bar, of which one is chosen.
    pub(super) segments: &'a str,
    pub(super) editor: &'a str,
    /// The line with the cursor in the editor.
    pub(super) editor_line: &'a str,
    pub(super) button: &'a str,
    pub(super) button_hover: &'a str,
    pub(super) button_active: &'a str,
    pub(super) on_button: &'a str,
    /// Behind a button that has no fill of its own, under the mouse and when it is on. It has the normal text.
    pub(super) flat_hover: &'a str,
    pub(super) flat_active: &'a str,
    /// Behind the row under the mouse.
    pub(super) hover: &'a str,
    /// Behind the item of a menu that is chosen, and the text on it. Our own themes have the blue of a chosen row.
    pub(super) item: &'a str,
    pub(super) on_item: &'a str,
    /// Behind the chosen page in a bar at the side, and its text.
    pub(super) side_item: &'a str,
    pub(super) on_side_item: &'a str,
    /// Behind what stands out a little and has the normal text.
    pub(super) fill: &'a str,
    pub(super) border: &'a str,
    pub(super) text: &'a str,
    pub(super) muted: &'a str,
    /// The main action.
    pub(super) action: &'a str,
    pub(super) action_hover: &'a str,
    pub(super) action_active: &'a str,
    /// What is on, checked or filled.
    pub(super) accent: &'a str,
    pub(super) on_accent: &'a str,
    /// Lines that show a value or the focus, such as a slider.
    pub(super) mark: &'a str,
    /// What has the focus. GPUI Kit draws its ring with half of it, so it is stronger than the others.
    pub(super) focus: &'a str,
    /// Links, and words that belong to the selection.
    pub(super) accent_text: &'a str,
    pub(super) selection: &'a str,
    /// Around a chosen row.
    pub(super) selection_edge: &'a str,
    /// Behind selected text.
    pub(super) text_selection: &'a str,
    /// A switch that is off.
    pub(super) off: &'a str,
    /// The part of a switch that moves.
    pub(super) thumb: &'a str,
    pub(super) scrollbar: &'a str,
    pub(super) danger: &'a str,
    pub(super) success: &'a str,
    pub(super) warning: &'a str,
    /// Text on a fill of `danger`, `success`, `warning` or `accent_text`.
    pub(super) on_status: &'a str,
    /// Over the window behind a dialog.
    pub(super) overlay: &'a str,
    pub(super) code: Code<'a>,
}

/// The colours of code.
#[derive(Clone, Copy, Debug)]
pub(super) struct Code<'a> {
    pub(super) comment: &'a str,
    pub(super) keyword: &'a str,
    pub(super) type_name: &'a str,
    pub(super) function: &'a str,
    pub(super) number: &'a str,
    pub(super) string: &'a str,
}

/// The colours of the kinds of files and things in the themes without strong contrast. There the shape says it alone.
pub(super) struct Kinds {
    pub(super) folders: &'static str,
    pub(super) lights: &'static str,
    pub(super) seen: &'static str,
    pub(super) heard: &'static str,
    pub(super) scenes: &'static str,
    pub(super) code: &'static str,
    pub(super) looks: &'static str,
}

impl Kinds {
    pub(super) const fn of(dark: bool) -> &'static Self {
        if dark { &DARK_KINDS } else { &LIGHT_KINDS }
    }
}

const DARK_KINDS: Kinds = Kinds {
    folders: "#d6b26a",
    lights: "#fbbf24",
    seen: "#7dd3fc",
    heard: "#86efac",
    scenes: "#93c5fd",
    code: "#d68c5c",
    looks: "#c4b5fd",
};

const LIGHT_KINDS: Kinds = Kinds {
    folders: "#927036",
    lights: "#a16207",
    seen: "#0369a1",
    heard: "#15803d",
    scenes: "#1d4ed8",
    code: "#b4581f",
    looks: "#6d28d9",
};

impl Palette<'static> {
    /// Every palette of the app.
    #[cfg(test)]
    pub(super) const ALL: [(&'static Self, Contrast); 4] = [
        (&DARK, Contrast::Normal),
        (&LIGHT, Contrast::Normal),
        (&STRONG_DARK, Contrast::Strong),
        (&STRONG_LIGHT, Contrast::Strong),
    ];

    /// Returns the one for these choices.
    pub(super) const fn of(dark: bool, is_strong: bool) -> &'static Self {
        match (dark, is_strong) {
            (true, false) => &DARK,
            (false, false) => &LIGHT,
            (true, true) => &STRONG_DARK,
            (false, true) => &STRONG_LIGHT,
        }
    }
}

const DARK: Palette<'static> = Palette {
    name: "Wrensmith Dark",
    dark: true,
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
    on_button: "#f5f5f5",
    flat_hover: "#333333",
    flat_active: "#404040",
    hover: "#262626",
    item: "#1d3963",
    on_item: "#f5f5f5",
    side_item: "#262626",
    on_side_item: "#f5f5f5",
    fill: "#262626",
    border: "#2e2e2e",
    text: "#f5f5f5",
    muted: "#a3a3a3",
    action: "#1d4ed8",
    action_hover: "#2563eb",
    action_active: "#1e40af",
    accent: "#2563eb",
    on_accent: "#ffffff",
    mark: "#3b82f6",
    focus: "#93c5fd",
    accent_text: "#93c5fd",
    selection: "#1d3963",
    selection_edge: "#1d3963",
    text_selection: "#1d3963",
    off: "#6b6b6b",
    thumb: "#ffffff",
    scrollbar: "#737373",
    danger: "#fa8080",
    success: "#4ade80",
    warning: "#fbbf24",
    on_status: "#0a0a0a",
    overlay: "#00000099",
    code: Code {
        comment: "#a3a3a3",
        keyword: "#c4b5fd",
        type_name: "#7dd3fc",
        function: "#93c5fd",
        number: "#fdba74",
        string: "#86efac",
    },
};

const LIGHT: Palette<'static> = Palette {
    name: "Wrensmith Light",
    dark: false,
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
    on_button: "#171717",
    flat_hover: "#dddddd",
    flat_active: "#d0d0d0",
    hover: "#ececec",
    item: "#d2e2fa",
    on_item: "#171717",
    side_item: "#ececec",
    on_side_item: "#171717",
    fill: "#ececec",
    border: "#dbdbdb",
    text: "#171717",
    muted: "#525252",
    action: "#1d4ed8",
    action_hover: "#1e40af",
    action_active: "#1e3a8a",
    accent: "#2563eb",
    on_accent: "#ffffff",
    mark: "#2563eb",
    focus: "#111c44",
    accent_text: "#1d4ed8",
    selection: "#d2e2fa",
    selection_edge: "#d2e2fa",
    text_selection: "#bdd7fb",
    off: "#858585",
    thumb: "#ffffff",
    scrollbar: "#8f8f8f",
    danger: "#a91919",
    success: "#166534",
    warning: "#92400e",
    on_status: "#ffffff",
    overlay: "#00000066",
    code: Code {
        comment: "#595959",
        keyword: "#6d28d9",
        type_name: "#075985",
        function: "#1d4ed8",
        number: "#9a3412",
        string: "#166534",
    },
};

const STRONG_DARK: Palette<'static> = Palette {
    name: "Wrensmith Dark, strong contrast",
    dark: true,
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
    on_button: "#ffffff",
    flat_hover: "#333333",
    flat_active: "#4d4d4d",
    hover: "#363636",
    item: "#1b3079",
    on_item: "#ffffff",
    side_item: "#1a1a1a",
    on_side_item: "#ffffff",
    fill: "#1a1a1a",
    border: "#b3b3b3",
    text: "#ffffff",
    muted: "#e0e0e0",
    action: "#ffff00",
    action_hover: "#ffff80",
    action_active: "#d9d900",
    accent: "#ffff00",
    on_accent: "#000000",
    mark: "#ffff00",
    focus: "#ffff00",
    accent_text: "#bfdbfe",
    selection: "#1b3079",
    selection_edge: "#b3b3b3",
    text_selection: "#1b3079",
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

const STRONG_LIGHT: Palette<'static> = Palette {
    name: "Wrensmith Light, strong contrast",
    dark: false,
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
    on_button: "#000000",
    flat_hover: "#e0e0e0",
    flat_active: "#d0d0d0",
    hover: "#d6d6d6",
    item: "#b9d8fd",
    on_item: "#000000",
    side_item: "#f0f0f0",
    on_side_item: "#000000",
    fill: "#f0f0f0",
    border: "#4d4d4d",
    text: "#000000",
    muted: "#333333",
    action: "#1e3a8a",
    action_hover: "#1e40af",
    action_active: "#172554",
    accent: "#1e3a8a",
    on_accent: "#ffffff",
    mark: "#1e3a8a",
    focus: "#111c44",
    accent_text: "#1e3a8a",
    selection: "#b9d8fd",
    selection_edge: "#4d4d4d",
    text_selection: "#d1e5fe",
    off: "#666666",
    thumb: "#ffffff",
    scrollbar: "#4d4d4d",
    danger: "#850000",
    success: "#114a28",
    warning: "#613000",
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
