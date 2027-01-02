// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The colours of every theme are readable together, and GPUI Kit takes all of them (Q-18).

use std::collections::BTreeSet;

use gpui_kit::component::{ActiveTheme, Theme, ThemeConfig, ThemeMode, ThemeTokens};
use gpui_kit::{App, Hsla, Rgba, TestAppContext};
use wrensmith_desktop::look::{self as desktop, ChosenColours, SystemLook};

use super::palette::Palette;
use super::{
    Brightness, Contrast, Current, Family, InterfaceSize, Look, ROOT, SMALL, TINTS, colours,
    has_chosen_colours, is_strong, lacks_contrast, scale, set_look, system_has, tint, told,
};
use crate::pieces::under_the_mouse;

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
fn theme(palette: &Palette<'_>, contrast: Contrast, cx: &mut TestAppContext) -> Theme {
    cx.update(|cx| {
        if !cx.has_global::<Current>() {
            crate::start(cx);
        }
        for size in [100, 110, 100, 100] {
            set_look(look_of(palette, contrast, InterfaceSize::new(size)), cx);
        }
        cx.theme().clone()
    })
}

fn look_of(palette: &Palette<'_>, contrast: Contrast, size: InterfaceSize) -> Look {
    Look {
        brightness: if palette.dark {
            Brightness::Dark
        } else {
            Brightness::Light
        },
        contrast,
        size,
    }
}

/// GPUI Kit holds every colour twice, and the two have to stay the same.
#[gpui_kit::test]
fn the_colours_stay_the_same_however_often_the_look_changes(cx: &mut TestAppContext) {
    cx.update(crate::start);
    cx.update(|cx| {
        for (palette, contrast) in Palette::ALL {
            set_look(look_of(palette, contrast, InterfaceSize::NORMAL), cx);
            let first = cx.theme().clone();
            assert_eq!(first.list_active, colours::colour(palette.selection));
            for size in [100, 110, 110, 125, 100] {
                set_look(look_of(palette, contrast, InterfaceSize::new(size)), cx);
                let now = cx.theme();
                assert_eq!(now.colors, first.colors, "{} at {size}", palette.name);
                assert_eq!(now.tokens, first.tokens, "{} at {size}", palette.name);
                assert_eq!(now.tokens, ThemeTokens::from(&now.colors));
            }
        }
    });
}

/// A chosen row is the same blue in a list and in a menu, and the page that is open at the side is grey.
#[gpui_kit::test]
fn what_is_chosen_has_one_colour(cx: &mut TestAppContext) {
    for (palette, contrast) in Palette::ALL {
        let t = theme(palette, contrast, cx);
        assert_eq!(t.accent, t.list_active, "{}", palette.name);
        assert_ne!(t.sidebar_accent, t.list_active, "{}", palette.name);
    }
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
    pairs.extend(texts_of_buttons(t, field));
    pairs
}

fn texts_of_buttons(t: &Theme, field: Hsla) -> Vec<(&'static str, Hsla, Hsla)> {
    let mut pairs = vec![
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
        (
            "button that is on",
            t.secondary_foreground,
            t.secondary_active,
        ),
        ("list of the settings", t.secondary_foreground, field),
        (
            "button without a fill, pressed",
            t.secondary_foreground,
            t.button_active,
        ),
    ];
    for back in [t.tab_bar, t.title_bar, t.status_bar, t.background] {
        pairs.push(("button without a fill", t.secondary_foreground, back));
    }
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
        ("chosen tool", t.primary, t.popover),
        ("scroll bar", t.scrollbar_thumb, t.sidebar),
    ]
}

