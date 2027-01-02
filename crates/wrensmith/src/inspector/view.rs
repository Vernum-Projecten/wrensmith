// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! How the inspector looks.

use gpui_kit::assets::IconName;
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::accordion::Accordion;
use gpui_kit::component::button::Button;
use gpui_kit::component::input::{Input, Redo, Undo};
use gpui_kit::component::menu::ContextMenuExt;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme, Icon, Sizable, StyledExt, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, App, Context, ElementId, InteractiveElement, IntoElement, ParentElement, Pixels,
    Render, SharedString, StatefulInteractiveElement, Styled, Window, div, rems,
};
use wrensmith_project::Foreign;

use super::content::{Note, Part};
use super::editing::{Editor, Key};
use super::row_view::with_escape;
use super::typed::Way;
use super::{CONTEXT, Inspector, Shown, Shows};
use crate::kinds;
use crate::language::Text;
use crate::pieces::{Flat, button_with_icon, mark, muted, text, tip};
use crate::scenes::commands::{self, Save};
use crate::scenes::open::Opened;
use crate::scenes::parts::AddComponent;
use crate::theme::TextSizes;
use crate::window::reading;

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
            Shows::NoScene if let Some(why) = self.why_no_scene => {
                panel.child(div().p_3().child(muted("why-no-scene", why, cx)))
            }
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
        let sign = kinds::of_a_part(&part.kind, cx);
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
        let menu = Self::menu_on(&part.kind, cx);
        let fold = cx.listener(move |this, open: &[usize], _, cx| {
            if open.is_empty() {
                this.folded.insert(kind.clone());
            } else {
                this.folded.remove(&kind);
            }
            cx.notify();
        });
        let handles = self.titles.get(&part.kind);
        div()
            .id(ElementId::from(SharedString::from(part.kind.clone())))
            .test_support()
            .map(|it| self.hears_remove(it, &part.kind, cx))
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
                                    .flex_1()
                                    // The whole height of the title has the menu.
                                    .py_1p5()
                                    .my(-rems(0.375))
                                    .min_w_0()
                                    .text_normal()
                                    // The menu takes this on, and not what the words have.
                                    .font_normal()
                                    .flex()
                                    .flex_row_dir(cx)
                                    .items_center()
                                    .gap_2()
                                    .child(sign.small().flex_shrink_0())
                                    .child(div().min_w_0().font_semibold().child(title))
                                    // The title has the whole room without it. Only another component brings it,
                                    // and its sentence comes below the title then.
                                    .children(part.belongs_on.map(|_| warning_mark(cx)))
                                    .when_some(help, |title, help| {
                                        title.tooltip(move |window, cx| {
                                            tip(foreign(&help)).build(window, cx)
                                        })
                                    })
                                    .children(handles.map(|it| div().track_focus(&it.menu)))
                                    .context_menu(menu),
                            )
                            .child(content)
                    })
                    .on_toggle_click(move |open, window, cx| fold(open, window, cx)),
            )
            .into_any_element()
    }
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
pub(super) fn foreign(text: &str) -> SharedString {
    Foreign::<String>::from(text).to_string().into()
}

fn warning_mark(cx: &App) -> Icon {
    let mark = Icon::new(IconName::TriangleAlert).small().flex_shrink_0();
    mark.text_color(cx.theme().warning)
}
