// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The page "Updates": which version this is, whether the app looks for a new one by itself, and whether test versions count.

use std::time::SystemTime;

use gpui_kit::assets::IconName;
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::button::Button;
use gpui_kit::component::group_box::GroupBoxVariant;
use gpui_kit::component::label::Label;
use gpui_kit::component::setting::{SettingGroup, SettingItem, SettingPage};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme, StyledExt, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, rems,
};

use super::row::{Row, divided};
use crate::APP_NAME;
use crate::language::Text;
use crate::moments::{self, When};
use crate::pieces::{WithTip, button};
use crate::preferences::{self, Edit, Name};
use crate::updates::{self, CheckForUpdates};

pub(super) fn page(card: GroupBoxVariant, is_searching: bool) -> SettingPage {
    let looks = Row {
        setting: Name::Updates,
        id: "look-for-versions",
        name: Text::new("editor_settings.look_for_versions"),
        what: Some(Text::new("editor_settings.look_for_versions_what")),
        is_wide: false,
        is_divided: !is_searching,
    };
    let tests = Row {
        setting: Name::TestVersions,
        id: "test-versions",
        name: Text::new("editor_settings.test_versions"),
        what: Some(Text::new("editor_settings.test_versions_what")),
        ..looks
    };
    let version = line(
        "version",
        Text::new("editor_settings.this_version"),
        false,
        |_| format!("{APP_NAME} {}", updates::this_version()).into(),
        |cx| updates::update_button("update", updates::the(cx).read(cx)),
    );
    let checked = line(
        "last-checked",
        Text::new("editor_settings.last_checked"),
        !is_searching,
        |cx| match last_checked(cx) {
            Some(when) => updates::checked(when.words),
            None => Text::new("updates.checked.never").into(),
        },
        |cx| {
            let check = button("check-now", Text::new("editor_settings.check_now"));
            let check = match last_checked(cx) {
                Some(when) => {
                    let whole = Text::new("editor_settings.last_checked_at");
                    let whole = whole.with(&[("when", &when.full)]);
                    check.described(whole.clone()).with_tip(whole)
                }
                None => check,
            };
            Some(check.on_click(|_, window, cx| {
                window.dispatch_action(Box::new(CheckForUpdates), cx);
            }))
        },
    );
    let group = SettingGroup::new().variant(card);
    SettingPage::new(Text::new("editor_settings.updates"))
        .icon(IconName::ArrowDownToLine)
        .group(
            group
                .item(version)
                .item(looks.item(looks_by_itself))
                .item(tests.item(takes_test_versions))
                .item(checked),
        )
}

fn last_checked(cx: &mut App) -> Option<When> {
    let then = updates::the(cx).read(cx).last_checked()?;
    Some(moments::when_by_the_system(then, SystemTime::now(), cx))
}

fn looks_by_itself(cx: &App) -> AnyElement {
    Switch::new("updates-check")
        .accessibility_label(Text::new("editor_settings.look_for_versions"))
        .checked(preferences::current(cx).looks_for_updates())
        .on_change(|on, _, cx| preferences::change(Edit::Updates(*on), cx))
        .into_any_element()
}

fn takes_test_versions(cx: &App) -> AnyElement {
    Switch::new("updates-test-versions")
        .accessibility_label(Text::new("editor_settings.test_versions"))
        .checked(preferences::current(cx).takes_test_versions())
        .on_change(|on, _, cx| preferences::change(Edit::TestVersions(*on), cx))
        .into_any_element()
}

/// Makes a row that says something, with a button that can come and go.
fn line(
    id: &'static str,
    name: Text,
    is_divided: bool,
    says: impl Fn(&mut App) -> SharedString + 'static,
    act: impl Fn(&mut App) -> Option<Button> + 'static,
) -> SettingItem {
    SettingItem::render(move |_, _, cx| {
        let (says, act) = (says(cx), act(cx));
        let muted = cx.theme().muted_foreground;
        let words = v_flex()
            .min_w(rems(9.))
            .flex_1()
            .child(Label::new(name).id("name").font_semibold())
            .child(Label::new(says).id("what").text_color(muted));
        v_flex()
            .w_full()
            .when(is_divided, |this| divided(this, cx))
            .child(
                h_flex()
                    .id(id)
                    .test_support()
                    .role(Role::Group)
                    .aria_label(name)
                    .flex_row_dir(cx)
                    .flex_wrap()
                    .w_full()
                    .min_w_0()
                    .gap_3()
                    .child(words)
                    .children(act),
            )
    })
    .keywords([SharedString::from(name)])
    .id(id)
}
