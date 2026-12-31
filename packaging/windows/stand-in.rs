// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Stands for the app and for the engine in `try.ps1`: it says its version, or runs for some seconds.

fn main() {
    let word = std::env::args().nth(1).unwrap_or_default();
    if word == "--version" {
        return println!("{}", env!("STAND_IN"));
    }
    if let Ok(seconds) = word.parse() {
        std::thread::sleep(std::time::Duration::from_secs(seconds));
    }
    println!("{}", env!("STAND_IN").rsplit(' ').next().unwrap_or_default());
}
