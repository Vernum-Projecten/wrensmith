// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::sync::Arc;

use gpui_kit::TestSupportExt as _;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::Button;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, Role, SharedString, Stateful, div, relative, rems};
use wrensmith_process::{Ended, FindError, StartError};

use super::{StartAgain, TerminalPanel};
use crate::words::{Words, shown};

/// Says what the program in a terminal does.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum State {
    /// It is being started.
    Starting,
    /// It runs.
    Running,
    /// It ended. Its last text stays on the screen.
    Ended(Ended),
    /// It did not start.
    CouldNotStart(Arc<StartError>),
}

impl State {
    /// Says it in a sentence for the person, or `None` while the program runs.
    #[must_use]
    pub fn sentence(&self, name: &str) -> Option<SharedString> {
        let name = ("name", name);
        Some(match self {
            Self::Starting => Words::new("terminal.state.starting").with(&[name]),
            Self::Running => return None,
            Self::Ended(ended) if ended.went_well() => {
                Words::new("terminal.state.ended").with(&[name])
            }
            Self::Ended(Ended::Code(code)) => {
                Words::new("terminal.state.ended_with").with(&[name, ("code", &code.to_string())])
            }
            Self::Ended(_) => Words::new("terminal.state.stopped").with(&[name]),
            Self::CouldNotStart(_) => Words::new("terminal.state.could_not_start").with(&[name]),
        })
    }

    /// Says why the program did not start, and what can be done.
    #[must_use]
    pub fn reason(&self) -> Option<SharedString> {
        let Self::CouldNotStart(error) = self else {
            return None;
        };
        let path = |path: &std::path::Path| shown(&path.display().to_string());
        Some(match &**error {
            StartError::Find(FindError::NotInPath(name) | FindError::NotAName(name)) => {
                Words::new("terminal.why.not_found").with(&[("program", &shown(name))])
            }
            StartError::Find(FindError::OnlyInProject(file)) => {
                Words::new("terminal.why.in_the_project").with(&[("program", &path(file))])
            }
            StartError::Find(FindError::NotAProgram(file)) => {
                Words::new("terminal.why.not_a_program").with(&[("program", &path(file))])
            }
            StartError::NoFolder(folder) => {
                Words::new("terminal.why.no_folder").with(&[("folder", &path(folder))])
            }
            StartError::AppMoved => Words::new("terminal.why.app_moved").into(),
            StartError::DidNotStart { error, .. }
            | StartError::CouldNotStart { error, .. }
            | StartError::NoTerminal(error) => {
                Words::new("terminal.why.refused").with(&[("reason", &error.to_string())])
            }
            other => {
                Words::new("terminal.why.other").with(&[("reason", &shown(&other.to_string()))])
            }
        })
    }
}

impl TerminalPanel {
    /// Returns the bar below the text that says what is going on, when there is something to say.
    pub(super) fn note(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let is_marking = self.frame.as_ref().is_some_and(|frame| frame.is_marking);
        let sentence = match self.state.sentence(&self.run.name) {
            Some(sentence) => sentence,
            None if self.typing.is_deaf => Words::new("terminal.state.deaf").into(),
            None if is_marking => Words::new("terminal.state.marking").into(),
            None => return None,
        };
        let button = match &self.state {
            State::Ended(_) => Some(Words::new("terminal.state.start_again")),
            State::CouldNotStart(_) => Some(Words::new("terminal.state.try_again")),
            State::Starting | State::Running => None,
        };
        let theme = cx.theme();
        let is_wrong = match &self.state {
            State::CouldNotStart(_) => true,
            State::Ended(ended) => !ended.went_well(),
            State::Starting | State::Running => false,
        };
        let color = if is_wrong {
            theme.danger
        } else {
            theme.foreground
        };
        Some(
            div()
                .id("terminal-note")
                .flex_none()
                // In a very small panel the text of the program keeps some room.
                .max_h(relative(0.75))
                .overflow_y_scroll()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .px_3()
                .py_1p5()
                .border_t_1()
                .border_color(theme.border)
                .bg(theme.background)
                .text_sm()
                .child(
                    div()
                        .id("terminal-state")
                        .role(Role::Status)
                        .aria_label(sentence.clone())
                        .test_support()
                        .flex_grow_1()
                        .flex_shrink_1()
                        // The button goes below when there is less room for the words.
                        .flex_basis(rems(10.))
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(div().text_color(color).child(sentence))
                        .children(self.state.reason().map(|reason| {
                            div()
                                .id("terminal-reason")
                                .role(Role::Label)
                                .aria_label(reason.clone())
                                .test_support()
                                .text_color(theme.foreground)
                                .child(reason)
                        })),
                )
                .children(button.map(|label| {
                    Button::new("terminal-start-again")
                        .small()
                        .label(label)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.start_again(&StartAgain, window, cx);
                        }))
                })),
        )
    }
}
