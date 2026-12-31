// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The small programs that the tests start in a terminal. The first argument says which one.

use std::env;
use std::error::Error;
use std::ffi::OsString;
use std::fs::File;
use std::io::{self, Read as _, Write as _};
use std::path::Path;
use std::process::ExitCode;
use std::thread;
use std::time::{Duration, Instant};

fn main() -> Result<ExitCode, Box<dyn Error>> {
    // The tests start programs from this program, as the app does.
    if wrensmith_process::guard::stand_when_asked(env::args_os()) {
        return Ok(ExitCode::SUCCESS);
    }
    let arguments: Vec<OsString> = env::args_os().skip(1).collect();
    let task = arguments.first().and_then(|task| task.to_str());
    match (task, arguments.get(1)) {
        (Some("show"), Some(file)) => {
            // The lock tells a test whether this program still runs.
            let lock = File::open(file)?;
            lock.lock_shared()?;
            say(&std::fs::read(file)?)?;
            hear()?;
        }
        (Some("ring"), Some(sign)) => {
            say(b"ready")?;
            // The test makes this file when everything is as it has to be.
            while !Path::new(sign).exists() {
                thread::sleep(Duration::from_millis(5));
            }
            say(b"\x07")?;
            hear()?;
        }
        (Some("flood"), _) => {
            // Without a pause in between, a test only comes to an end once it knows that this began.
            io::stdin().read_line(&mut String::new())?;
            flood(None)?;
        }
        (Some("flood-for"), Some(seconds)) => {
            let seconds = seconds.to_str().unwrap_or_default().parse()?;
            flood(Some(Duration::from_secs(seconds)))?;
        }
        (Some("code"), Some(code)) => {
            say(b"last words")?;
            return Ok(ExitCode::from(
                code.to_str().unwrap_or_default().parse::<u8>()?,
            ));
        }
        _ => return Ok(ExitCode::from(99)),
    }
    Ok(ExitCode::SUCCESS)
}

fn say(bytes: &[u8]) -> io::Result<()> {
    let mut out = io::stdout().lock();
    out.write_all(bytes)?;
    out.flush()
}

/// Writes down what it hears between brackets, so that a test can see each byte.
fn hear() -> io::Result<()> {
    let mut input = io::stdin().lock();
    let mut part = [0; 4096];
    loop {
        let read = input.read(&mut part)?;
        if read == 0 {
            return Ok(());
        }
        let heard = part.get(..read).unwrap_or_default().escape_ascii();
        say(format!("[{heard}]").as_bytes())?;
    }
}

/// Writes lines without a pause, as `yes` does.
fn flood(limit: Option<Duration>) -> io::Result<()> {
    let line = "the same line again and again, with a \x1b[32mcolor\x1b[0m in it\r\n";
    let many = line.repeat(100);
    let begun = Instant::now();
    while limit.is_none_or(|limit| begun.elapsed() < limit) {
        say(many.as_bytes())?;
    }
    Ok(())
}
