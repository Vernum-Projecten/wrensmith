// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Stands for the app and for the engine in `try.ps1`: it says its version, or runs for some seconds.

fn main() {
    if let Some(seconds) = std::env::args().nth(1).and_then(|word| word.parse().ok()) {
        std::thread::sleep(std::time::Duration::from_secs(seconds));
    }
    println!("{}", env!("STAND_IN"));
}
