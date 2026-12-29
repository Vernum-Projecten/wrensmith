// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Gives a palette to GPUI Kit, under the names that its components read.

use std::rc::Rc;

use gpui_kit::Hsla;
use gpui_kit::component::{Colorize, Theme, ThemeConfig, ThemeTokens};
use serde_json::{Value, json};

use super::Contrast;
use super::palette::Palette;

/// Puts the colours of a palette in the theme.
pub(super) fn apply(palette: &Palette, theme: &mut Theme) {
    theme.apply_config(&Rc::new(config(palette)));
    // GPUI Kit makes the colour of a selected row at most a fifth visible when it reads a
    // theme. The designs fill the row, so these are set after it.
    let selection = colour(palette.selection);
    theme.list_active = selection;
    theme.table_active = selection;
    // The outline of a selected row shows in the strong themes only. Elsewhere the fill says it.
    let outline = match palette.contrast {
        Contrast::Normal => selection,
        Contrast::Strong => colour(palette.border),
    };
    theme.list_active_border = outline;
    theme.table_active_border = outline;
    // A theme holds every colour twice. When a colour stays the same and its copy does not,
    // `Theme::update` takes the copy, which here is still the faint one.
    theme.tokens = ThemeTokens::from(&theme.colors);
}

#[expect(
    clippy::disallowed_methods,
    clippy::expect_used,
    reason = "this reads the palette, and a test reads every colour of every palette"
)]
pub(super) fn colour(hex: &str) -> Hsla {
    Hsla::parse_hex(hex).expect("a colour of the palette is written well")
}

#[expect(
    clippy::expect_used,
    reason = "the names are the same for every palette, and a test makes all four"
)]
fn config(palette: &Palette) -> ThemeConfig {
    serde_json::from_value(values(palette)).expect("GPUI Kit knows the form of the theme")
}

/// Returns the theme in the form of a theme file of GPUI Kit.
pub(super) fn values(palette: &Palette) -> Value {
    json!({
        "name": palette.name,
        "mode": if palette.dark { "dark" } else { "light" },
        "colors": colours(palette),
        "highlight": code(palette),
    })
}

/// The names of GPUI Kit for each colour. What is not here follows from these.
fn colours(p: &Palette) -> Value {
    let clear = format!("{}00", p.panel);
    let mut all = json!({
        "background": p.panel,
        "foreground": p.text,
        "border": p.border,
        "window.border": p.border,
        "input.border": p.border,
        "muted.background": p.button,
        "muted.foreground": p.muted,
        "caret": p.text,
        "ring": p.mark,
        "selection.background": p.text_selection,
        "overlay": p.overlay,
        "skeleton.background": p.button,
        "accent.background": p.hover,
        "accent.foreground": p.text,

        "primary.background": p.accent,
        "primary.hover.background": p.action_hover,
        "primary.active.background": p.action_active,
        "primary.foreground": p.on_accent,
        "secondary.background": p.button,
        "secondary.hover.background": p.button_hover,
        "secondary.active.background": p.button_active,
        "secondary.foreground": p.text,

        "link": p.accent_text,
        "link.hover": p.accent_text,
        "link.active": p.accent_text,
        "progress.bar.background": p.mark,
        "slider.background": p.mark,
        "slider.thumb.background": p.mark,
        "switch.background": p.off,
        "switch.thumb.background": p.thumb,
        "scrollbar.background": clear,
        "scrollbar.thumb.background": p.scrollbar,
        "scrollbar.thumb.hover.background": p.muted,
        "drag.border": p.mark,
        "drop_target.background": format!("{}40", p.mark),
    });
    merge(&mut all, buttons(p));
    merge(&mut all, surfaces(p));
    merge(&mut all, statuses(p));
    all
}

fn buttons(p: &Palette) -> Value {
    json!({
        "button.background": p.button,
        "button.hover.background": p.button_hover,
        "button.active.background": p.button_active,
        "button.foreground": p.text,
        "button.primary.background": p.action,
        "button.primary.hover.background": p.action_hover,
        "button.primary.active.background": p.action_active,
        "button.primary.foreground": p.on_accent,
        "button.secondary.background": p.button,
        "button.secondary.hover.background": p.button_hover,
        "button.secondary.active.background": p.button_active,
        "button.secondary.foreground": p.text,
        "button.danger.background": format!("{}1f", p.danger),
        "button.danger.hover.background": format!("{}29", p.danger),
        "button.danger.active.background": format!("{}1f", p.danger),
        "button.danger.foreground": p.danger,
    })
}

