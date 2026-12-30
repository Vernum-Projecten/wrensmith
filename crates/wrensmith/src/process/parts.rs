// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Tells that a part of the app stopped while the rest goes on.
//!
//! macOS and Windows end the app when work of GPUI in the background panics. On Linux only
//! that thread ends, and on every system the same holds for a thread that we start ourselves.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use async_channel::{Receiver, Sender};
use gpui_kit::component::notification::NotificationType;
use gpui_kit::{App, Global};

use crate::language::Text;
use crate::messages::{self, Message, Offer, Topic, show_file, words};
use crate::tasks;

/// Hears about each panic, in the thread where it happens.
#[derive(Clone, Debug)]
pub(super) struct Panics {
    count: Arc<AtomicU32>,
    reports: Sender<Option<PathBuf>>,
}

impl Panics {
    pub(super) fn new() -> (Self, Receiver<Option<PathBuf>>) {
        let (reports, heard) = async_channel::bounded(1);
        let count = Arc::default();
        (Self { count, reports }, heard)
    }

    /// Notes a panic. It waits for nothing.
    pub(super) fn note(&self, report: Option<&Path>) {
        self.count.fetch_add(1, Ordering::Relaxed);
        match self.reports.try_send(report.map(Path::to_owned)) {
            // One message is enough for several panics at once.
            Ok(()) | Err(_) => {}
        }
    }

    fn count(&self) -> u32 {
        self.count.load(Ordering::Relaxed)
    }
}

/// How many panics there were, and how many of them the person knows.
struct Parts {
    panics: Panics,
    known: u32,
}

impl Global for Parts {}

/// Shows a message for each panic that the app survives.
pub(super) fn listen(panics: Panics, heard: Receiver<Option<PathBuf>>, cx: &mut App) {
    cx.set_global(Parts { panics, known: 0 });
    let task = cx.spawn(async move |cx| {
        while let Ok(report) = heard.recv().await {
            cx.update(|cx| {
                let count = cx.global::<Parts>().panics.count();
                messages::show(message(report, count), cx);
            });
        }
    });
    tasks::keep(task, cx);
}

/// Whether there was a panic whose message the person did not close.
pub(super) fn has_untold(cx: &App) -> bool {
    cx.try_global::<Parts>()
        .is_some_and(|parts| parts.panics.count() > parts.known)
}

fn message(report: Option<PathBuf>, count: u32) -> Message {
    let saved = if report.is_some() {
        Text::new("stopped.report")
    } else {
        Text::new("stopped.nothing")
    };
    let offer = report.map(|report| Offer {
        id: "show-report",
        name: Text::new("stopped.show_report"),
        act: Rc::new(move |cx| show_file(report.clone(), cx)),
    });
    Message {
        topic: Topic::PartStopped,
        kind: NotificationType::Error,
        title: words(Text::new("part_stopped.title")),
        lines: vec![words(Text::new("part_stopped.what_to_do")), words(saved)],
        offers: offer.into_iter().collect(),
        on_close: Some(Rc::new(move |cx| cx.global_mut::<Parts>().known = count)),
    }
}
