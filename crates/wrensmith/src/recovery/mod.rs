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
use wrensmith_desktop::run::{BadEnd, LostWork, Run};
use wrensmith_project::Foreign;

use crate::language::Text;
use crate::messages::{self, Message, Offer, Topic, Words, show_file, words};
use crate::tasks;

/// The most scenes that a message names.
const MOST_NAMES: usize = 5;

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
    let lost: Vec<_> = ends.iter().filter_map(BadEnd::lost_work).collect();
    let is_lost = !lost.is_empty();
    let (sure, unsure): (Vec<_>, Vec<_>) =
        lost.into_iter().flatten().partition(|lost| lost.is_sure);
    let is_sure = !sure.is_empty() || unsure.is_empty();
    let mut lines = Vec::new();
    if is_lost && is_sure {
        lines.push(lost_work(Text::new("stopped.lost.scenes"), &sure));
        lines.push(words(Text::new("stopped.lost.what_to_do")));
    }
    if !unsure.is_empty() {
        lines.push(lost_work(Text::new("stopped.lost.unsure"), &unsure));
    }
    lines.push(words(text));
    let title: Words = if crashes == 0 && is_lost {
        words(if is_sure {
            Text::new("stopped.lost.title")
        } else {
            Text::new("stopped.lost.maybe_title")
        })
    } else if crashes == 0 {
        words(Text::new("stopped.earlier_part"))
    } else {
        Rc::new(move || Text::new("stopped.title").count(crashes, &[]))
    };
    let ends = RefCell::new(ends);
    Message {
        topic: Topic::Stopped,
        kind: if is_lost {
            NotificationType::Warning
        } else {
            NotificationType::Info
        },
        title,
        lines,
        offers: offer.into_iter().collect(),
        on_close: Some(Rc::new(move |cx| forget(ends.take(), cx))),
    }
}

/// Returns the name of a file for the screen, without its folders.
fn name(file: &str) -> String {
    let name = file.rsplit(['/', '\\']).next().unwrap_or(file);
    Foreign::<String>::from(name).to_string()
}

/// Names the scenes with such work.
fn lost_work(text: Text, lost: &[&LostWork]) -> Words {
    let mut names: Vec<_> = lost.iter().map(|lost| name(&lost.file)).collect();
    if names.is_empty() {
        return words(Text::new("stopped.lost.unnamed"));
    }
    let more = names.split_off(names.len().min(MOST_NAMES)).len();
    Rc::new(move || {
        let mut names = names.join(", ");
        if more > 0 {
            let more = u64::try_from(more).unwrap_or(u64::MAX);
            names = Text::new("reason.and_more")
                .count(more, &[("names", &names)])
                .to_string();
        }
        text.with(&[("names", &names)])
    })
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
