// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The window "What changed in island.bsn".

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::button::ButtonVariants;
use gpui_kit::component::dialog::{DialogFooter, DialogId};
use gpui_kit::component::label::Label;
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::radio::{Radio, RadioGroup};
use gpui_kit::component::{ActiveTheme, StyledExt, WindowExt, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, App, AppContext, Context, Div, Entity, FocusHandle, FontWeight, HighlightStyle,
    InteractiveElement, IntoElement, ParentElement, Render, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, StyledText, Subscription, UnderlineStyle, Window, div,
    rems,
};
use wrensmith_link::message::{ChangedBy, ComparedScene, FileAnswer, FoundClash};

use super::Comparing;
use super::words::{self, Kind};
use crate::inspector::colour_piece;
use crate::language::Text;
use crate::layouts::give_back;
use crate::pieces::{WithTip, button, card, heading, is_tight, mark, muted, text};
use crate::scenes::name;
use crate::scenes::unsaved::words_of_a_question;
use crate::theme::{TextSizes as _, scaled};
use crate::window::reading;

/// The least width of one of two cards beside each other, in root sizes. With less room they stand below each other.
const CARD: f32 = 16.;

/// What the window shows.
struct Shown {
    comparing: Entity<Comparing>,
    scroll: ScrollHandle,
    /// The words, which have the focus while something is left to choose. The next Tab goes to the first choice.
    reads: FocusHandle,
    keep: FocusHandle,
    dialog: Option<DialogId>,
    /// The view of the scene. It has the focus after a decision, because the bar is gone then.
    view: FocusHandle,
    _changes: Subscription,
}

/// Opens the window, or does nothing when it is open.
pub(in crate::scenes) fn show(
    comparing: &Entity<Comparing>,
    view: &FocusHandle,
    window: &mut Window,
    cx: &mut App,
) {
    if comparing.read(cx).is_open {
        return;
    }
    comparing.update(cx, |comparing, cx| {
        comparing.is_open = true;
        // The person waits for it now.
        comparing.follow(cx);
    });
    let shown = cx.new(|cx| Shown {
        _changes: cx.observe_in(
            comparing,
            window,
            |this: &mut Shown, comparing, window, cx| {
                // Somebody decided, or the other program took its change back.
                if comparing.read(cx).state(cx).is_none() {
                    this.finish(window, cx);
                }
                cx.notify();
            },
        ),
        comparing: comparing.clone(),
        scroll: ScrollHandle::default(),
        reads: cx.focus_handle(),
        keep: cx.focus_handle(),
        dialog: None,
        view: view.clone(),
    });
    let buttons = cx.new(|cx| Buttons {
        _changes: cx.observe(&shown, |_, _, cx| cx.notify()),
        shown: shown.clone(),
    });
    let title =
        Text::new("scene.compare.title").with(&[("name", &name(&comparing.read(cx).scene))]);
    let gives_back = Rc::new(give_back(window.focused(cx)));
    let (content, is_new) = (shown.clone(), Cell::new(true));
    let dialog = window.open_dialog(cx, move |dialog, window, cx| {
        if is_new.replace(false) {
            let shown = content.read(cx);
            let is_ready = shown.comparing.read(cx).left_to_choose() == 0;
            let first = if is_ready { &shown.keep } else { &shown.reads };
            first.clone().focus(window, cx);
        }
        let (content, gives_back) = (content.clone(), Rc::clone(&gives_back));
        let comparing = content.read(cx).comparing.clone();
        dialog
            .title(title.clone())
            .width(scaled(860., cx))
            .content(move |words, _, _| words.min_h_0().child(content.clone()))
            .footer(buttons.clone())
            // Enter on a button presses it. Elsewhere it does nothing.
            .on_ok(|_, _, _| false)
            .on_close(move |event, window, cx| {
                comparing.update(cx, |comparing, _| comparing.is_open = false);
                gives_back(event, window, cx);
            })
    });
    shown.update(cx, |shown, _| shown.dialog = Some(dialog));
}