fn surfaces(p: &Palette) -> Value {
    json!({
        "popover.background": p.panel,
        "popover.foreground": p.text,
        "accordion.background": p.panel,
        "group_box.background": p.panel,
        "group_box.foreground": p.text,
        "description_list.label.background": p.header,
        "description_list.label.foreground": p.muted,

        "title_bar.background": p.header,
        "title_bar.border": p.border,
        "status_bar.background": p.header,
        "status_bar.border": p.border,

        "sidebar.background": p.panel,
        "sidebar.foreground": p.text,
        "sidebar.border": p.border,
        "sidebar.accent.background": p.button,
        "sidebar.accent.foreground": p.text,
        "sidebar.primary.background": p.accent,
        "sidebar.primary.foreground": p.on_accent,

        "tab_bar.background": p.window,
        "tab_bar.segmented.background": p.segments,
        "tab.background": p.window,
        "tab.foreground": p.muted,
        "tab.active.background": p.panel,
        "tab.active.foreground": p.text,

        "list.background": p.panel,
        "list.even.background": p.panel,
        "list.head.background": p.header,
        "list.hover.background": p.hover,
        "list.highlight.foreground": p.accent_text,
        "table.background": p.panel,
        "table.even.background": p.panel,
        "table.head.background": p.header,
        "table.head.foreground": p.muted,
        "table.foot.background": p.header,
        "table.foot.foreground": p.muted,
        "table.hover.background": p.hover,
        "table.row.border": p.border,
    })
}

fn statuses(p: &Palette) -> Value {
    json!({
        "danger.background": p.danger,
        "danger.foreground": p.on_status,
        "success.background": p.success,
        "success.foreground": p.on_status,
        "warning.background": p.warning,
        "warning.foreground": p.on_status,
        "info.background": p.accent_text,
        "info.foreground": p.on_status,

        "base.red": p.danger,
        "base.green": p.success,
        "base.yellow": p.warning,
        "base.blue": p.accent_text,
        "base.magenta": p.code.keyword,
        "base.cyan": p.code.type_name,
        "chart.1": p.mark,
        "chart.2": p.success,
        "chart.3": p.warning,
        "chart.4": p.code.keyword,
        "chart.5": p.code.type_name,
        "chart.bullish": p.success,
        "chart.bearish": p.danger,
        "chart.grid": p.border,
    })
}

/// Errors, warnings and changed lines take their colours from the names under `base`.
fn code(p: &Palette) -> Value {
    json!({
        "editor.background": p.editor,
        "editor.foreground": p.text,
        "editor.active_line.background": p.editor_line,
        "editor.line_number": p.code.comment,
        "editor.active_line_number": p.text,
        "editor.invisible": p.code.comment,
        "syntax": syntax(p),
    })
}

fn syntax(p: &Palette) -> Value {
    let plain = json!({ "color": p.text });
    let comment = json!({ "color": p.code.comment });
    let keyword = json!({ "color": p.code.keyword });
    let type_name = json!({ "color": p.code.type_name });
    let function = json!({ "color": p.code.function });
    let number = json!({ "color": p.code.number });
    let string = json!({ "color": p.code.string });
    json!({
            "attribute": comment,
            "boolean": number,
            "comment": comment,
            "constant": number,
            "constructor": type_name,
            "embedded": plain,
            "emphasis": { "font_style": "italic" },
            "emphasis.strong": { "font_weight": 700 },
            "enum": type_name,
            "function": function,
            "keyword": keyword,
            "label": keyword,
            "link_text": function,
            "link_uri": function,
            "number": number,
            "operator": plain,
            "property": plain,
            "punctuation": plain,
            "string": string,
            "string.escape": number,
            "string.regex": string,
            "string.special": string,
            "tag": keyword,
            "text.code.span": string,
            "text.literal": string,
            "title": function,
            "type": type_name,
            "variable": plain,
            "variable.special": keyword,
            "variant": type_name,
    })
}

fn merge(all: &mut Value, more: Value) {
    if let (Value::Object(all), Value::Object(more)) = (all, more) {
        all.extend(more);
    }
}