/// GPUI Kit draws the ring with half of its colour around each control, on everything that one stands on.
fn rings(t: &Theme) -> Vec<(&'static str, Hsla, Hsla)> {
    let grounds = [
        ("focus on content", t.background),
        ("focus at the side", t.sidebar),
        ("focus in a dialog", t.popover),
        ("focus in the title bar", t.title_bar),
        ("focus beside the tabs", t.tab_bar),
        ("focus in the bar at the bottom", t.status_bar),
    ];
    grounds
        .map(|(name, back)| (name, back.blend(t.ring.alpha(0.5)), back))
        .to_vec()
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
    for (palette, contrast) in Palette::ALL {
        let least = match contrast {
            Contrast::System | Contrast::Normal => 4.5,
            Contrast::Strong => 7.,
        };
        let theme = theme(palette, contrast, cx);
        let field = colours::colour(palette.field);
        let mut pairs = texts(&theme);
        pairs.push(("field of the designs", theme.foreground, field));
        pairs.push(("hint in a field", theme.muted_foreground, field));
        assert_contrast(palette.name, pairs, least);
    }
}

/// The shape says what a file or a thing is, and the colour only helps. Both have to be seen on every row.
#[gpui_kit::test]
fn the_colour_of_each_kind_is_seen_on_every_row(cx: &mut TestAppContext) {
    for (palette, contrast) in Palette::ALL {
        let t = theme(palette, contrast, cx);
        let families = [
            Family::Folders,
            Family::Lights,
            Family::Seen,
            Family::Heard,
            Family::Scenes,
            Family::Code,
            Family::Looks,
            Family::Others,
        ];
        let colours = families.map(|family| cx.update(|cx| family.colour(cx)));
        if contrast == Contrast::Strong {
            assert!(colours.iter().all(Option::is_none), "one colour for all");
            continue;
        }
        for (name, back) in [
            ("sidebar", t.sidebar),
            ("background", t.background),
            ("menu", t.popover),
            ("chosen row", t.list_active),
        ] {
            let colours = colours.iter().flatten();
            let pairs = colours.map(|colour| (name, *colour, back)).collect();
            assert_contrast(palette.name, pairs, 3.);
        }
    }
}

#[gpui_kit::test]
fn code_is_readable_on_the_editor_on_the_line_with_the_cursor_and_when_selected(
    cx: &mut TestAppContext,
) {
    for (palette, contrast) in Palette::ALL {
        let least = match contrast {
            Contrast::System | Contrast::Normal => 4.5,
            Contrast::Strong => 7.,
        };
        let theme = theme(palette, contrast, cx);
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

/// The contrast themes of Windows Server 2025, which are those of Windows 11, and then those of Windows Server 2022.
/// The last one is made up, and no colour of it can stand in for another one.
/// Read from their files in `C:\Windows\Resources\Ease of Access Themes` on 2027-01-01.
pub(crate) const THEMES_OF_WINDOWS: [(&str, ChosenColours); 9] = [
    (
        "Dusk",
        theirs(
            0x002D_3236,
            0x00FF_FFFF,
            0x0070_EBDE,
            0x00A6_A6A6,
            0x00A1_BFDE,
            0x0021_2D3B,
            0x002D_3236,
            0x00B6_F6F0,
        ),
    ),
    (
        "Night sky",
        theirs(
            0,
            0x00FF_FFFF,
            0x0080_80FF,
            0x00A6_A6A6,
            0x00D6_B4FD,
            0x002B_2B2B,
            0,
            0x00FF_EE32,
        ),
    ),
    (
        "Aquatic",
        theirs(
            0x0020_2020,
            0x00FF_FFFF,
            0x0075_E9FC,
            0x00A6_A6A6,
            0x008E_E3F0,
            0x0026_3B50,
            0x0020_2020,
            0x00FF_FFFF,
        ),
    ),
    (
        "Desert",
        theirs(
            0x00FF_FAEF,
            0x003D_3D3D,
            0x001C_5E75,
            0x0067_6767,
            0x0090_3909,
            0x00FF_F5E3,
            0x00FF_FAEF,
            0x0020_2020,
        ),
    ),
    (
        "2022, 1",
        theirs(
            0,
            0x00FF_FF00,
            0x0080_80FF,
            0x0000_FF00,
            0x0000_8000,
            0x00FF_FFFF,
            0,
            0x00FF_FFFF,
        ),
    ),
    (
        "2022, 2",
        theirs(
            0,
            0x0000_FF00,
            0x0080_80FF,
            0x00C0_C0C0,
            0x0000_00FF,
            0x00FF_FFFF,
            0,
            0x00FF_FFFF,
        ),
    ),
    (
        "2022, black",
        theirs(
            0,
            0x00FF_FFFF,
            0x00FF_FF00,
            0x003F_F23F,
            0x001A_EBFF,
            0,
            0,
            0x00FF_FFFF,
        ),
    ),
    (
        "2022, white",
        theirs(
            0x00FF_FFFF,
            0,
            0x0000_009F,
            0x0060_0000,
            0x0037_006E,
            0x00FF_FFFF,
            0x00FF_FFFF,
            0,
        ),
    ),
    (
        "all different",
        theirs(
            0,
            0x00FF_FFFF,
            0x0070_EBDE,
            0x00A6_A6A6,
            0x00FF_D700,
            0x0020_0040,
            0x00FF_FFFF,
            0,
        ),
    ),
];

#[expect(
    clippy::too_many_arguments,
    reason = "these are the eight colours that Windows has"
)]
const fn theirs(
    background: u32,
    text: u32,
    link: u32,
    disabled: u32,
    selection: u32,
    selected_text: u32,
    button: u32,
    button_text: u32,
) -> ChosenColours {
    ChosenColours {
        background: parts(background),
        text: parts(text),
        link: parts(link),
        disabled: parts(disabled),
        selection: parts(selection),
        selected_text: parts(selected_text),
        button: parts(button),
        button_text: parts(button_text),
    }
}

