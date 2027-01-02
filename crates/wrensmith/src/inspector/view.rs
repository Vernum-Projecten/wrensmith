// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! How the inspector looks.

use gpui_kit::assets::IconName;
use gpui_kit::base::actions::Cancel;
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::accordion::Accordion;
use gpui_kit::component::button::Button;
use gpui_kit::component::input::{
    Escape, IndentInline, Input, NumberInput, OutdentInline, Redo, Textarea, Undo,
};
use gpui_kit::component::label::Label;
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::select::Select;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme, Icon, Sizable, StyledExt, ThemeStyled, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, App, Context, Div, ElementId, Focusable, InteractiveElement, IntoElement,
    ParentElement, Pixels, Render, SharedString, Stateful, StatefulInteractiveElement, Styled,
    Window, div, px, rems,
};
use wrensmith_project::Foreign;

use super::colour_field::colour_field;
use super::content::{Field, MATERIAL, Note, Part, Row, Shown as Words, Why};
use super::editing::{Editor, Key};
use super::live::with_drag;
use super::typed::Way;
use super::{CONTEXT, Inspector, Shown, Shows, texts};
use crate::language::Text;
use crate::pieces::{Flat, WithTip, button_with_icon, mark, muted, text, tip};
use crate::scenes::commands::{self, Save};
use crate::scenes::open::Opened;
use crate::scenes::parts::AddComponent;
use crate::theme::TextSizes;
use crate::window::reading;

/// The room for the names of the values, in root sizes. "Thickness" fits on one line, and three numbers such as -156.01 fit
/// beside it in an inspector of the usual width.
const NAMES: f32 = 5.75;

/// The least room for a field. With less, it goes below its name.
const FIELD: f32 = 9.;

/// The least room for one of several numbers beside each other.
const NUMBER: f32 = 4.;

/// So many signs have room in one of several numbers, also in a narrower inspector. A tip shows all of a longer one.
const FITS: usize = 5;

/// The room between parts of a line.
const GAP: f32 = 0.25;

/// The room for the button that brings a value back. It is always there, so nothing moves when the button comes.
const BACK: f32 = 1.5;

/// How far a value stands behind the one that it is in.
const STEP: f32 = 0.75;

/// The room behind the last value, with the line in it. It always has this size, so no value moves when the line comes or
/// goes.
const ROOM: f32 = 10.;

impl Render for Inspector {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let panel = v_flex()
            .id("inspector")
            .test_support()
            .track_focus(&self.focus)
            .key_context(CONTEXT)
            .capture_action(cx.listener(|this, _: &Undo, window, cx| {
                this.goes_through_typing(Way::Back, window, cx);
            }))
            .capture_action(cx.listener(|this, _: &Redo, window, cx| {
                this.goes_through_typing(Way::On, window, cx);
            }))
            .size_full()
            .min_h_0()
            .bg(cx.theme().sidebar)
            .text_normal();
        let panel = self.with_commands(panel, cx);
        match &self.shows {
            Shows::NoScene => panel.child(empty(
                Text::new("inspector.no_scene.title"),
                Text::new("inspector.no_scene.text"),
                cx,
            )),
            Shows::NothingSelected => panel.child(empty(
                Text::new("inspector.nothing.title"),
                Text::new("inspector.nothing.text"),
                cx,
            )),
            Shows::Reading => panel.child(
                h_flex()
                    .id("inspector-reading")
                    .test_support()
                    .flex_row_dir(cx)
                    .gap_2()
                    .p_3()
                    .child(Spinner::new().small())
                    .child(muted("what", Text::new("inspector.reading"), cx)),
            ),
            Shows::Thing(shown) => {
                let line = self.unseen.update(cx, |unseen, cx| {
                    unseen.line(window, cx).map(IntoElement::into_any_element)
                });
                let mut room = rems(ROOM).to_pixels(window.rem_size());
                if line.is_some() {
                    room = (room - self.unseen.read(cx).height()).max(Pixels::ZERO);
                }
                let parts = shown
                    .content
                    .parts
                    .iter()
                    .map(|part| self.draw_part(part, window, cx));
                let parts = v_flex()
                    .id(if shown.is_coming {
                        "parts-coming"
                    } else {
                        "parts"
                    })
                    .test_support()
                    // Here the bar for scrolling has its place.
                    .pr(rems(0.5))
                    .children(notes(shown, cx))
                    .children(parts)
                    .children(misfits(&shown.content.misfits, cx))
                    .children(shown.has_engine.then(|| add_component(cx)))
                    .child(div().flex_shrink_0().h(room));
                let page = reading::page(parts, window, cx);
                panel
                    .child(self.top(shown, cx))
                    .child(div().flex_1().min_h_0().child(page))
                    // It takes the bottom of the page, so what gets the focus is never under it.
                    .children(line)
            }
        }
    }
}

