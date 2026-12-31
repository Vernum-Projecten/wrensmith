// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Stands for the app in the tests, which starts its programs through itself on macOS.

fn main() {
    let _stood: bool = wrensmith_process::guard::stand_when_asked(std::env::args_os());
}
