// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the list of background work says about the look at the tools, when that takes long (DSK-10).

use std::rc::Rc;

use gpui_kit::Context;

use super::Computer;
use crate::language::Text;
use crate::messages;
use crate::work::{Begin, End, Now, Running};

impl Computer {
    /// Brings the list up to date. Call it when anything of the check changed.
    pub(super) fn report(&mut self, cx: &mut Context<Self>) {
        if !self.is_checking() {
            let end = if self.was_stopped {
                End::Stopped
            } else {
                End::Done {
                    title: messages::words(Text::new("work.computer.done")),
                }
            };
            if let Some(report) = self.report.take() {
                report.end(end, cx);
            }
            return;
        }
        let words = self.waits_for();
        let now = Now {
            step: words.map_or_else(
                || messages::words(Text::new("build.checking")),
                |words| Rc::new(move || words.clone()),
            ),
            percent: None,
            can_stop: true,
        };
        if let Some(report) = &self.report {
            report.tell(now, cx);
        } else {
            self.report = Some(Running::begin_unseen(begins(cx), now, cx));
        }
    }
}

fn begins(cx: &Context<Computer>) -> Begin {
    let computer = cx.weak_entity();
    let stopped = messages::words(Text::new("computer.title.stopped"));
    Begin {
        title: messages::words(Text::new("computer.title.checking")),
        stopped_by_person: Rc::clone(&stopped),
        stopped,
        of: None,
        stop: Rc::new(move |cx| {
            // Fails when the app ends.
            drop(computer.update(cx, Computer::stop));
        }),
    }
}
