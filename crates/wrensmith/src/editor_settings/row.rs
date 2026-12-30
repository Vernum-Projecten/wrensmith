// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! One setting: its name, who chose its value, and the part that changes it.

use gpui_kit::assets::IconName;
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::label::Label;
use gpui_kit::component::setting::SettingItem;
use gpui_kit::component::{ActiveTheme, AxisExt, Icon, Sizable, StyledExt, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, Div, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, prelude::FluentBuilder, rems,
};

use crate::language::Text;
use crate::pieces::{button, button_with_icon};
use crate::preferences::{self, Edit, Name};
use crate::theme::TextSizes;

/// What stands around the part that changes a setting.
#[derive(Clone, Copy)]
pub(super) struct Row {
    pub(super) setting: Name,
    /// Tells the parts of the row apart from those of the others.
    pub(super) id: &'static str,
    pub(super) name: Text,
    pub(super) what: Option<Text>,
    /// The part needs the whole width, so it stands below the name.
    pub(super) is_wide: bool,
}

impl Row {
    /// Makes the row, which the search finds by its name and by what it says about itself.
    pub(super) fn item(self, part: impl Fn(&App) -> AnyElement + 'static) -> SettingItem {
        let words = [Some(self.name), self.what].into_iter().flatten();
        SettingItem::render(move |options, _, cx| {
            let is_narrow = options.layout().is_vertical();
            let is_first = options.item_ix() == 0;
            let row = self.draw(part(cx), is_narrow, cx);
            v_flex()
                .w_full()
                .when(!is_first, |this| divided(this, cx))
                .child(row)
        })
        .keywords(words.map(SharedString::from))
        .id(self.id)
    }

    fn draw(self, part: AnyElement, is_narrow: bool, cx: &App) -> impl IntoElement + use<> {
        let is_chosen = preferences::current(cx).is_chosen(self.setting);
        let muted = cx.theme().muted_foreground;
        let name = h_flex()
            .flex_row_dir(cx)
            .flex_wrap()
            .gap_x_2()
            .child(Label::new(self.name).id("name").min_w_0().font_semibold())
            .when(is_chosen, |this| {
                let words = Text::new("editor_settings.chosen_by_you");
                this.child(Label::new(words).id("source").min_w_0().text_color(muted))
            });
        let what = self.what;
        let what = what.map(|what| Label::new(what).id("what").text_color(muted));
        let words = v_flex().min_w(rems(9.)).flex_1().child(name).children(what);
        let put_back = is_chosen.then(|| {
            let setting = self.setting;
            let name = SharedString::from(self.name);
            let label = Text::new("editor_settings.put_back_name").with(&[("name", &name)]);
            let words = Text::new("editor_settings.put_back");
            button_with_icon("put-back", IconName::Undo2, words, cx)
                .accessibility_label(label)
                .flex_shrink_0()
                .on_click(move |_, _, cx| preferences::change(Edit::PutBack(setting), cx))
        });
        let (beside, below) = if self.is_wide || is_narrow {
            (None, Some(part))
        } else {
            (Some(part), None)
        };
        v_flex()
            .id(self.id)
            .test_support()
            .role(Role::Group)
            .aria_label(self.name)
            .w_full()
            .min_w_0()
            .gap_3()
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .flex_wrap()
                    .w_full()
                    .min_w_0()
                    .gap_3()
                    .child(words)
                    .children(put_back)
                    .children(beside),
            )
            .children(below)
            .children(problem(self.setting, cx))
    }
}

/// Puts a line between a row and the one above it.
fn divided(row: Div, cx: &App) -> Div {
    row.pt_4().border_t_1().border_color(cx.theme().border)
}

/// Returns what counts when nobody chose anything.
fn usual(setting: Name) -> SharedString {
    let text = match setting {
        Name::Theme | Name::Language => Text::new("editor_settings.follow_system"),
        Name::Contrast => Text::new("editor_settings.off"),
        Name::Size => Text::new("editor_settings.normal"),
    };
    text.into()
}

/// Shows that the file has something for this setting that does not count, and two ways out.
fn problem(setting: Name, cx: &App) -> Option<AnyElement> {
    let problem = preferences::problem(setting, cx)?;
    let warning = cx.theme().warning;
    let usual = usual(setting);
    let value = [("value", usual.as_str())];
    let used = Text::new("editor_settings.not_used").with(&value);
    let use_usual = Text::new("editor_settings.use_usual").with(&value);
    let show_file = button("show-file", Text::new("message.show_file"));
    let use_usual = button("use-usual", use_usual);
    let ways_out = h_flex()
        .flex_row_dir(cx)
        .flex_wrap()
        .gap_2()
        .child(show_file.on_click(move |_, _, cx| {
            crate::messages::show_file(problem.file.clone(), cx);
        }))
        .child(use_usual.on_click(move |_, _, cx| {
            preferences::change(Edit::PutBack(setting), cx);
        }));
    let icon = Icon::new(IconName::TriangleAlert)
        .small()
        .flex_shrink_0()
        .text_color(warning);
    let words = v_flex()
        .flex_1()
        .min_w(rems(14.))
        .when(!problem.says_what_is_used, |this| {
            this.child(Label::new(used).id("not-used"))
        })
        .child(Label::new(problem.words).id("needs").text_small());
    let place = h_flex()
        .id("problem")
        .test_support()
        .role(Role::Alert)
        .flex_row_dir(cx)
        .flex_wrap()
        .w_full()
        .min_w_0()
        .gap_3()
        .p_3()
        .bg(warning.opacity(0.1))
        .border_1()
        .border_color(warning)
        .rounded(cx.theme().radius);
    let place = place.child(icon).child(words).child(ways_out);
    Some(place.into_any_element())
}

/// Makes a row that says something and changes nothing.
pub(super) fn fact(id: &'static str, title: Text, name: Text, what: Text) -> SettingItem {
    SettingItem::render(move |_, _, cx| {
        let muted = cx.theme().muted_foreground;
        v_flex()
            .w_full()
            .min_w_0()
            .gap_4()
            .child(Label::new(title).id("title").font_semibold())
            .child(
                divided(v_flex(), cx)
                    .child(Label::new(name).id("name"))
                    .child(Label::new(what).id("what").text_color(muted)),
            )
    })
    .keywords([title, name, what].map(SharedString::from))
    .id(id)
}
