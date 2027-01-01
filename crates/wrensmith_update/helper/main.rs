// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Stands for the app in the tests, and for its engine when it has that name.
//!
//! `WRENSMITH_TEST_WISH` says what it does as a new version that is tried: `crash`, `hang`, `ready` with a
//! version, or `help` for the message about the starts. Without a wish it answers as the app does.

use std::env;
use std::error::Error;
use std::io::{self, Write as _};
use std::process::ExitCode;
use std::time::Duration;

use wrensmith_process::{Environment, Programs, Setup};
use wrensmith_update::{Keys, Source, Starts, Version};

/// Returns where a test tells its versions, when it does.
fn source() -> Option<Source> {
    let given = env::var("WRENSMITH_TEST_SOURCE").ok()?;
    let mut parts = given.split_whitespace().map(str::to_owned);
    let mut key = || {
        Some(Keys {
            key: parts.next()?,
            other: None,
        })
    };
    let (versions, packages) = (key()?, key()?);
    Some(Source {
        address: parts.next()?,
        versions,
        packages,
        app: "eu.wrensmith.Test".into(),
        line: "0.x".into(),
    })
}

fn main() -> Result<ExitCode, Box<dyn Error>> {
    if wrensmith_process::guard::stand_when_asked(env::args_os()) {
        return Ok(ExitCode::SUCCESS);
    }
    let version = env::var("WRENSMITH_TEST_VERSION").unwrap_or_else(|_| "0.2.0".into());
    let me = env::current_exe()?;
    if me
        .file_stem()
        .is_some_and(|name| name == "wrensmith_engine")
    {
        let engine = env::var("WRENSMITH_TEST_ENGINE").unwrap_or(version);
        writeln!(io::stdout(), "wrensmith_engine {engine}")?;
        return Ok(ExitCode::SUCCESS);
    }
    let wish = env::var("WRENSMITH_TEST_WISH").unwrap_or_default();
    match wish.split_once(' ').unwrap_or((&wish, "")) {
        ("crash", _) => std::process::abort(),
        ("hang", _) => {
            // It is stopped, and then this file has to go away too.
            let folder = env::args_os().nth(2).ok_or("no folder")?;
            std::fs::write(std::path::Path::new(&folder).join("left"), "")?;
            // A lock goes when the program is gone, in whatever way.
            let held = env::var_os("WRENSMITH_TEST_HELD").map(std::fs::File::create);
            let held = held.transpose()?;
            held.as_ref().map(std::fs::File::lock).transpose()?;
            std::thread::sleep(Duration::from_mins(5));
        }
        ("ready", version) => writeln!(
            io::stdout(),
            "a line of a library\nwrensmith {version} is ready"
        )?,
        ("help", data) => {
            let environment: Environment = env::vars_os().collect();
            let records = std::path::Path::new(data).join("records");
            let mut setup = Setup::new(environment, me, records);
            setup.asks_the_system = false;
            let programs = Programs::open(setup)?;
            let starts = Starts::begin(data.as_ref(), Version::new(0, 2, 0));
            writeln!(
                io::stdout(),
                "{} {:?}",
                starts.need_help(),
                starts.help(source(), &programs)
            )?;
        }
        _ => {
            let answer = wrensmith_update::answer_when_asked(env::args_os(), &version);
            return Ok(answer.unwrap_or(ExitCode::from(9)));
        }
    }
    Ok(ExitCode::SUCCESS)
}