fn add_component(cx: &App) -> impl IntoElement {
    div().p_2().child(
        button_with_icon(
            "add-component-button",
            IconName::Plus,
            Text::new("add_component.command"),
            cx,
        )
        .w_full()
        .on_click(|_, window, cx| window.dispatch_action(Box::new(AddComponent), cx)),
    )
}

/// Says why there is nothing to see.
fn empty(title: Text, words: Text, cx: &App) -> impl IntoElement {
    v_flex()
        .id("inspector-empty")
        .test_support()
        .size_full()
        .overflow_y_scroll()
        .gap_1()
        .p_3()
        .child(text("title", title))
        .child(muted("what", words, cx))
}

fn misfits(all: &[String], cx: &App) -> Option<impl IntoElement> {
    let lines = all.iter().map(|one| {
        let words = foreign(one);
        muted(words.clone(), words, cx)
    });
    (!all.is_empty()).then(|| {
        v_flex()
            .id("misfits")
            .test_support()
            .gap_1()
            .p_3()
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .items_start()
                    .gap_2()
                    .child(mark(IconName::TriangleAlert).text_color(cx.theme().warning))
                    .child(
                        text("what", Text::new("inspector.misfits"))
                            .flex_1()
                            .min_w_0(),
                    ),
            )
            .children(lines)
    })
}

impl Inspector {
    /// Undo and redo come here from a field in which nobody typed something new, and go to the scene. Save takes the
    /// text along that is still in a field.
    fn with_commands<E: InteractiveElement + FluentBuilder>(
        &self,
        panel: E,
        cx: &Context<Self>,
    ) -> E {
        let Shows::Thing(shown) = &self.shows else {
            return panel;
        };
        let scenes = self.project.read(cx).engine().read(cx).scenes();
        let Some(Opened::IsOpen(state)) = scenes.read(cx).get(&shown.scene) else {
            return panel;
        };
        let (of_save, scene) = (scenes.clone(), shown.scene.clone());
        let engine = self.project.read(cx).engine();
        let (of_undo, of_redo) = (
            (engine.clone(), scene.clone()),
            (engine.clone(), scene.clone()),
        );
        panel
            .on_action(move |_: &Save, window, cx| commands::save(&of_save, &scene, window, cx))
            .when(state.undo.is_some(), |panel| {
                panel.on_action(move |_: &Undo, _, cx| {
                    let (engine, scene) = &of_undo;
                    commands::travel(engine, scene.clone(), commands::Way::Back, cx);
                })
            })
            .when(state.redo.is_some(), |panel| {
                panel.on_action(move |_: &Redo, _, cx| {
                    let (engine, scene) = &of_redo;
                    commands::travel(engine, scene.clone(), commands::Way::On, cx);
                })
            })
    }

    /// The name of the thing, which stays in sight.
    fn top(&self, shown: &Shown, cx: &Context<Self>) -> impl IntoElement {
        let key = Key::name();
        let name = match self.editors.get(&key) {
            Some(Editor::Line { input, .. }) => div().w_full().child(
                Input::new(input)
                    .small()
                    .bg_field(cx)
                    .aria_label(Text::new("inspector.name")),
            ),
            _ if shown.content.name.is_empty() => {
                div().child(muted("thing-name", Text::new("inspector.no_name"), cx))
            }
            _ => div().child(text("thing-name", foreign(&shown.content.name))),
        };
        v_flex()
            .flex_shrink_0()
            .gap_2()
            .p_2()
            .child(with_escape(&key, name.id("name"), cx))
            .children(self.refusal(&key, cx))
    }

