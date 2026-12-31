// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The page "General": how the app looks, and its language.

use gpui_kit::assets::IconName;
use gpui_kit::base::LogicalStyledExt;
use gpui_kit::component::button::Button;
use gpui_kit::component::group_box::GroupBoxVariant;
use gpui_kit::component::label::Label;
use gpui_kit::component::menu::{DropdownMenu, PopupMenuItem};
use gpui_kit::component::radio::{Radio, RadioGroup};
use gpui_kit::component::setting::{SettingGroup, SettingPage};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme, h_flex, v_flex};
use gpui_kit::{
    Anchor, AnyElement, App, IntoElement, ParentElement, SharedString, Styled, div, rems,
};
use wrensmith_project::settings::{Contrast, Language, LanguageTag, TextSize, Theme};

use super::row::{Row, fact};
use crate::language::{self, Text};
use crate::preferences::{self, Edit, Name};
use crate::theme::{InterfaceSize, sample};

pub(super) fn page(card: GroupBoxVariant, is_searching: bool) -> SettingPage {
    let theme = Row {
        setting: Name::Theme,
        id: "theme",
        name: Text::new("editor_settings.theme"),
        what: None,
        is_wide: true,
        is_divided: false,
    };
    let strong = Row {
        setting: Name::Contrast,
        id: "contrast",
        name: Text::new("editor_settings.contrast"),
        what: Some(Text::new("editor_settings.contrast_what")),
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
    let look = SettingGroup::new()
        .variant(card)
        .item(theme.item(themes))
        .item(strong.item(contrast))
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
        .group(privacy)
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
fn themes(cx: &App) -> AnyElement {
    let now = preferences::current(cx).theme();
    let cards = THEMES.map(|(theme, id, name)| {
        let halves: &[bool] = match theme {
            Theme::Light => &[false],
            Theme::Dark => &[true],
            Theme::System => &[true, false],
        };
        let edge = if theme == now {
            cx.theme().ring
        } else {
            cx.theme().border
        };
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
    RadioGroup::horizontal("themes")
        .w_full()
        .flex_wrap()
        .gap_3()
        .selected_index(THEMES.iter().position(|(theme, ..)| *theme == now))
        .children(cards)
        .on_change(|place, _, cx| {
            if let Some((theme, ..)) = THEMES.get(*place) {
                preferences::change(Edit::Theme(*theme), cx);
            }
        })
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

fn contrast(cx: &App) -> AnyElement {
    Switch::new("strong-contrast")
        .accessibility_label(Text::new("editor_settings.contrast"))
        .checked(preferences::current(cx).contrast() == Contrast::Strong)
        .on_change(|on, _, cx| {
            let contrast = if *on {
                Contrast::Strong
            } else {
                Contrast::Normal
            };
            preferences::change(Edit::Contrast(contrast), cx);
        })
        .into_any_element()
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
    choice("sizes", name, size_words(now), choices.collect())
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
    choice("languages", name, now, choices)
}

/// Makes a button with a list, of which one is chosen.
fn choice(
    id: &'static str,
    name: Text,
    now: SharedString,
    choices: Vec<(SharedString, bool, Edit)>,
) -> AnyElement {
    let label = format!("{}: {now}", SharedString::from(name));
    Button::new(id)
        .outline()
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