impl Render for Shown {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_tight = is_tight(window);
        let comparing = self.comparing.read(cx);
        let saved_at = comparing.state(cx).and_then(|state| state.saved_at);
        let parts = match comparing.found.clone() {
            Some(found) if found.clashes.is_empty() => {
                vec![
                    intro(&found, cx),
                    both(&found, words::file(saved_at, cx), is_tight, cx),
                ]
            }
            Some(found) => {
                let clashes = found.clashes.iter().enumerate();
                let clashes =
                    clashes.map(|(at, clash)| self.clash(at, &found, clash, is_tight, cx));
                let clashes: Vec<_> = clashes.collect();
                let first = (!is_tight).then(|| intro(&found, cx));
                let back = is_tight.then(|| brings_back(&found, cx)).flatten();
                first
                    .into_iter()
                    .chain(back)
                    .chain(clashes)
                    .chain(what_else(&found, cx))
                    .collect()
            }
            None => {
                let words = if comparing.has_failed() {
                    Text::new("scene.compare.cannot")
                } else {
                    Text::new("scene.compare.looks")
                };
                vec![text("no-comparison", words).into_any_element()]
            }
        };
        let news = if comparing.is_again {
            Text::new("scene.compare.again").into()
        } else {
            SharedString::default()
        };
        let news = LiveRegion::new("compare-news", news).assertive();
        let parts = v_flex()
            .w_full()
            .flex_shrink_0()
            .gap_3()
            .child(news.when(!comparing.is_again, Styled::absolute))
            .children(parts);
        let words =
            words_of_a_question("compare", &self.scroll, None, parts.into_any_element(), cx);
        // How many choices are left stays in sight, because it is why "Keep both" is off.
        let stays = (is_tight && comparing.has_choices()).then(|| {
            let intro = Text::new("scene.compare.choose_short");
            h_flex()
                .flex_row_dir(cx)
                .flex_wrap()
                .flex_shrink_0()
                .gap_x_2()
                .justify_between()
                .text_normal()
                .child(muted("compare-intro", intro, cx).w_auto().max_w_full())
                .child(left(comparing, cx))
        });
        v_flex()
            .track_focus(&self.reads)
            .min_h_0()
            .w_full()
            .gap_2()
            .children(stays)
            .child(words)
    }
}

/// Says in the first line what a person does here.
fn intro(found: &ComparedScene, cx: &App) -> AnyElement {
    let words = if found.clashes.is_empty() {
        Text::new("scene.compare.nothing_written")
    } else {
        Text::new("scene.compare.choose")
    };
    v_flex()
        .gap_2()
        .child(muted("compare-intro", words, cx))
        .children(brings_back(found, cx))
        .into_any_element()
}

fn brings_back(found: &ComparedScene, cx: &App) -> Option<AnyElement> {
    let words = || {
        h_flex()
            .flex_row_dir(cx)
            .items_start()
            .gap_2()
            .child(mark(IconName::Info).text_color(cx.theme().info))
            .child(text("brings-back", Text::new("scene.compare.brings_back")).flex_1())
            .into_any_element()
    };
    found.brings_back.then(words)
}

/// Shows what each of the two changed, beside each other.
fn both(found: &ComparedScene, file: SharedString, is_tight: bool, cx: &App) -> AnyElement {
    let side = |id: &'static str, title: SharedString, by| {
        let lines = words::lines(&words::others(found, by));
        let nothing = lines
            .is_empty()
            .then(|| muted("no-change", Text::new("scene.compare.nothing"), cx));
        card(cx)
            .id(id)
            .test_support()
            .role(Role::Group)
            .aria_label(title.clone())
            .flex_1()
            .min_w(rems(CARD))
            // With little room the next card comes into sight, so that nobody takes this one for all.
            .map(|card| inside(card, is_tight))
            .child(heading("who", title))
            .children(nothing)
            .children(
                lines
                    .into_iter()
                    .enumerate()
                    .map(|(at, line)| row(at, line, cx)),
            )
    };
    let fits = h_flex()
        .flex_row_dir(cx)
        .items_start()
        .gap_2()
        .child(mark(IconName::Check).text_color(cx.theme().success))
        .child(text("fits", Text::new("scene.compare.fits")).flex_1());
    v_flex()
        .gap_3()
        .child(
            h_flex()
                .flex_row_dir(cx)
                .flex_wrap()
                .items_stretch()
                .gap_3()
                .child(side(
                    "compare-yours",
                    Text::new("scene.compare.yours").into(),
                    ChangedBy::Yours,
                ))
                .child(side("compare-file", file, ChangedBy::File)),
        )
        .child(fits)
        .into_any_element()
}

/// Says how many choices are left. A screen reader hears it each time that one is made.
fn left(comparing: &Comparing, cx: &App) -> impl IntoElement + use<> {
    let left = u64::try_from(comparing.left_to_choose()).unwrap_or(u64::MAX);
    let words = match left {
        0 => SharedString::default(),
        _ => Text::new("scene.compare.left").count(left, &[]),
    };
    div()
        .text_normal()
        .text_color(cx.theme().warning)
        .child(LiveRegion::new("left-to-choose", words))
        .id("choices-left")
        .test_support()
}

/// Gives the inside of a card its room.
fn inside<E: Styled>(card: E, is_tight: bool) -> E {
    if is_tight {
        card.p_2().gap_1()
    } else {
        card.p_3().gap_2()
    }
}

