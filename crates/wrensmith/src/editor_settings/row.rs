// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! One setting: its name, who chose its value, and the part that changes it.

use gpui_kit::assets::IconName;
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::button::Button;
use gpui_kit::component::label::Label;
use gpui_kit::component::setting::SettingItem;
use gpui_kit::component::{ActiveTheme, AxisExt, Icon, Sizable, StyledExt, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, Div, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, prelude::FluentBuilder, rems,
};

use crate::language::Text;
use crate::pieces::{button, button_with_icon};
use crate::preferences::{self, Edit, Name, NotUsed};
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
    /// It stands below another one, with a line between them.
    pub(super) is_divided: bool,
}

impl Row {
    /// Makes the row, which the search finds by its name and by what it says about itself.
    pub(super) fn item(self, part: impl Fn(&App) -> AnyElement + 'static) -> SettingItem {
        self.draw_with(part, |_| None)
    }

    /// Makes the same row with something below it, which says more about the value.
    pub(super) fn item_with(
        self,
        part: impl Fn(&App) -> AnyElement + 'static,
        more: impl Fn(&mut App) -> AnyElement + 'static,
    ) -> SettingItem {
        self.draw_with(part, move |cx| Some(more(cx)))
    }

    fn draw_with(
        self,
        part: impl Fn(&App) -> AnyElement + 'static,
        more: impl Fn(&mut App) -> Option<AnyElement> + 'static,
    ) -> SettingItem {
        let words = [Some(self.name), self.what].into_iter().flatten();
        SettingItem::render(move |options, _, cx| {
            let is_narrow = options.layout().is_vertical();
            let row = self.draw(part(cx), more(cx), is_narrow, cx);
            v_flex()
                .w_full()
                .when(self.is_divided, |this| divided(this, cx))
                .child(row)
        })
        .keywords(words.map(SharedString::from))
        .id(self.id)
    }

    fn draw(
        self,
        part: AnyElement,
        more: Option<AnyElement>,
        is_narrow: bool,
        cx: &App,
    ) -> impl IntoElement + use<> {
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
            .children(more)
            .children(below)
            .children(problem(self.setting, cx))
    }
}

/// Puts a line between a row and the one above it.
pub(super) fn divided(row: Div, cx: &App) -> Div {
    row.pt_4().border_t_1().border_color(cx.theme().border)
}

/// Returns the words for what counts when nobody chose anything, when it has a name.
fn usual(setting: Name) -> Option<SharedString> {
    let text = match setting {
        Name::Theme | Name::Language => Text::new("editor_settings.follow_system"),
        Name::Git | Name::Cargo | Name::Shortcuts => return None,
        Name::Contrast => Text::new("editor_settings.off"),
        Name::Size => Text::new("editor_settings.normal"),
    };
    Some(text.into())
}

/// Shows that the file has something for this setting that does not count, and two ways out.
fn problem(setting: Name, cx: &App) -> Option<AnyElement> {
    let problem = preferences::problem(setting, cx)?;
    let (title, use_usual) = if let Some(usual) = usual(setting) {
        let value = [("value", usual.as_str())];
        (
            Text::new("editor_settings.not_used").with(&value),
            Text::new("editor_settings.use_usual").with(&value),
        )
    } else {
        (
            Text::new("editor_settings.program_not_used").into(),
            Text::new("editor_settings.use_usual_program").into(),
        )
    };
    let title = if problem.says_what_is_used {
        problem.words.clone()
    } else {
        title
    };
    let use_usual = button("use-usual", use_usual).on_click(move |_, _, cx| {
        preferences::change(Edit::PutBack(setting), cx);
    });
    Some(warning(title, &problem, use_usual, cx))
}

/// Makes the box around such a problem, with what stands in the file.
pub(super) fn warning(
    title: SharedString,
    problem: &NotUsed,
    repair: Button,
    cx: &App,
) -> AnyElement {
    let warning = cx.theme().warning;
    let file = problem.file.clone();
    let show_file = button("show-file", Text::new("message.show_file"));
    let ways_out = h_flex()
        .flex_row_dir(cx)
        .flex_wrap()
        .gap_2()
        .child(show_file.on_click(move |_, _, cx| crate::messages::show_file(file.clone(), cx)))
        .child(repair);
    let icon = Icon::new(IconName::TriangleAlert)
        .small()
        .flex_shrink_0()
        .text_color(warning);
    let text = problem.text.clone().map(|text| {
        Label::new(text)
            .id("in-the-file")
            .font_family(cx.theme().mono_font_family.clone())
            .text_small()
            .min_w_0()
    });
    let words = v_flex()
        // It goes below the mark before it gets narrower than this, and never out of the box.
        .flex_grow(1.)
        .flex_shrink(1.)
        .flex_basis(rems(14.))
        .min_w_0()
        .child(Label::new(title).id("not-used"))
        .children(text);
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
    place.into_any_element()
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
