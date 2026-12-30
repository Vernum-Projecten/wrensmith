// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Stands for the app in the tests: it starts programs on macOS, and brings questions of Git to the test.

use std::process::ExitCode;

use wrensmith_git::ask::{Begin, VARIABLE, answer_for_git};

fn main() -> ExitCode {
    if wrensmith_process::guard::stand_when_asked(std::env::args_os()) {
        return ExitCode::SUCCESS;
    }
    match answer_for_git(std::env::args_os(), std::env::var_os(VARIABLE)) {
        Begin::End(code) => code,
        Begin::AsTheApp(_ready) => ExitCode::FAILURE,
    }
}
