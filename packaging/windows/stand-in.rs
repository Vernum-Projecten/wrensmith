// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Stands for the app and for the engine in `try.ps1`: it says its version, or runs for some seconds. It also
//! writes its name and version in the file that `STAND_IN_TRACE` names.

use std::env;
use std::io::Write as _;

fn main() {
    let is_tried = env::args().any(|word| word == "--self-check");
    if let Some(trace) = env::var_os("STAND_IN_TRACE").filter(|_| !is_tried) {
        let name = env::current_exe().expect("a program");
        let name = name.file_stem().expect("a name").to_string_lossy();
        let mut trace = std::fs::File::options().create(true).append(true).open(trace).expect("the file");
        writeln!(trace, "{name} {}", env!("STAND_IN")).expect("a line");
    }
    if let Some(seconds) = env::args().nth(1).and_then(|word| word.parse().ok()) {
        std::thread::sleep(std::time::Duration::from_secs(seconds));
    }
    match env::args().nth(1).as_deref() {
        // The version that ends with .9 is broken, and the one with .8 hangs.
        Some("--self-check") if env!("STAND_IN").ends_with(".8") => {
            std::thread::sleep(std::time::Duration::from_secs(600));
        }
        Some("--self-check") if env!("STAND_IN").ends_with(".9") => std::process::exit(3),
        Some("--self-check") => println!("wrensmith {} is ready", env!("STAND_IN")),
        _ => println!("{}", env!("STAND_IN")),
    }
}