const fn parts(colour: u32) -> [u8; 3] {
    let [_, red, green, blue] = colour.to_be_bytes();
    [red, green, blue]
}

fn in_windows(contrast: desktop::Contrast) -> SystemLook {
    SystemLook {
        contrast,
        ..SystemLook::default()
    }
}

/// Blue is for a chosen row, and a contrast theme has to show the button as well as its menus allow.
#[gpui_kit::test]
fn a_flat_button_is_grey_under_the_mouse(cx: &mut TestAppContext) {
    for (palette, contrast) in Palette::ALL {
        let theme = theme(palette, contrast, cx);
        let fill = cx.update(|cx| under_the_mouse(cx));
        assert!(fill.s < 0.01 && fill.a > 0., "{}: {fill:?}", palette.name);
        assert_ne!(theme.background.blend(fill), theme.background);
    }
    for (name, colours) in THEMES_OF_WINDOWS {
        let (fill, back) = cx.update(|cx| {
            told(in_windows(desktop::Contrast::Chosen(colours)), cx);
            set_look(Look::default(), cx);
            (under_the_mouse(cx), cx.theme().background)
        });
        assert_contrast(name, vec![("button under the mouse", fill, back)], 1.3);
    }
}

#[gpui_kit::test]
fn every_contrast_theme_of_windows_is_readable(cx: &mut TestAppContext) {
    cx.update(crate::start);
    for (name, colours) in THEMES_OF_WINDOWS {
        let look = in_windows(desktop::Contrast::Chosen(colours));
        let theme = cx.update(|cx| {
            told(look, cx);
            cx.theme().clone()
        });
        // No field and no menu has a link in it, and `info` is the colour of a link.
        let mut texts = texts(&theme);
        texts.retain(|(part, front, _)| {
            !matches!(*part, "field" | "hover" | "menu item under the mouse")
                || *front != theme.link
        });
        assert_contrast(name, texts, 4.5);
        assert_contrast(name, shapes(&theme), 3.);
        assert_contrast(name, rings(&theme), 3.);
        assert_contrast(name, vec![("menu item", theme.accent, theme.popover)], 2.);
        let edges = [theme.background, theme.sidebar, theme.popover];
        let edges = edges.map(|back| ("edge", theme.border, back));
        assert_contrast(name, edges.to_vec(), 4.5);
        assert_contrast(
            name,
            vec![("chosen row", theme.list_active_border, theme.list_active)],
            3.,
        );
    }
}

