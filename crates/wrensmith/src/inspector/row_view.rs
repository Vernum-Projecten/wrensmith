// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! How one value looks: its name, its field and what stands beside them.

use gpui_kit::assets::IconName;
use gpui_kit::base::actions::Cancel;
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::button::Button;
use gpui_kit::component::input::{Escape, IndentInline, OutdentInline, Textarea};
use gpui_kit::component::label::Label;
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::select::Select;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme, Icon, Sizable, h_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, App, Context, Div, ElementId, InteractiveElement, IntoElement, ParentElement, Rems,
    SharedString, Stateful, StatefulInteractiveElement, Styled, Window, div, rems,
};

use super::colour_field::colour_field;
use super::content::{Field, MATERIAL, Part, Row, Shown as Words, Why};
use super::editing::{Editor, Key};
use super::fields::Choice;
use super::files::Gone;
use super::live::with_drag;
use super::number_field::Beside;
use super::view::foreign;
use super::{Inspector, texts};
use crate::language::Text;
use crate::pieces::{Flat, WithTip, muted, text, tip};
use crate::theme::TextSizes;

/// The room for the names of the values, in root sizes. "Thickness" fits on one line, and three numbers such as -156.01 fit
/// beside it in an inspector of the usual width.
const NAMES: f32 = 5.75;

/// The least room for a field. With less, it goes below its name.
const FIELD: f32 = 9.;

/// The least room for one of several numbers beside each other.
pub(super) const NUMBER: f32 = 4.;

/// The room between parts of a line.
const GAP: f32 = 0.25;

/// The room for the button that brings a value back. It is always there, so nothing moves when the button comes.
const BACK: f32 = 1.5;

/// The width of a list with long lines, which is wider than its field.
const LIST: f32 = 20.;

/// How far a value stands behind the one that it is in.
const STEP: f32 = 0.75;

/// So many steps leave room for the name itself.
const STEPS: u8 = 2;

impl Inspector {
    pub(super) fn draw_row(
        &self,
        part: &Part,
        row: &Row,
        window: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        let key = Key::of(row, 0);
        let of = if row.part == part.kind {
            ""
        } else {
            row.part.as_str()
        };
        let id = ElementId::from(SharedString::from(format!("value-{}{of}", row.whole_way())));
        // A part that is one value itself has no name of its own for that.
        let name = if row.label.is_empty() {
            foreign(&part.title)
        } else {
            foreign(&row.label)
        };
        let help = row.help.clone();
        let label = (!row.label.is_empty()).then(|| {
            Label::new(name.clone())
                .id("label")
                .min_w_0()
                // A bold name could need another line.
                .when(!row.is_changed, |label| {
                    label.text_color(cx.theme().muted_foreground)
                })
        });
        let label = div()
            .id("name")
            .flex_1()
            .min_w_0()
            .children(label)
            .when_some(help, |label, help| {
                label.tooltip(move |window, cx| tip(foreign(&help)).build(window, cx))
            });
        let label = match &row.field {
            Field::Number(_) => with_drag(&key, label, cx),
            _ => label.into_any_element(),
        };
        let inside = moved_in(row.depth);
        // Only the name moves in, so that all fields begin at the same line.
        let line = div().id(id).test_support().w_full();
        let switch = row
            .optional
            .as_ref()
            .map(|it| Self::switch_of(&key, &name, it.begins.is_none(), cx));
        if row.field == Field::Heading && switch.is_none() {
            return line.ps(inside, cx).child(label).into_any_element();
        }
        let field = self.field(&key, row, &name, window, cx);
        // Three numbers need the whole line in a narrow panel.
        let has_three = match &row.field {
            Field::Turn(_) => true,
            Field::Numbers(all) => all.len() > 2,
            _ => false,
        };
        // A part that is one value itself needs no name beside it.
        let has_name = !row.label.is_empty();
        let is_locked = matches!(row.field, Field::Locked { .. }) && switch.is_none();
        let back = (!is_locked).then(|| {
            div()
                .size(rems(BACK))
                .flex_shrink_0()
                .children(row.is_changed.then(|| back(&key, &name, cx)))
        });
        let (beside_name, behind) = if has_name { (back, None) } else { (None, back) };
        let least = if has_three {
            (NUMBER + GAP).mul_add(3., if has_name { 0. } else { BACK })
        } else {
            FIELD
        };
        let refusal = self.refusal(&key, cx);
        let colour_trouble = self.colour_trouble(row.file.as_deref());
        let colour_trouble = colour_trouble.filter(|_| refusal.is_none());
        line.child(
            h_flex()
                .flex_row_dir(cx)
                .flex_wrap()
                .w_full()
                .gap_1()
                .children(has_name.then(|| {
                    h_flex()
                        .flex_row_dir(cx)
                        .w(rems(NAMES))
                        .ps(inside, cx)
                        .flex_shrink_0()
                        .child(label)
                        .children(beside_name)
                }))
                .child(
                    h_flex()
                        .flex_row_dir(cx)
                        .min_w_0()
                        .flex_grow(1.)
                        .flex_shrink(1.)
                        .flex_basis(rems(least))
                        .gap_1()
                        .child(div().flex_1().min_w_0().child(field))
                        .children(switch)
                        .children(behind),
                ),
        )
        .children(refusal)
        .children(colour_trouble.map(|words| {
            text("colour-trouble", words)
                .text_small()
                .text_color(cx.theme().warning)
        }))
        .into_any_element()
    }

