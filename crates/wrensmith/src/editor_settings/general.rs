// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The page "General": how the app looks, its language, and how the camera of the 3D view turns.

use gpui_kit::assets::IconName;
use gpui_kit::base::LogicalStyledExt;
use gpui_kit::component::button::{Button, ButtonVariant, ButtonVariants as _};
use gpui_kit::component::group_box::GroupBoxVariant;
use gpui_kit::component::label::Label;
use gpui_kit::component::menu::{DropdownMenu, PopupMenuItem};
use gpui_kit::component::radio::{Radio, RadioGroup};
use gpui_kit::component::setting::{SettingGroup, SettingPage};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme, Icon, Sizable, h_flex, v_flex};
use gpui_kit::{
    Anchor, AnyElement, App, IntoElement, ParentElement, SharedString, Styled, div, rems,
};
use wrensmith_project::settings::{Contrast, Language, LanguageTag, TextSize, Theme};

use super::row::{Row, fact};
use crate::language::{self, Text};
use crate::preferences::{self, Edit, Name};
use crate::theme::{
    InterfaceSize, TextSizes as _, edge_of_card, has_chosen_colours, lacks_contrast, sample,
};

pub(super) fn page(card: GroupBoxVariant, is_searching: bool, cx: &App) -> SettingPage {
    let theme = Row {
        setting: Name::Theme,
        id: "theme",
        name: Text::new("editor_settings.theme"),
        what: None,
        is_wide: true,
        is_divided: false,
    };
    let strength = Row {
        setting: Name::Contrast,
        id: "contrast",
        name: Text::new("editor_settings.contrast"),
        what: Some(about_contrast(cx)),
        is_wide: false,
        is_divided: !is_searching,
    };
    let text_size = Row {
        setting: Name::Size,
        id: "text-size",
        name: Text::new("editor_settings.text_size"),
        what: Some(Text::new("editor_settings.text_size_what")),
        is_wide: false,
        is_divided: !is_searching,
    };
    let language = Row {
        setting: Name::Language,
        id: "language",
        name: Text::new("editor_settings.language"),
        what: Some(Text::new("editor_settings.language_what")),
        is_wide: false,
        is_divided: !is_searching,
    };
    let up_is_down = Row {
        setting: Name::UpIsDown,
        id: "up-is-down",
        name: Text::new("editor_settings.up_is_down"),
        what: Some(Text::new("editor_settings.up_is_down_what")),
        is_wide: false,
        is_divided: false,
    };
    let view = SettingGroup::new()
        .variant(card)
        .item(up_is_down.item(turns_around));
    let look = SettingGroup::new()
        .variant(card)
        .item(theme.item(themes))
        .item(strength.item(contrast))
        .item(text_size.item(sizes))
        .item(language.item(languages));
    let privacy = SettingGroup::new().variant(card).item(fact(
        "usage-data",
        Text::new("editor_settings.privacy"),
        Text::new("editor_settings.usage_data"),
        Text::new("editor_settings.usage_data_what"),
    ));
    SettingPage::new(Text::new("editor_settings.general"))
        .icon(IconName::SlidersHorizontal)
        .group(look)
        .group(view)
        .group(privacy)
}

fn turns_around(cx: &App) -> AnyElement {
    Switch::new("turns-around")
        .accessibility_label(Text::new("editor_settings.up_is_down"))
        .checked(preferences::current(cx).up_is_down)
        .on_change(|on, _, cx| preferences::change(Edit::UpIsDown(*on), cx))
        .into_any_element()
}

const THEMES: [(Theme, &str, Text); 3] = [
    (
        Theme::System,
        "theme-system",
        Text::new("editor_settings.follow_system"),
    ),
    (Theme::Light, "theme-light", Text::new("menu.view.light")),
    (Theme::Dark, "theme-dark", Text::new("menu.view.dark")),
];

/// Shows each theme as a small picture of a window.
#[expect(
    clippy::disallowed_methods,
    reason = "the line below the themes says why they are off"
)]
fn themes(cx: &App) -> AnyElement {
    let now = preferences::current(cx).theme();
    let cards = THEMES.map(|(theme, id, name)| {
        let halves: &[bool] = match theme {
            Theme::Light => &[false],
            Theme::Dark => &[true],
            Theme::System => &[true, false],
        };
        let edge = edge_of_card(theme == now, cx);
        let picture = h_flex()
            .w_full()
            .h(rems(4.))
            .overflow_hidden()
            .border_1()
            .border_color(cx.theme().border)
            .children(halves.iter().map(|dark| half(*dark, cx)));
        Radio::new(id)
            .accessibility_label(name)
            .w(rems(11.))
            .max_w_full()
            .p_2()
            .border_1()
            .border_color(edge)
            .rounded(cx.theme().radius_lg)
            .child(
                v_flex()
                    .w_0()
                    .min_w_full()
                    .gap_2()
                    .child(Label::new(name))
                    .child(picture),
            )
    });
    let is_off = has_chosen_colours(cx);
    let group = RadioGroup::horizontal("themes")
        .disabled(is_off)
        .w_full()
        .flex_wrap()
        .gap_3()
        .selected_index(THEMES.iter().position(|(theme, ..)| *theme == now))
        .children(cards)
        .on_change(|place, _, cx| {
            if let Some((theme, ..)) = THEMES.get(*place) {
                preferences::change(Edit::Theme(*theme), cx);
            }
        });
    let why = is_off.then(|| {
        h_flex()
            .flex_row_dir(cx)
            .gap_2()
            .child(Icon::new(IconName::TriangleAlert).small().flex_shrink_0())
            .child(Label::new(Text::new("editor_settings.themes_are_off")).id("themes-are-off"))
    });
    v_flex()
        .w_full()
        .gap_3()
        .child(group)
        .children(why)
        .into_any_element()
}