    /// The line that shows the other values of a part, or hides them.
    fn more_of(part: &Part, is_long: bool, cx: &Context<Self>) -> Option<Button> {
        let count = u64::try_from(part.more.len()).unwrap_or(u64::MAX);
        (count > 0).then(|| {
            let words = if is_long {
                Text::new("inspector.fewer").into()
            } else {
                Text::new("inspector.more").count(count, &[])
            };
            let icon = if is_long {
                IconName::ChevronDown
            } else {
                IconName::ChevronRight
            };
            let kind = part.kind.clone();
            let unfold = cx.listener(move |this, _, _, cx| {
                if !this.unfolded.remove(&kind) {
                    this.unfolded.insert(kind.clone());
                }
                cx.notify();
            });
            Button::new("more")
                .flat(cx)
                .small()
                .icon(icon)
                .accessibility_label(words.clone())
                .child(div().text_normal().child(words))
                .on_click(unfold)
        })
    }

    fn draw_part(&self, part: &Part, window: &Window, cx: &Context<Self>) -> AnyElement {
        let kind = part.kind.clone();
        let is_open = !self.folded.contains(&kind);
        let title = foreign(&part.title);
        let rows = part
            .rows
            .iter()
            .map(|row| self.draw_row(part, row, window, cx));
        let is_long = self.unfolded.contains(&kind);
        let more = Self::more_of(part, is_long, cx);
        let others = is_long.then(|| {
            part.more
                .iter()
                .map(|row| self.draw_row(part, row, window, cx))
        });
        let help = part.help.clone();
        let does_nothing = part
            .belongs_on
            .map(|thing| Text::new("inspector.note.belongs_on").with(&[("thing", thing)]));
        // Nobody hears the mark, and a folded part has no other words.
        let hears = match &does_nothing {
            Some(words) => format!("{title}. {words}").into(),
            None => title.clone(),
        };
        let content = v_flex()
            .gap_1()
            // The part cuts off the ring around its first field without it.
            .pt_1()
            .children(does_nothing.clone().map(|words| text("belongs-on", words)))
            // "Being there is what it does" would be wrong beside it.
            .children(
                part.note
                    .filter(|_| part.belongs_on.is_none())
                    .map(|note| muted("note", words_of(note), cx)),
            )
            .children(rows)
            .children(more.map(|more| h_flex().flex_row_dir(cx).child(more)))
            .children(others.into_iter().flatten());
        let fold = cx.listener(move |this, open: &[usize], _, cx| {
            if open.is_empty() {
                this.folded.insert(kind.clone());
            } else {
                this.folded.remove(&kind);
            }
            cx.notify();
        });
        div()
            .id(ElementId::from(SharedString::from(part.kind.clone())))
            .test_support()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(
                Accordion::new("part")
                    .multiple(true)
                    .bordered(false)
                    .small()
                    .item(|item| {
                        item.open(is_open)
                            .accessibility_label(hears)
                            .title(
                                div()
                                    .id("title")
                                    .min_w_0()
                                    .text_normal()
                                    .font_semibold()
                                    .flex()
                                    .flex_row_dir(cx)
                                    .items_center()
                                    .gap_2()
                                    .child(div().min_w_0().child(title))
                                    // The title has the whole room without it. Only another component brings it,
                                    // and its sentence comes below the title then.
                                    .children(part.belongs_on.map(|_| warning_mark(cx)))
                                    .when_some(help, |title, help| {
                                        title.tooltip(move |window, cx| {
                                            tip(foreign(&help)).build(window, cx)
                                        })
                                    }),
                            )
                            .child(content)
                    })
                    .on_toggle_click(move |open, window, cx| fold(open, window, cx)),
            )
            .into_any_element()
    }

