// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The program that the app starts for the view of a scene.

use std::process::ExitCode;

fn main() -> ExitCode {
    wrensmith_engine::run(|_| {})
}