/// Shows one line with a dot in the colour of what happened. The words say it too.
fn row(at: usize, (kind, words): (Kind, SharedString), cx: &App) -> Div {
    let colour = match kind {
        Kind::Moved | Kind::Renamed | Kind::Changed => cx.theme().warning,
        Kind::Added => cx.theme().success,
        Kind::Deleted => cx.theme().danger,
    };
    let dot = div()
        .mt(rems(0.4))
        .size(rems(0.4))
        .flex_shrink_0()
        .rounded_full()
        .bg(colour);
    h_flex()
        .flex_row_dir(cx)
        .items_start()
        .gap_2()
        .child(dot)
        .child(text(("change", at), words).flex_1())
}

/// Shows a value, a colour with a piece of it. A line stands below the numbers that are not what they were. Where nothing
/// can be told apart, all of it is strong.
fn marked(side: &words::Side, cx: &App) -> Div {
    let strong = HighlightStyle {
        font_weight: Some(FontWeight::SEMIBOLD),
        underline: Some(UnderlineStyle {
            thickness: scaled(1., cx),
            ..UnderlineStyle::default()
        }),
        ..HighlightStyle::default()
    };
    let words = side.words.clone();
    if side.differs.is_empty() {
        let colour = side
            .colour
            .map(|colour| colour_piece(colour, cx).size_3p5());
        let words = div().flex_1().min_w_0().child(words);
        let row = h_flex().flex_row_dir(cx).gap_2().font_semibold();
        return row.children(colour).child(words);
    }
    let marks = side.differs.iter().map(|range| (range.clone(), strong));
    div().child(StyledText::new(words).with_highlights(marks))
}

/// Says what a choice brings that the two values do not show.
fn notes(clash: &FoundClash, cx: &App) -> Vec<Label> {
    let renamed = clash.renamed_to.as_ref().map(|new| {
        let words = Text::new("scene.compare.renamed_to");
        muted(
            "renamed-to",
            words.with(&[("name", &words::name(Some(new)))]),
            cx,
        )
    });
    let not_found = clash.not_found_with.map(|by| {
        let words = match by {
            ChangedBy::Yours => Text::new("scene.compare.not_found_with_yours"),
            ChangedBy::File => Text::new("scene.compare.not_found_with_file"),
        };
        muted("not-found", words, cx)
    });
    renamed.into_iter().chain(not_found).collect()
}

/// Lists the changes that no question is about.
fn what_else(found: &ComparedScene, cx: &App) -> Option<AnyElement> {
    let sides = [ChangedBy::Yours, ChangedBy::File].map(|by| (by, words::others(found, by)));
    let count: usize = sides.iter().map(|(_, changes)| changes.len()).sum();
    if count == 0 {
        return None;
    }
    let rows = sides.iter().flat_map(|(by, changes)| {
        let whose = match by {
            ChangedBy::Yours => Text::new("scene.compare.line_of_yours"),
            ChangedBy::File => Text::new("scene.compare.line_of_file"),
        };
        let lines = words::lines(changes).into_iter();
        lines.map(move |(kind, words)| (kind, whose.with(&[("what", &words)])))
    });
    let count = u64::try_from(count).unwrap_or(u64::MAX);
    let all = v_flex()
        .gap_2()
        .child(muted(
            "others",
            Text::new("scene.compare.others").count(count, &[]),
            cx,
        ))
        .children(rows.enumerate().map(|(at, line)| row(at, line, cx)));
    Some(all.into_any_element())
}