#[gpui_kit::test]
fn the_contrast_follows_the_system_until_the_person_chooses(cx: &mut TestAppContext) {
    cx.update(crate::start);
    cx.update(|cx| {
        let (_, aquatic) = THEMES_OF_WINDOWS[2];
        let choose = |contrast, cx: &mut App| {
            let look = Look {
                contrast,
                ..Look::default()
            };
            set_look(look, cx);
        };
        assert!(!is_strong(cx) && !lacks_contrast(cx));
        told(in_windows(desktop::Contrast::Strong), cx);
        assert!(is_strong(cx) && !has_chosen_colours(cx));
        told(in_windows(desktop::Contrast::Chosen(aquatic)), cx);
        assert!(is_strong(cx) && has_chosen_colours(cx));
        assert_eq!(cx.theme().background, colours::colour("#202020"));
        choose(Contrast::Normal, cx);
        assert!(!is_strong(cx) && !has_chosen_colours(cx));
        choose(Contrast::Strong, cx);
        told(SystemLook::default(), cx);
        assert!(is_strong(cx) && !lacks_contrast(cx));
        choose(Contrast::System, cx);
        assert!(!is_strong(cx) && lacks_contrast(cx));
    });
}

/// GPUI says light for a dark Mac with more contrast, and macOS itself says dark.
#[gpui_kit::test]
fn what_the_system_says_counts_more_than_what_gpui_takes_it_for(cx: &mut TestAppContext) {
    cx.update(crate::start);
    cx.update(|cx| {
        system_has(ThemeMode::Light, cx);
        let dark = SystemLook {
            contrast: desktop::Contrast::Strong,
            brightness: Some(desktop::Brightness::Dark),
            text_size: Some(1.5),
            motion: None,
        };
        told(dark, cx);
        assert!(cx.theme().is_dark());
        assert!((f32::from(cx.theme().font_size) - ROOT * 1.5).abs() < 0.01);
    });
}

#[gpui_kit::test]
fn shapes_that_say_something_are_visible(cx: &mut TestAppContext) {
    for (palette, contrast) in Palette::ALL {
        let least = match contrast {
            Contrast::System | Contrast::Normal => 3.,
            Contrast::Strong => 4.5,
        };
        let theme = theme(palette, contrast, cx);
        assert_contrast(palette.name, shapes(&theme), least);
        // WCAG 2.2 asks for it of each part of the interface (1.4.11) and of the focus (2.4.13).
        assert_contrast(palette.name, rings(&theme), 3.);
    }
}

#[gpui_kit::test]
fn a_strong_theme_shows_every_edge(cx: &mut TestAppContext) {
    for (palette, contrast) in Palette::ALL {
        if contrast == Contrast::Strong {
            let theme = theme(palette, contrast, cx);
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
    for (palette, _) in Palette::ALL {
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
        (InterfaceSize::LARGEST, 1., 2.),
        (InterfaceSize::LARGEST, 1.25, 2.25),
        (normal, 2.25, 2.25),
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

/// A badge has small letters on its colour, in every theme.
#[gpui_kit::test]
fn the_letters_on_each_tint_can_be_read(cx: &mut TestAppContext) {
    for (palette, contrast_of_look) in Palette::ALL {
        theme(palette, contrast_of_look, cx);
        for place in 0..TINTS {
            let tint = cx.update(|cx| tint(place, cx));
            let found = contrast(tint.text, tint.fill);
            assert!(found >= 7., "{} has {found} at {place}", palette.name);
        }
    }
}
