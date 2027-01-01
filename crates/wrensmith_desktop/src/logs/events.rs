// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;

use tracing::{Metadata, Subscriber};
use tracing_subscriber::Layer as _;
use tracing_subscriber::filter::{FilterFn, LevelFilter};
use tracing_subscriber::fmt::format::Writer;
use tracing_subscriber::fmt::time::FormatTime;
use tracing_subscriber::layer::SubscriberExt as _;

use super::LogOptions;
use super::libraries::{self, Libraries};
use super::worker::Lines;
use crate::clock::{Clock, timestamp};

/// Turns events of our own crates into lines, and notes where a library reported an error.
pub(super) fn collect(lines: Lines, options: &LogOptions) -> impl Subscriber + Send + Sync + use<> {
    let level = options.level;
    let ours = FilterFn::new(move |event: &Metadata<'_>| *event.level() <= level && is_ours(event))
        .with_max_level_hint(LevelFilter::from_level(level));
    let theirs = FilterFn::new(libraries::is_error).with_max_level_hint(LevelFilter::ERROR);
    let errors = Libraries::new(lines.clone(), options.clock).with_filter(theirs);
    let layer = tracing_subscriber::fmt::layer()
        .with_ansi(false)
        .with_timer(Time(options.clock))
        .with_writer(move || lines.clone());
    tracing_subscriber::registry()
        .with(layer.with_filter(ours))
        .with(errors)
}

/// Whether our own code made the event. A library can choose any target, and not its module.
pub(super) fn is_ours(event: &Metadata<'_>) -> bool {
    is_our_crate(event.target()) && event.module_path().is_some_and(is_our_crate)
}

pub(super) fn is_our_crate(path: &str) -> bool {
    path.strip_prefix("wrensmith")
        .is_some_and(|rest| rest.is_empty() || rest.starts_with("::") || rest.starts_with('_'))
}

struct Time(Clock);

impl FormatTime for Time {
    fn format_time(&self, writer: &mut Writer<'_>) -> fmt::Result {
        write!(writer, "{:.3}", timestamp((self.0)()))
    }
}