/// Draws a window in the dark or the light theme, or the half of one.
fn half(dark: bool, cx: &App) -> impl IntoElement + use<> {
    let sample = sample(dark, cx);
    let action = div().w_1_2().h(rems(0.5)).rounded_full().bg(sample.accent);
    h_flex()
        .flex_row_dir(cx)
        .flex_1()
        .h_full()
        .bg(sample.panel)
        .child(div().w_1_4().h_full().bg(sample.window))
        .child(div().flex_1().h_full().p_2().child(action))
}

const CONTRASTS: [(Contrast, Text); 3] = [
    (Contrast::System, Text::new("editor_settings.as_the_system")),
    (Contrast::Normal, Text::new("editor_settings.normal")),
    (Contrast::Strong, Text::new("editor_settings.strong")),
];

fn contrast(cx: &App) -> AnyElement {
    let now = preferences::current(cx).contrast();
    let mut shown = SharedString::default();
    let mut choices = Vec::new();
    for (contrast, name) in CONTRASTS {
        let name = SharedString::from(name);
        if contrast == now {
            shown = name.clone();
        }
        choices.push((name, contrast == now, Edit::Contrast(contrast)));
    }
    let name = Text::new("editor_settings.contrast");
    choice("contrasts", name, shown, choices, cx)
}

/// Returns what stands below the name. It says when the system decides, and when it can not.
fn about_contrast(cx: &App) -> Text {
    if has_chosen_colours(cx) {
        Text::new("editor_settings.contrast_of_windows")
    } else if lacks_contrast(cx) {
        Text::new("editor_settings.contrast_unknown")
    } else {
        Text::new("editor_settings.contrast_what")
    }
}

fn sizes(cx: &App) -> AnyElement {
    let now = preferences::current(cx).size().percent();
    let steps = InterfaceSize::STEPS.map(InterfaceSize::percent);
    let steps = steps.into_iter().filter_map(TextSize::from_percent);
    let choices = steps.map(|size| {
        let percent = size.percent();
        (size_words(percent), percent == now, Edit::Size(size))
    });
    let name = Text::new("editor_settings.text_size");
    choice("sizes", name, size_words(now), choices.collect(), cx)
}

fn size_words(percent: u16) -> SharedString {
    let text = if percent == InterfaceSize::NORMAL.percent() {
        Text::new("editor_settings.size_normal")
    } else {
        Text::new("editor_settings.size")
    };
    text.with(&[("percent", &percent.to_string())])
}

/// Offers each language by its own name, so that a person finds theirs in any language.
fn languages(cx: &App) -> AnyElement {
    let asked = preferences::current(cx).language;
    let follows = asked == Language::System;
    let system = SharedString::from(Text::new("editor_settings.follow_system"));
    let current = language::current();
    let mut now = system.clone();
    let mut choices = vec![(system, follows, Edit::Language(Language::System))];
    let names = Text::new("language_name").in_every_language();
    for (tag, name) in language::known().into_iter().zip(names) {
        let is_now = !follows && tag == current;
        let name = SharedString::from(name);
        if is_now {
            now = name.clone();
        }
        if let Some(tag) = LanguageTag::new(&tag) {
            choices.push((name, is_now, Edit::Language(Language::Tag(tag))));
        }
    }
    let name = Text::new("editor_settings.language");
    choice("languages", name, now, choices, cx)
}

/// Makes a button with a list, of which one is chosen.
fn choice(
    id: &'static str,
    name: Text,
    now: SharedString,
    choices: Vec<(SharedString, bool, Edit)>,
    cx: &App,
) -> AnyElement {
    let label = format!("{}: {now}", SharedString::from(name));
    Button::new(id)
        // It looks like a field, so it has the text of one. Without this it has that of a filled button.
        .with_variant(ButtonVariant::Secondary)
        .outline()
        .bg_field(cx)
        .dropdown_caret(true)
        .accessibility_label(label)
        .label(now)
        .min_w(rems(11.))
        .max_w_full()
        .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
            choices.iter().fold(menu, |menu, (name, is_now, edit)| {
                let edit = edit.clone();
                let item = PopupMenuItem::new(name.clone()).checked(*is_now);
                menu.item(item.on_click(move |_, _, cx| preferences::change(edit.clone(), cx)))
            })
        })
        .into_any_element()
}
