// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Parts of the start that failed, while a person can still work.

use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::notification::NotificationType;
use gpui_kit::{App, AppContext};
use wrensmith_desktop::logs::LogFlusher;

use super::end::Kept;
use crate::language::Text;
use crate::messages::{self, Message, Topic, words};
use crate::tasks;

/// How long to wait for the first lines of the log before asking whether they arrived.
const FIRST_LINES: Duration = Duration::from_secs(5);

/// What does not work until the next start.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Trouble {
    /// The home folder is not known, so nothing can be kept.
    NoHome,
    /// A second start cannot find this app.
    SecondStart,
    /// The next start would not notice a crash of this one.
    NotNoticed,
    /// Windows do not open where they were.
    Places,
    /// Nothing is written to the log.
    Logs,
}

impl Trouble {
    fn text(self) -> Text {
        match self {
            Self::NoHome => Text::new("start.trouble.no_home"),
            Self::SecondStart => Text::new("start.trouble.second_start"),
            Self::NotNoticed => Text::new("start.trouble.not_noticed"),
            Self::Places => Text::new("start.trouble.places"),
            Self::Logs => Text::new("start.trouble.logs"),
        }
    }
}

/// Says in one message what does not work.
pub(super) fn tell(mut troubles: Vec<Trouble>, logs: Option<LogFlusher>, cx: &mut App) {
    let Some(logs) = logs else {
        show(&troubles, cx);
        return;
    };
    let first_lines = cx.background_spawn(async move { logs.flush(FIRST_LINES) });
    let task = cx.spawn(async move |cx| {
        first_lines.await;
        cx.update(|cx| {
            let logs = cx.try_global::<Kept>().and_then(|kept| kept.logs.as_ref());
            if logs.is_some_and(|logs| logs.problem().is_some()) {
                troubles.push(Trouble::Logs);
            }
            show(&troubles, cx);
        });
    });
    tasks::keep(task, cx);
}

fn show(troubles: &[Trouble], cx: &mut App) {
    if troubles.is_empty() {
        return;
    }
    let mut lines: Vec<_> = troubles.iter().map(|one| words(one.text())).collect();
    // The home folder has its own advice.
    if !troubles.contains(&Trouble::NoHome) {
        lines.push(words(Text::new("start.trouble.what_to_do")));
    }
    let message = Message {
        topic: Topic::Start,
        kind: NotificationType::Warning,
        title: Rc::new(|| Text::new("start.trouble.title").into()),
        lines,
        offers: Vec::new(),
        on_close: None,
    };
    messages::show(message, cx);
}
