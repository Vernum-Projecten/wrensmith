// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;

use tracing::level_filters::LevelFilter;
use tracing::{Level, Metadata};
use tracing_subscriber::Layer as _;
use tracing_subscriber::filter::FilterFn;
use tracing_subscriber::layer::SubscriberExt as _;
use tracing_subscriber::util::{SubscriberInitExt as _, TryInitError};

/// Set to anything, it adds what only helps to look for a mistake, which a development build always
/// writes. Set to `all`, it adds the warnings of Bevy and the libraries under it too. Only a development
/// build does that, because they hold content of the project.
const SWITCH: &str = "WRENSMITH_ENGINE_LOG";

/// Writes our own events to the standard error, where the app reads them.
///
/// Bevy and the libraries under it write names and values of the project in their messages, so
/// theirs stay out. That is why this is not Bevy's `LogPlugin`: it also follows `RUST_LOG`, and
/// a person who makes games has often set that. The app puts the time in front of each line.
///
/// # Errors
///
/// Returns an error when another log is there already. Ours would then never reach the app.
pub(super) fn start() -> Result<(), TryInitError> {
    let switch = std::env::var_os(SWITCH);
    let level = if cfg!(debug_assertions) || switch.is_some() {
        LevelFilter::DEBUG
    } else {
        LevelFilter::INFO
    };
    let all = cfg!(debug_assertions) && switch.is_some_and(|it| it == "all");
    let ours = FilterFn::new(move |event: &Metadata<'_>| {
        let is_ours = event
            .module_path()
            .is_some_and(|module| module.starts_with(env!("CARGO_CRATE_NAME")));
        is_ours || (all && *event.level() <= Level::WARN)
    });
    let lines = tracing_subscriber::fmt::layer()
        .with_ansi(false)
        .without_time()
        .with_writer(io::stderr)
        .with_filter(ours)
        .with_filter(level);
    tracing_subscriber::registry().with(lines).try_init()
}