    fn field(
        &self,
        key: &Key,
        row: &Row,
        name: &SharedString,
        window: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        match &row.field {
            Field::Heading => div().into_any_element(),
            Field::NotSet => {
                muted("not-set", Text::new("inspector.not_set"), cx).into_any_element()
            }
            Field::Locked { shown, why } => {
                locked(shown, *why, self.is_gone(row.asset.as_deref()), cx)
            }
            Field::Switch(is_on) => {
                let key = key.clone();
                let turn = cx.listener(move |this, is_on: &bool, window, cx| {
                    this.set(&key, is_on.to_string(), window, cx);
                });
                h_flex()
                    .flex_row_dir(cx)
                    .child(
                        Switch::new("switch")
                            .checked(*is_on)
                            .accessibility_label(name.clone())
                            .on_change(move |is_on, window, cx| turn(is_on, window, cx)),
                    )
                    .into_any_element()
            }
            Field::Number(_) => {
                let beside = Beside {
                    letter: None,
                    unit: row.unit.as_deref(),
                    is_narrow: false,
                };
                self.number(key, name.clone(), beside, window, cx)
            }
            Field::Numbers(all) => {
                let unit = row.unit.as_deref();
                let all = all.iter().map(|(name, _)| texts::letter_of(name, unit));
                self.numbers(key, row, name, all, (window, cx))
            }
            Field::Range(..) => {
                let all = [Text::new("inspector.from"), Text::new("inspector.to")];
                let all = all.map(|word| SharedString::from(word).to_string());
                self.numbers(key, row, name, all.into_iter(), (window, cx))
            }
            Field::Turn(_) => {
                let all = ["X", "Y", "Z"].map(ToOwned::to_owned).into_iter();
                self.numbers(key, row, name, all, (window, cx))
            }
            Field::Text(_) | Field::Choice { .. } | Field::File { .. } | Field::Colour(_) => {
                let field = match self.editors.get(key) {
                    Some(Editor::Text { input, .. }) => left_with_tab(
                        Textarea::new(input)
                            .bg_field(cx)
                            .h(rems(3.5))
                            .aria_label(name.clone()),
                    ),
                    Some(Editor::Choice { select, all, .. }) => Select::new(select)
                        .id("choice")
                        .small()
                        .bg_field(cx)
                        .when(all.iter().any(Choice::says_more), |select| {
                            select.menu_width(rems(LIST))
                        })
                        .accessibility_label(name.clone())
                        .into_any_element(),
                    Some(Editor::File { select, lines, .. }) => {
                        let name = if self.is_gone(row.asset.as_deref()) {
                            Text::new("inspector.files.gone").with(&[("name", name)])
                        } else {
                            name.clone()
                        };
                        Select::new(select)
                            .id("file")
                            .small()
                            .bg_field(cx)
                            // A search hides the line of the value too.
                            .placeholder(if lines.now.is_empty() {
                                Text::new("inspector.files.none").into()
                            } else {
                                foreign(&lines.now)
                            })
                            .search_placeholder(Text::new("inspector.files.search"))
                            .menu_width(rems(LIST))
                            .accessibility_label(name)
                            .into_any_element()
                    }
                    Some(Editor::Colour { picker, .. }) => {
                        // Light goes through no simple shape.
                        let field = colour_field(picker, name, key.part != MATERIAL, cx);
                        return with_old_colour(key, field, cx);
                    }
                    _ => div().into_any_element(),
                };
                with_escape(key, div().id("field").w_full().child(field), cx)
            }
        }
    }

    /// The switch beside a value that can be missing.
    fn switch_of(
        key: &Key,
        name: &SharedString,
        is_on: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let key = key.clone();
        let turn = cx.listener(move |this, _: &bool, window, cx| this.switch(&key, window, cx));
        div().id("is-set").test_support().flex_shrink_0().child(
            Switch::new("switch")
                .checked(is_on)
                .accessibility_label(Text::new("inspector.is_set").with(&[("name", name)]))
                .on_change(move |is_on, window, cx| turn(is_on, window, cx)),
        )
    }