impl Shown {
    /// Shows one thing that both changed, with the two to choose from.
    fn clash(
        &self,
        at: usize,
        found: &ComparedScene,
        clash: &FoundClash,
        is_tight: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let name = words::called(clash.name.as_ref(), &clash.apart);
        let values = words::values(found, clash);
        let title = match words::topic(&clash.topic) {
            Some(topic) => {
                Text::new("scene.compare.about").with(&[("name", &name), ("topic", &topic)])
            }
            None => name,
        };
        let theme = cx.theme();
        let (state, colour) = match clash.chosen {
            Some(_) => (Text::new("scene.compare.chosen"), theme.success),
            None => (Text::new("scene.compare.choose_one"), theme.warning),
        };
        let head = h_flex()
            .flex_row_dir(cx)
            .flex_wrap()
            .gap_x_2()
            .child(heading("clash", title.clone()).w_auto().max_w_full())
            .children(values.was.map(|was| {
                let was = Text::new("scene.compare.was").with(&[("value", &was)]);
                muted("before", was, cx).w_auto().max_w_full()
            }))
            .child(div().flex_1())
            .child(text("state", state).w_auto().text_color(colour));
        let sides = [
            (
                ChangedBy::Yours,
                Text::new("scene.compare.yours"),
                values.yours,
            ),
            (
                ChangedBy::File,
                Text::new("scene.compare.file"),
                values.file,
            ),
        ];
        let radios = sides.map(|(by, whose, side)| {
            let is_chosen = clash.chosen == Some(by);
            let also = words::also(found, clash, by);
            let all = std::iter::once(&side.words).chain(&also);
            let all = all.map(AsRef::as_ref).collect::<Vec<&str>>().join(", ");
            let spoken = Text::new("scene.compare.side")
                .with(&[("whose", &SharedString::from(whose)), ("value", &all)]);
            Radio::new(match by {
                ChangedBy::Yours => "yours",
                ChangedBy::File => "file",
            })
            .label(SharedString::from(whose))
            .accessibility_label(spoken)
            .child(marked(&side, cx))
            .children(also.into_iter().map(|words| div().child(words)))
            .flex_1()
            // With little room both stay in sight beside each other, and a long value takes more lines.
            .map(|radio| {
                if is_tight {
                    radio.min_w_0().px_2().py_1()
                } else {
                    radio.min_w(rems(CARD)).p_3()
                }
            })
            .border_1()
            .rounded(theme.radius)
            .border_color(if is_chosen {
                theme.primary
            } else {
                theme.border
            })
            .when(is_chosen, |radio| radio.bg(theme.primary.opacity(0.25)))
        });
        let (asked, comparing) = (clash.clone(), self.comparing.clone());
        let group = RadioGroup::horizontal("sides")
            .items_stretch()
            .w_full()
            .selected_index(clash.chosen.map(|by| usize::from(by == ChangedBy::File)))
            .children(radios)
            .on_change(move |at: &usize, _, cx| {
                let by = if *at == 0 {
                    ChangedBy::Yours
                } else {
                    ChangedBy::File
                };
                comparing.update(cx, |comparing, cx| comparing.choose(&asked, by, cx));
            });
        card(cx)
            .id(("clash", at))
            .test_support()
            .role(Role::Group)
            .aria_label(title)
            .map(|card| inside(card, is_tight))
            .child(head)
            .child(group)
            .children(notes(clash, cx))
            .into_any_element()
    }

    /// Closes the window. GPUI Kit calls `on_close` only for Escape and for the button in the corner.
    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(dialog) = self.dialog.take() {
            self.comparing
                .update(cx, |comparing, _| comparing.is_open = false);
            window.close_dialog_by_id(dialog, cx);
        }
    }

    fn finish(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_some() {
            self.close(window, cx);
            self.view.focus(window, cx);
        }
    }
}

/// The buttons below it.
struct Buttons {
    shown: Entity<Shown>,
    _changes: Subscription,
}

impl Render for Buttons {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_tight = is_tight(window);
        let shown = self.shown.read(cx);
        let comparing = shown.comparing.read(cx);
        let missing = u64::try_from(comparing.left_to_choose()).unwrap_or(u64::MAX);
        let why_not = match &comparing.found {
            None => {
                let looks = comparing.looks();
                Some(
                    looks
                        .unwrap_or_else(|| Text::new("scene.compare.cannot"))
                        .into(),
                )
            }
            Some(_) => {
                (missing > 0).then(|| Text::new("scene.compare.choose_first").count(missing, &[]))
            }
        };
        let on = |answer| {
            let comparing = shown.comparing.clone();
            move |_: &gpui_kit::ClickEvent, _: &mut Window, cx: &mut App| {
                comparing.update(cx, |comparing, cx| comparing.answer(answer, cx));
            }
        };
        let (keeps, stays) = (shown.comparing.clone(), self.shown.clone());
        let cancel = button("cancel", Text::new("opening.cancel"))
            .on_click(move |_, window, cx| stays.update(cx, |shown, cx| shown.close(window, cx)));
        // A second answer would come before the first one is through.
        let is_busy = comparing
            .is_keeping()
            .then(|| Text::new("scene.compare.is_busy"))
            .or_else(|| comparing.looks());
        let save = button("save-over", Text::new("scene.file_changed.save"))
            .off_because(is_busy)
            .on_click(on(FileAnswer::KeepScene));
        let take = button("use-the-file", Text::new("scene.file_changed.take"))
            .off_because(is_busy)
            .on_click(on(FileAnswer::TakeFile));
        let keep = button("keep-both", Text::new("scene.file_changed.keep"))
            .primary()
            .track_focus(&shown.keep)
            .loading(comparing.is_keeping())
            .off_because(why_not)
            .on_click(move |_, _, cx| keeps.update(cx, Comparing::keep));
        let footer = DialogFooter::new()
            .flex_row_dir(cx)
            .flex_wrap()
            // With little room the button in the corner does it, and the words have how many are left.
            .children((!is_tight).then_some(cancel))
            .child(div().flex_1())
            .children((!is_tight).then(|| left(comparing, cx)))
            .child(save)
            .child(take)
            .child(keep);
        reading::scrolls_with_keys(div(), &shown.scroll).child(footer)
    }
}