    fn draw_row(&self, part: &Part, row: &Row, window: &Window, cx: &Context<Self>) -> AnyElement {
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
        let inside = f32::from(u8::try_from(row.depth).unwrap_or(u8::MAX)) * STEP;
        let line = div().id(id).test_support().w_full().ps(rems(inside), cx);
        let switch = row
            .optional
            .as_ref()
            .map(|it| Self::switch_of(&key, &name, it.begins.is_none(), cx));
        if row.field == Field::Heading && switch.is_none() {
            return line.child(label).into_any_element();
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
            Field::Locked { shown, why } => locked(shown, *why, cx),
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
                self.number(key, name.clone(), None, row.unit.as_deref(), (window, cx))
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
            Field::Text(_) | Field::Choice { .. } | Field::Colour(_) => {
                let field = match self.editors.get(key) {
                    Some(Editor::Text { input, .. }) => left_with_tab(
                        Textarea::new(input)
                            .bg_field(cx)
                            .h(rems(3.5))
                            .aria_label(name.clone()),
                    ),
                    Some(Editor::Choice { select, .. }) => Select::new(select)
                        .id("choice")
                        .small()
                        .bg_field(cx)
                        .accessibility_label(name.clone())
                        .into_any_element(),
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

    /// Puts numbers beside each other, or below when there is no room.
    fn numbers(
        &self,
        key: &Key,
        row: &Row,
        name: &SharedString,
        letters: impl Iterator<Item = String>,
        (window, cx): (&Window, &Context<Self>),
    ) -> AnyElement {
        let fields = letters.enumerate().map(|(at, letter)| {
            let key = Key { at, ..key.clone() };
            let spoken = match letter.as_str() {
                "R" => Text::new("inspector.red").into(),
                "G" => Text::new("inspector.green").into(),
                "B" => Text::new("inspector.blue").into(),
                _ => SharedString::from(letter.clone()),
            };
            let name = SharedString::from(format!("{name} {spoken}"));
            // Only an angle says its unit, because three units beside each other take the room of the numbers.
            let unit = row.unit.as_deref().filter(|unit| *unit == "deg");
            div().flex_1().min_w(rems(NUMBER)).child(self.number(
                &key,
                name,
                Some(letter),
                unit,
                (window, cx),
            ))
        });
        h_flex()
            .flex_row_dir(cx)
            .flex_wrap()
            .w_full()
            .gap_1()
            .children(fields)
            .into_any_element()
    }

    fn number(
        &self,
        key: &Key,
        name: SharedString,
        letter: Option<String>,
        unit: Option<&str>,
        (window, cx): (&Window, &Context<Self>),
    ) -> AnyElement {
        let Some(Editor::Line { input, .. }) = self.editors.get(key) else {
            return div().into_any_element();
        };
        let colour = match letter.as_deref() {
            Some("X" | "R") => cx.theme().red,
            Some("Y" | "G") => cx.theme().green,
            Some("Z" | "B") => cx.theme().blue,
            _ => cx.theme().muted_foreground,
        };
        let has_letter = letter.is_some();
        let letter = letter.map(|letter| {
            let letter = div()
                .id("letter")
                .pe(rems(0.125), cx)
                .text_color(colour)
                .child(letter);
            with_drag(key, letter, cx)
        });
        let sign = unit.map(|unit| texts::sign_of(unit).to_owned());
        let sign = sign.filter(|_| !has_letter);
        let field = NumberInput::new(input)
            .small()
            .font_family(cx.theme().mono_font_family.clone())
            .stepper(false)
            .accessibility_label(name)
            .when_some(letter, NumberInput::prefix)
            .when_some(sign, |field, sign| {
                field.suffix(div().text_color(cx.theme().muted_foreground).child(sign))
            });
        let id = ElementId::from(("number", key.at));
        if !has_letter {
            let field = field.bg_field(cx);
            return with_escape(key, div().id(id).w_full().child(field), cx);
        }
        // The same frame as around every other field. `Input` of GPUI Kit 1.2.0 keeps eight pixels free at each side,
        // and three numbers in a line need most of them.
        let has_focus = input.focus_handle(cx).is_focused(window);
        let theme = cx.theme();
        let edge = if has_focus { theme.ring } else { theme.input };
        let field = div()
            .id(id)
            .w_full()
            .h_6()
            .rounded(theme.radius)
            .border_1()
            .border_color(edge)
            .bg_field(cx)
            .child(
                // Without this, a click at the edge goes to the number beside it.
                div().size_full().overflow_hidden().child(
                    div()
                        .h_full()
                        .mx(-side())
                        .child(field.appearance(false).h_full()),
                ),
            )
            .when(has_focus, |field| field.focus_ring_style(window, cx));
        let whole = input.read(cx).value();
        let field = field.when(whole.chars().count() > FITS, |field| {
            field.tooltip(move |window, cx| tip(whole.clone()).build(window, cx))
        });
        with_escape(key, field, cx)
    }

    /// Says why the last change of a field did not work.
    fn refusal(&self, key: &Key, cx: &App) -> Option<impl IntoElement + use<>> {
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

/// How much of the room at the sides of a field a letter and its number take.
#[expect(
    clippy::disallowed_methods,
    reason = "that room has the same pixels at each size of the text"
)]
fn side() -> Pixels {
    px(7.)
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
fn with_escape(key: &Key, field: Stateful<Div>, cx: &Context<Inspector>) -> AnyElement {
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

/// What holds for all parts.
fn notes(shown: &Shown, cx: &App) -> Option<impl IntoElement + use<>> {
    let several = (shown.selected > 1).then(|| {
        let count = u64::try_from(shown.selected).unwrap_or(u64::MAX);
        let words = Text::new("inspector.several").count(count, &[]);
        muted("several", words, cx)
    });
    let no_engine = (!shown.has_engine).then(|| {
        h_flex()
            .id("no-engine")
            .test_support()
            .flex_row_dir(cx)
            .items_start()
            .gap_2()
            .child(mark(IconName::Lock).text_color(cx.theme().muted_foreground))
            .child(
                muted("what", Text::new("inspector.no_engine"), cx)
                    .flex_1()
                    .min_w_0(),
            )
    });
    // Another scene brings all of it, so no part says this.
    let is_coming = shown.is_coming && shown.content.parts.is_empty();
    let coming = is_coming.then(|| muted("coming", words_of(Note::Coming), cx));
    let has_notes = several.is_some() || no_engine.is_some() || coming.is_some();
    has_notes.then(|| {
        v_flex()
            .gap_2()
            .p_2()
            .pt_0()
            .children(several)
            .children(no_engine)
            .children(coming)
    })
}

/// Shows a value with a lock. The reason is in its tip, and a screen reader says it.
fn locked(shown: &Words, why: Why, cx: &App) -> AnyElement {
    let words = match shown {
        Words::Words(words) => foreign(words),
        Words::Many(count) => Text::new("inspector.many").count(*count, &[]),
        Words::Thing => Text::new("inspector.another_thing").into(),
        Words::Nothing => Text::new("inspector.no_value").into(),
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
        .child(
            muted("value", words, cx)
                .flex_1()
                .font_family(cx.theme().mono_font_family.clone()),
        )
        .child(
            Icon::new(IconName::Lock)
                .xsmall()
                .mt(rems(0.25))
                .flex_shrink_0()
                .text_color(cx.theme().muted_foreground),
        )
        .into_any_element()
}

fn words_of(note: Note) -> Text {
    match note {
        Note::NoValues => Text::new("inspector.note.no_values"),
        Note::Coming => Text::new("inspector.note.coming"),
        Note::UnknownType => Text::new("inspector.note.unknown_type"),
        Note::OnlyInGame => Text::new("inspector.note.only_in_game"),
        Note::NoPart => Text::new("inspector.note.no_part"),
        Note::Template => Text::new("inspector.note.template"),
        Note::Unknown => Text::new("inspector.note.unknown"),
    }
}

/// Makes a text of the game safe for the screen.
fn foreign(text: &str) -> SharedString {
    Foreign::<String>::from(text).to_string().into()
}

fn warning_mark(cx: &App) -> Icon {
    let mark = Icon::new(IconName::TriangleAlert).small().flex_shrink_0();
    mark.text_color(cx.theme().warning)
}
