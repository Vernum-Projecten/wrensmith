// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the app says after it stopped unexpectedly.
//!
//! One calm message tells about all of those runs together. It comes back at each start until
//! a person closes it.

#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::notification::NotificationType;
use gpui_kit::{App, AppContext};
use wrensmith_desktop::run::{BadEnd, Run};

use crate::language::Text;
use crate::messages::{self, Message, Offer, Topic, Words, show_file, words};
use crate::tasks;

/// Looks for runs that ended badly, and tells about them.
pub(crate) fn look(run: Arc<Run>, cx: &mut App) {
    let ends = cx.background_spawn(async move {
        run.earlier_bad_ends().unwrap_or_else(|error| {
            // Without the folder there is nothing to say for sure, so nothing is said.
            tracing::warn!(%error, "earlier runs cannot be looked at");
            Vec::new()
        })
    });
    let task = cx.spawn(async move |cx| {
        let ends = ends.await;
        if !ends.is_empty() {
            tracing::warn!(count = ends.len(), "earlier runs ended badly");
            cx.update(|cx| messages::show(message(ends), cx));
        }
    });
    tasks::keep(task, cx);
}

/// Returns one message about every bad end, the newest first.
fn message(ends: Vec<BadEnd>) -> Message {
    let crashes = ends.iter().filter(|end| !end.came_to_its_end()).count();
    let crashes = u64::try_from(crashes).unwrap_or(u64::MAX);
    // A log or report can be gone already, because they have a size limit together.
    let report = ends.iter().find_map(|end| end.reports().last().cloned());
    let log = ends.iter().find_map(|end| end.logs().last().cloned());
    let (text, offer) = match (report, log) {
        (Some(report), _) => (
            Text::new("stopped.report"),
            Some(show(
                "show-report",
                Text::new("stopped.show_report"),
                report,
            )),
        ),
        (None, Some(log)) => (
            Text::new("stopped.log"),
            Some(show("show-log", Text::new("stopped.show_log"), log)),
        ),
        (None, None) => (Text::new("stopped.nothing"), None),
    };
    let title: Words = if crashes == 0 {
        words(Text::new("stopped.earlier_part"))
    } else {
        Rc::new(move || Text::new("stopped.title").count(crashes, &[]))
    };
    let ends = RefCell::new(ends);
    Message {
        topic: Topic::Stopped,
        kind: NotificationType::Info,
        title,
        lines: vec![words(text)],
        offers: offer.into_iter().collect(),
        on_close: Some(Rc::new(move |cx| forget(ends.take(), cx))),
    }
}

fn show(id: &'static str, name: Text, file: PathBuf) -> Offer {
    Offer {
        id,
        name,
        act: Rc::new(move |cx| show_file(file.clone(), cx)),
    }
}

/// Notes that the person knows, so that the next start says nothing.
fn forget(ends: Vec<BadEnd>, cx: &App) {
    cx.background_spawn(async move {
        for end in ends {
            if let Err(error) = end.dismiss() {
                tracing::warn!(%error, "the message about an earlier run will come again");
            }
        }
    })
    .detach();
}
