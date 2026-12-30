// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Starts Wrensmith.

// A console window would open beside the app on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // The app starts itself a second time to look after the programs that it started.
    if wrensmith_process::guard::stand_when_asked(std::env::args_os()) {
        return;
    }
    wrensmith::run();
}
