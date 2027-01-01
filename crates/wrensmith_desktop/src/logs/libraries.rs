// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Errors that a library reports: the place in its code, and never its words.
//!
//! Without them a part of the app can fail for months and nobody knows. The words can hold a path or the
//! contents of a file, and nobody can tell which ones do.

use std::collections::HashSet;
use std::fmt;
use std::io::Write as _;
use std::sync::{Mutex, PoisonError};

use tracing::field::{Field, Visit};
use tracing::{Event, Level, Metadata, Subscriber};
use tracing_log::{LogTracer, NormalizeEvent as _, log};
use tracing_subscriber::Layer;
use tracing_subscriber::layer::Context;

use super::events::is_ours;
use super::worker::Lines;
use crate::clock::{Clock, timestamp};

/// Lets errors of libraries that use `log`, as GPUI does, arrive as events.
pub(super) fn hear() {
    // NOTE: log::set_logger; it only fails when the process has one already.
    drop(LogTracer::init_with_filter(log::LevelFilter::Error));
}

/// Whether a library reported an error.
pub(super) fn is_error(event: &Metadata<'_>) -> bool {
    *event.level() == Level::ERROR && !is_ours(event)
}

/// Writes each place once. A library can report the same error for every picture.
pub(super) struct Libraries {
    lines: Lines,
    clock: Clock,
    seen: Mutex<HashSet<String>>,
}

impl Libraries {
    pub(super) fn new(lines: Lines, clock: Clock) -> Self {
        Self {
            lines,
            clock,
            seen: Mutex::default(),
        }
    }
}

impl<S: Subscriber> Layer<S> for Libraries {
    fn on_event(&self, event: &Event<'_>, _: Context<'_, S>) {
        let place = place(event);
        let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        if !seen.insert(place.clone()) {
            return;
        }
        drop(seen);
        let time = timestamp((self.clock)());
        let line = format!("{time:.3} ERROR a library reported an error at {place}");
        // Lines takes everything, and counts what it loses.
        drop(self.lines.clone().write_all(line.as_bytes()));
    }
}

/// Returns the file with the name of its crate and the line, or the module.
fn place(event: &Event<'_>) -> String {
    let normal = event.normalized_metadata();
    let metadata = normal.as_ref().unwrap_or_else(|| event.metadata());
    // `tracing-log` leaves an address out that does not live for ever, and has it in these fields.
    let mut found = Found::default();
    event.record(&mut found);
    let file = found.file.as_deref().or_else(|| metadata.file());
    let line = found.line.or_else(|| metadata.line().map(u64::from));
    match (file, line) {
        (Some(file), Some(line)) => format!("{}:{line}", inside_its_crate(file)),
        _ => metadata.target().to_owned(),
    }
}

/// Leaves out where the computer that built the app keeps the crate.
fn inside_its_crate(file: &str) -> String {
    let parts: Vec<_> = file.split(['/', '\\']).collect();
    let is_inside = |part: &str| matches!(part, "src" | "tests" | "examples" | "benches");
    let first = parts.iter().rposition(|part| is_inside(part));
    let first = first.unwrap_or(parts.len()).saturating_sub(1);
    parts.get(first..).unwrap_or_default().join("/")
}

#[derive(Default)]
struct Found {
    file: Option<String>,
    line: Option<u64>,
}

impl Visit for Found {
    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "log.file" {
            self.file = Some(value.to_owned());
        }
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        if field.name() == "log.line" {
            self.line = Some(value);
        }
    }

    /// The words of the event, which stay out.
    fn record_debug(&mut self, _: &Field, _: &dyn fmt::Debug) {}
}
