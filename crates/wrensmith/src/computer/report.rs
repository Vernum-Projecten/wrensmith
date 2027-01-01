// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the list of background work says about the look at the tools, when that takes long (DSK-10).

use std::rc::Rc;

use gpui_kit::{AppContext, Context, Entity};

use super::Computer;
use crate::language::Text;
use crate::messages;
use crate::work::{Begin, End, Now, Running};

/// Stands for a build that waits for the check. The build tells about the check as long as this is there.
pub(crate) struct Cover;

impl Computer {
    /// Leaves the check out of the list until the answer of this is dropped.
    pub(crate) fn cover(&mut self, cx: &mut Context<Self>) -> Entity<Cover> {
        let cover = cx.new(|_| Cover);
        self.covers = self.covers.saturating_add(1);
        cx.observe_release(&cover, |this, _, cx| {
            this.covers = this.covers.saturating_sub(1);
            this.report(cx);
        })
        .detach();
        self.report(cx);
        cover
    }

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
        if let Some(report) = &self.report {
            report.cover(self.covers > 0, cx);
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
        project: None,
        stop: Rc::new(move |cx| {
            // Fails when the app ends.
            drop(computer.update(cx, Computer::stop));
        }),
    }
}
