// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The program that the app starts for the view of a scene.

use std::io::{self, Write as _};
use std::process::ExitCode;

fn main() -> ExitCode {
    // Each package is checked with this before it goes out.
    if std::env::args_os()
        .nth(1)
        .is_some_and(|word| word == "--version")
    {
        let _said = writeln!(
            io::stdout(),
            "wrensmith_engine {}",
            env!("CARGO_PKG_VERSION")
        );
        return ExitCode::SUCCESS;
    }
    wrensmith_engine::run(|_| {}).code().into()
}
