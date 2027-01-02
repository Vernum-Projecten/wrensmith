// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use gpui_kit::base::LogicalStyledExt;
use gpui_kit::component::button::ButtonVariants;
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::{
    App, Context, Entity, IntoElement, ParentElement, Render, Styled, Subscription, Window, div,
};

use super::{Question, Stage};
use crate::language::Text;
use crate::pieces::{WithTip, button};
use crate::window::reading;

/// The buttons below the list. Only Cancel works while the scenes are being saved.
pub(super) struct Buttons {
    pub(super) question: Entity<Question>,
    pub(super) _changes: Subscription,
}

impl Render for Buttons {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let question = self.question.read(cx);
        let off = match question.stage {
            Stage::Asks => None,
            Stage::Saves => Some(Text::new("unsaved.wait")),
            Stage::Copies => Some(Text::new("unsaved.copies")),
            Stage::Chooses(_) => Some(Text::new("unsaved.chooses")),
            Stage::Goes => Some(Text::new("unsaved.goes")),
            Stage::Ends => Some(Text::new("unsaved.ends")),
        };
        let no_way_back = off.filter(|_| question.stage.has_no_way_back());
        let save = question.save.clone();
        // Nothing gets lost then, so there is one way on.
        let goes_on = question.only_game || question.is_done || question.is_safe();
        let (without, go) = (question.closes.without(), question.go_words());
        let on = |act: fn(&mut Question, &mut Window, &mut Context<Question>)| {
            let question = self.question.clone();
            move |_: &gpui_kit::ClickEvent, window: &mut Window, cx: &mut App| {
                question.update(cx, |question, cx| act(question, window, cx));
            }
        };
        let footer = DialogFooter::new()
            .flex_row_dir(cx)
            .flex_wrap()
            .children((!goes_on).then(|| {
                button("close-without-saving", without)
                    .danger()
                    .outline()
                    .off_because(off)
                    .on_click(on(Question::give_up))
            }))
            .child(div().flex_1())
            .child(
                button("stay", Text::new("unsaved.cancel"))
                    .off_because(no_way_back)
                    .on_click(|_, window, cx| {
                        window.dispatch_action(Box::new(gpui_kit::base::actions::Cancel), cx);
                    }),
            )
            .child(
                button(if goes_on { "go-on" } else { "save-and-close" }, go)
                    .primary()
                    .track_focus(&save)
                    .off_because(off)
                    .on_click(on(if goes_on {
                        Question::go_on
                    } else {
                        Question::save_all
                    })),
            );
        reading::scrolls_with_keys(div(), &question.scroll).child(footer)
    }
}