    /// Says why the last change of a field did not work.
    pub(super) fn refusal(&self, key: &Key, cx: &App) -> Option<impl IntoElement + use<>> {
        let refused = self.refused.as_ref()?;
        let is_here = refused.key.part == key.part && refused.key.way == key.way;
        is_here.then(|| {
            div()
                .id("refused")
                .test_support()
                .w_full()
                .text_small()
                .text_color(cx.theme().danger)
                .child(LiveRegion::new("words", refused.words.clone()).w_full())
        })
    }
}

/// The button that brings the value back with which the part starts.
fn back(key: &Key, name: &SharedString, cx: &Context<Inspector>) -> impl IntoElement + use<> {
    let words = Text::new("inspector.reset").with(&[("name", name)]);
    let key = key.clone();
    let reset = cx.listener(move |this, _, window, cx| this.reset(&key, window, cx));
    Button::new("reset")
        .flat(cx)
        .small()
        .icon(IconName::RotateCcw)
        .accessibility_label(words.clone())
        .with_tip(words)
        .on_click(reset)
}

/// Lets Tab and Shift+Tab leave a text with more than one line, as every other field. GPUI Kit types a tab there.
fn left_with_tab(field: impl IntoElement) -> AnyElement {
    div()
        .w_full()
        .child(field)
        .capture_action(|_: &IndentInline, window, cx| {
            window.focus_next(cx);
            cx.stop_propagation();
        })
        .capture_action(|_: &OutdentInline, window, cx| {
            window.focus_prev(cx);
            cx.stop_propagation();
        })
        .into_any_element()
}

/// Lets Escape bring the value back that was there before somebody typed.
pub(super) fn with_escape(key: &Key, field: Stateful<Div>, cx: &Context<Inspector>) -> AnyElement {
    let key = key.clone();
    field
        .test_support()
        .on_action(
            cx.listener(move |this: &mut Inspector, _: &Escape, window, cx| {
                this.refused = None;
                if !this.live_is_called_off(&key, window, cx) && !this.put_back(&key, window, cx) {
                    cx.propagate();
                }
                cx.notify();
            }),
        )
        .into_any_element()
}

/// Lets Escape close an open picker with the colour that was there before.
fn with_old_colour(key: &Key, field: impl IntoElement, cx: &Context<Inspector>) -> AnyElement {
    let (of_code, of_rest) = (key.clone(), key.clone());
    div()
        .id("field")
        .w_full()
        .child(field)
        .capture_action(
            cx.listener(move |this: &mut Inspector, _: &Escape, window, cx| {
                this.colour_stays(&of_code, window, cx);
            }),
        )
        .capture_action(
            cx.listener(move |this: &mut Inspector, _: &Cancel, window, cx| {
                this.colour_stays(&of_rest, window, cx);
            }),
        )
        .into_any_element()
}

/// Shows a value with a lock. The reason is in its tip, and a screen reader says it.
fn locked(shown: &Words, why: Why, is_gone: bool, cx: &App) -> AnyElement {
    let words = match shown {
        Words::Words(words) => foreign(words),
        Words::Many(count) => Text::new("inspector.many").count(*count, &[]),
        Words::Thing => Text::new("inspector.another_thing").into(),
        Words::Nothing => Text::new("inspector.no_value").into(),
        Words::OnlyInCode => Text::new("inspector.only_in_code").into(),
    };
    let reason = match why {
        Why::NoField => Text::new("inspector.locked.no_field"),
        Why::Air => Text::new("inspector.locked.air"),
        Why::List => Text::new("inspector.locked.list"),
        Why::Colour => Text::new("inspector.locked.colour"),
        Why::Material => Text::new("inspector.locked.material"),
        Why::NoText => Text::new("inspector.locked.no_text"),
        Why::NoNumber => Text::new("inspector.locked.no_number"),
        Why::ByGame => Text::new("inspector.locked.by_game"),
        Why::TooMuch => Text::new("inspector.locked.too_much"),
        Why::NoEngine => Text::new("inspector.no_engine"),
    };
    h_flex()
        .id("locked")
        .test_support()
        .flex_row_dir(cx)
        .w_full()
        .items_start()
        .gap_2()
        .aria_description(SharedString::from(reason))
        .tooltip(move |window, cx| tip(reason).build(window, cx))
        .child(if is_gone {
            // The reason is what a person looks for now, and not why the field is locked.
            let name = div().id("gone").flex_1().min_w_0();
            name.child(Gone { name: words }).into_any_element()
        } else {
            muted("value", words, cx)
                .flex_1()
                .font_family(cx.theme().mono_font_family.clone())
                .into_any_element()
        })
        .child(
            Icon::new(IconName::Lock)
                .xsmall()
                .mt(rems(0.25))
                .flex_shrink_0()
                .text_color(cx.theme().muted_foreground),
        )
        .into_any_element()
}

/// How far the name of a value stands behind the one that it is in.
fn moved_in(depth: usize) -> Rems {
    let steps = u8::try_from(depth).map_or(STEPS, |depth| depth.min(STEPS));
    rems(f32::from(steps) * STEP)
}
