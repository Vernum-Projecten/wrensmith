// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The colours of every theme are readable together, and GPUI Kit takes all of them (Q-18).

use std::collections::BTreeSet;

use gpui_kit::component::{ActiveTheme, Theme, ThemeConfig, ThemeMode, ThemeTokens};
use gpui_kit::{Hsla, Rgba, TestAppContext};

use super::palette::Palette;
use super::{
    Brightness, Contrast, Current, InterfaceSize, Look, ROOT, SMALL, colours, scale, set_look,
    system_has,
};

/// Returns how bright a colour is, from 0 to 1.
///
/// <https://www.w3.org/TR/WCAG22/#dfn-relative-luminance>
fn luminance(colour: Rgba) -> f32 {
    let part = |value: f32| {
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.0722_f32.mul_add(
        part(colour.b),
        0.2126_f32.mul_add(part(colour.r), 0.7152 * part(colour.g)),
    )
}

/// Returns the contrast of a colour on another, from 1 to 21.
///
/// <https://www.w3.org/TR/WCAG22/#dfn-contrast-ratio>
fn contrast(front: Hsla, back: Hsla) -> f32 {
    assert!(back.a > 0.99, "what is behind {back:?} is not known");
    let (front, back) = (luminance(back.blend(front).into()), luminance(back.into()));
    (front.max(back) + 0.05) / (front.min(back) + 0.05)
}

/// Returns the theme of the app after the person changed its size a few times.
fn theme(palette: &Palette, cx: &mut TestAppContext) -> Theme {
    cx.update(|cx| {
        if !cx.has_global::<Current>() {
            crate::start(cx);
        }
        for size in [100, 110, 100, 100] {
            set_look(look_of(palette, InterfaceSize::new(size)), cx);
        }
        cx.theme().clone()
    })
}

fn look_of(palette: &Palette, size: InterfaceSize) -> Look {
    Look {
        brightness: if palette.dark {
            Brightness::Dark
        } else {
            Brightness::Light
        },
        contrast: palette.contrast,
        size,
    }
}

/// GPUI Kit holds every colour twice, and the two have to stay the same.
#[gpui_kit::test]
fn the_colours_stay_the_same_however_often_the_look_changes(cx: &mut TestAppContext) {
    cx.update(crate::start);
    cx.update(|cx| {
        for palette in Palette::ALL {
            set_look(look_of(palette, InterfaceSize::NORMAL), cx);
            let first = cx.theme().clone();
            assert_eq!(first.list_active, colours::colour(palette.selection));
            for size in [100, 110, 110, 125, 100] {
                set_look(look_of(palette, InterfaceSize::new(size)), cx);
                let now = cx.theme();
                assert_eq!(now.colors, first.colors, "{} at {size}", palette.name);
                assert_eq!(now.tokens, first.tokens, "{} at {size}", palette.name);
                assert_eq!(now.tokens, ThemeTokens::from(&now.colors));
            }
        }
    });
}

/// Every text with everything that it stands on, as the components and our views use them.
fn texts(t: &Theme) -> Vec<(&'static str, Hsla, Hsla)> {
    let mut pairs = Vec::new();
    // What a field shows in the dark is mixed with what is behind it.
    let field = t.sidebar.blend(t.input_background());
    let surfaces = [
        ("content", t.background),
        ("window", t.tab_bar),
        ("panel", t.sidebar),
        ("header", t.title_bar),
        ("status bar", t.status_bar),
        ("table head", t.table_head),
        ("popover", t.popover),
        ("group", t.group_box),
        ("field", field),
        ("bar with choices", t.tab_bar_segmented),
        ("hover", t.accent),
        ("row under the mouse", t.list_hover),
        ("selected row", t.list_active),
        ("selected table row", t.table_active),
        ("muted fill", t.muted),
    ];
    for (name, back) in surfaces {
        pairs.push((name, t.foreground, back));
        pairs.push((name, t.muted_foreground, back));
        pairs.push((name, t.link, back));
    }
    for (name, back) in [
        ("content", t.background),
        ("panel", t.sidebar),
        ("popover", t.popover),
        ("status bar", t.status_bar),
        ("row under the mouse", t.list_hover),
        ("menu item under the mouse", t.accent),
        ("selected row", t.list_active),
        ("selected table row", t.table_active),
    ] {
        for status in [t.danger, t.success, t.warning, t.info] {
            pairs.push((name, status, back));
        }
    }
    pairs.extend([
        ("button", t.button_foreground, t.button),
        ("button, mouse", t.button_foreground, t.button_hover),
        ("button, pressed", t.button_foreground, t.button_active),
        ("main button", t.button_primary_foreground, t.button_primary),
        (
            "main button, mouse",
            t.button_primary_foreground,
            t.button_primary_hover,
        ),
        (
            "main button, pressed",
            t.button_primary_foreground,
            t.button_primary_active,
        ),
        (
            "second button",
            t.button_secondary_foreground,
            t.button_secondary,
        ),
        ("accent", t.primary_foreground, t.primary),
        ("danger", t.danger_foreground, t.danger),
        ("success", t.success_foreground, t.success),
        ("warning", t.warning_foreground, t.warning),
        ("info", t.info_foreground, t.info),
        (
            "sidebar item",
            t.sidebar_accent_foreground,
            t.sidebar_accent,
        ),
        ("tab", t.tab_foreground, t.tab),
        ("tab in front", t.tab_active_foreground, t.tab_active),
        ("menu item", t.accent_foreground, t.accent),
        ("found letters", t.list_highlight_foreground, t.colors.list),
        ("selected text", t.foreground, t.selection),
        ("selected small text", t.muted_foreground, t.selection),
        ("selected link", t.link, t.selection),
    ]);
    // GPUI Kit lays a thin layer of the same colour under the text of these buttons.
    for (name, front, back) in [
        ("delete button", t.button_danger_foreground, t.button_danger),
        (
            "delete button, mouse",
            t.button_danger_foreground,
            t.button_danger_hover,
        ),
        (
            "delete button, pressed",
            t.button_danger_foreground,
            t.button_danger_active,
        ),
    ] {
        for behind in [t.popover, t.sidebar, t.tab_bar] {
            pairs.push((name, front, behind.blend(back)));
        }
    }
    pairs
}

/// Lines and shapes that a person has to see to use the app.
fn shapes(t: &Theme) -> Vec<(&'static str, Hsla, Hsla)> {
    vec![
        ("focus on content", t.ring, t.background),
        ("focus on a panel", t.ring, t.sidebar),
        ("slider", t.slider_bar, t.sidebar),
        ("progress", t.progress_bar, t.sidebar),
        ("switch that is off", t.switch, t.sidebar),
        ("switch that is on", t.switch_thumb, t.primary),
        ("part of the switch", t.switch_thumb, t.switch),
        ("scroll bar", t.scrollbar_thumb, t.sidebar),
    ]
}

fn assert_contrast(theme: &str, pairs: Vec<(&'static str, Hsla, Hsla)>, least: f32) {
    let weak: Vec<_> = pairs
        .into_iter()
        .map(|(name, front, back)| (name, contrast(front, back), front.to_rgb(), back.to_rgb()))
        .filter(|(_, contrast, ..)| *contrast < least)
        .collect();
    assert!(weak.is_empty(), "{theme}, below {least}: {weak:#?}");
}

#[gpui_kit::test]
fn every_text_is_readable_on_everything_behind_it(cx: &mut TestAppContext) {
    for palette in Palette::ALL {
        let least = match palette.contrast {
            Contrast::Normal => 4.5,
            Contrast::Strong => 7.,
        };
        let theme = theme(palette, cx);
        let field = colours::colour(palette.field);
        let mut pairs = texts(&theme);
        pairs.push(("field of the designs", theme.foreground, field));
        pairs.push(("hint in a field", theme.muted_foreground, field));
        assert_contrast(palette.name, pairs, least);
    }
}

#[gpui_kit::test]
fn code_is_readable_on_the_editor_on_the_line_with_the_cursor_and_when_selected(
    cx: &mut TestAppContext,
) {
    for palette in Palette::ALL {
        let least = match palette.contrast {
            Contrast::Normal => 4.5,
            Contrast::Strong => 7.,
        };
        let theme = theme(palette, cx);
        let style = &theme.highlight_theme.style;
        let mut pairs = Vec::new();
        for back in [
            style.editor_background.unwrap(),
            style.editor_active_line.unwrap(),
            theme.selection,
        ] {
            for name in [
                "attribute",
                "comment",
                "constant",
                "enum",
                "function",
                "keyword",
                "number",
                "operator",
                "property",
                "punctuation",
                "string",
                "type",
                "variable",
                "variant",
            ] {
                let front = style.syntax.style(name).and_then(|style| style.color);
                pairs.push((name, front.unwrap(), back));
            }
            pairs.push(("line number", style.editor_line_number.unwrap(), back));
        }
        assert_contrast(palette.name, pairs, least);
    }
}

#[gpui_kit::test]
fn shapes_that_say_something_are_visible(cx: &mut TestAppContext) {
    for palette in Palette::ALL {
        let least = match palette.contrast {
            Contrast::Normal => 3.,
            Contrast::Strong => 4.5,
        };
        assert_contrast(palette.name, shapes(&theme(palette, cx)), least);
    }
}

#[gpui_kit::test]
fn a_strong_theme_shows_every_edge(cx: &mut TestAppContext) {
    for palette in Palette::ALL {
        if palette.contrast == Contrast::Strong {
            let theme = theme(palette, cx);
            let edges = [
                theme.background,
                theme.sidebar,
                theme.popover,
                theme.list_active,
            ]
            .map(|back| ("edge", theme.border, back));
            assert_contrast(palette.name, edges.to_vec(), 4.5);
        }
    }
}

/// GPUI Kit ignores a name or a colour that it cannot read, so nothing else would say it.
#[test]
fn gpui_kit_takes_every_name_and_colour() {
    fn names(value: &serde_json::Value, path: &str, all: &mut BTreeSet<String>) {
        match value {
            serde_json::Value::Object(parts) => {
                for (name, value) in parts {
                    names(value, &format!("{path}/{name}"), all);
                }
            }
            serde_json::Value::Null => {}
            _ => {
                all.insert(path.to_owned());
            }
        }
    }
    for palette in Palette::ALL {
        let asked = colours::values(palette);
        let taken: ThemeConfig = serde_json::from_value(asked.clone()).unwrap();
        let taken = serde_json::to_value(taken).unwrap();
        let (mut asked_names, mut taken_names) = (BTreeSet::new(), BTreeSet::new());
        names(&asked, "", &mut asked_names);
        names(&taken, "", &mut taken_names);
        let lost: Vec<_> = asked_names.difference(&taken_names).collect();
        assert!(lost.is_empty(), "{}: {lost:?}", palette.name);

        let colours = asked["colors"].as_object().unwrap();
        for (name, value) in colours {
            assert!(
                gpui_kit::component::try_parse_color(value.as_str().unwrap()).is_ok(),
                "{}: {name} is {value}",
                palette.name
            );
        }
    }
}

#[test]
fn the_text_of_the_system_makes_the_interface_larger_within_the_limits() {
    let normal = InterfaceSize::NORMAL;
    for (size, system, expected) in [
        (normal, 1., 1.),
        (normal, 1.25, 1.25),
        (InterfaceSize::LARGEST, 1.25, 2.),
        (InterfaceSize::SMALLEST, 0.5, 0.75),
    ] {
        assert!((scale(size, system) - expected).abs() < 0.001);
    }
}

#[test]
fn small_text_is_12_pixels_at_the_normal_size() {
    assert!((SMALL.0 * ROOT - 12.).abs() < 0.001);
}

#[gpui_kit::test]
fn the_app_follows_the_system_until_the_person_chooses(cx: &mut TestAppContext) {
    cx.update(crate::start);
    cx.update(|cx| {
        assert!(!cx.theme().is_dark());
        system_has(ThemeMode::Dark, cx);
        assert!(cx.theme().is_dark());

        let light = Look {
            brightness: Brightness::Light,
            ..Look::default()
        };
        set_look(light, cx);
        assert!(!cx.theme().is_dark());
        system_has(ThemeMode::Dark, cx);
        assert!(!cx.theme().is_dark());
    });
}
