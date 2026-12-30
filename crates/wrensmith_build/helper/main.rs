// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Stands for the app in the tests, because starting programs needs its program file.

fn main() {
    // There is nothing else to do, so it ends either way.
    let _did_its_work: bool = wrensmith_process::guard::stand_when_asked(std::env::args_os());
}
