// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Tests of `wrensmith_desktop` with real processes, which die in real ways.

#![expect(
    clippy::panic_in_result_fn,
    reason = "a test uses `?` for its setup and an assertion for its answer"
)]

mod crashes;
mod logs;
mod other_process;
mod runs;
mod starts;
mod trash;

use std::time::{Duration, SystemTime};

use wrensmith_desktop::About;
use wrensmith_project::Build;

type Outcome = Result<(), Box<dyn std::error::Error>>;

/// Much longer than anything here takes, so a slow computer does not fail the tests.
const LONG: Duration = Duration::from_secs(30);

fn clock() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_millis(1_798_539_302_123)
}

fn about(build: Build) -> About {
    About {
        version: "1.2.3".to_owned(),
        build,
        system: "TestOS 5".to_owned(),
    }
}
