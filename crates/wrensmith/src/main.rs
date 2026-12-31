// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Starts Wrensmith.

// A console window would open beside the app on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::io::{self, Write as _};
use std::process::ExitCode;

fn main() -> ExitCode {
    // The app starts itself a second time to look after the programs that it started.
    if wrensmith_process::guard::stand_when_asked(std::env::args_os()) {
        return ExitCode::SUCCESS;
    }
    // The app that is installed starts a new one this way before it takes its place.
    if let Some(code) =
        wrensmith_update::answer_when_asked(std::env::args_os(), env!("CARGO_PKG_VERSION"))
    {
        return code;
    }
    // Each package is checked with this before it goes out.
    if std::env::args_os()
        .nth(1)
        .is_some_and(|word| word == "--version")
    {
        let _said = writeln!(io::stdout(), "wrensmith {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    wrensmith::run();
    ExitCode::SUCCESS
}
