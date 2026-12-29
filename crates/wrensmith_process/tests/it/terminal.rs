// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A program in a real pseudo-terminal, started by `alacritty_terminal`.

use alacritty_terminal::event::WindowSize;
use alacritty_terminal::tty::{self, Options, Pty, Shell};
use wrensmith_process::{ForTerminal, Word};

use crate::support::{Answer, App, HELPER, is_freed};

#[expect(clippy::disallowed_methods, reason = "this plays the terminal")]
fn open(ready: ForTerminal) -> std::io::Result<Pty> {
    let options = Options {
        shell: Some(Shell::new(ready.program, ready.arguments)),
        working_directory: Some(ready.folder),
        env: ready.environment.into_iter().collect(),
        #[cfg(windows)]
        escape_args: ready.escape_arguments,
        ..Options::default()
    };
    let size = WindowSize {
        num_lines: 24,
        num_cols: 80,
        cell_width: 8,
        cell_height: 16,
    };
    tty::new(&options, size, 0)
}

/// Waits until a file is there, because the terminal itself says nothing.
fn appears(file: &std::path::Path) -> bool {
    let begun = std::time::Instant::now();
    while begun.elapsed() < crate::support::LONG {
        if crate::support::is_held(file).unwrap_or(false) {
            return true;
        }
        std::thread::yield_now();
    }
    false
}

#[test]
fn a_program_in_the_terminal_ends_with_the_app() -> Answer {
    let app = App::new()?;
    let programs = app.open()?;
    let start = app
        .start(HELPER)?
        .argument(Word::fixed("family"))
        .argument(Word::path(&app.path("mine"))?)
        .argument(Word::path(&app.path("child"))?);
    let pty = open(programs.for_terminal(start)?)?;
    #[cfg(unix)]
    let adopted = programs.adopt("helper", pty.child().id())?;
    #[cfg(windows)]
    let adopted = programs.adopt(pty.child_watcher().raw_handle())?;
    assert!(appears(&app.path("mine")));
    programs.end_all(std::time::Duration::ZERO)?;
    assert!(is_freed(&app.path("mine"))? && is_freed(&app.path("child"))?);
    drop((adopted, pty));
    Ok(())
}

/// The terminal can only add to the environment of the app, so the start takes things out.
#[cfg(unix)]
#[test]
fn a_program_in_the_terminal_gets_the_same_environment() -> Answer {
    // `alacritty_terminal` hands on the environment of this test, so the app has that one.
    let mut app = App::new()?;
    let missing = ["SHELL", "HOME", "PATH"];
    let own: Vec<_> = std::env::vars_os()
        .filter(|(name, _)| !missing.iter().any(|known| name == known))
        .collect();
    app.variables.extend(own);
    let name = "CARGO_PKG_NAME";
    let programs = app.open()?;
    let file = app.path("answer");
    let print = app.program(
        "print",
        "/usr/bin/env > \"$1.new\"; mv \"$1.new\" \"$1\"; exec sleep 1000",
    )?;
    let start = app
        .start(print)?
        .argument(Word::path(&file)?)
        .set("ADDED", Word::fixed("a b"))
        .unset(name);
    let ready = programs.for_terminal(start)?;
    assert_eq!(ready.program, "/usr/bin/env");
    let pty = open(ready)?;
    let adopted = programs.adopt("print", pty.child().id())?;
    let begun = std::time::Instant::now();
    while !file.exists() && begun.elapsed() < crate::support::LONG {
        std::thread::yield_now();
    }
    let answer = std::fs::read_to_string(&file)?;
    let lines: Vec<&str> = answer.lines().collect();
    assert!(lines.contains(&"ADDED=a b"));
    assert!(
        lines
            .iter()
            .any(|line| line.starts_with("PATH=/from/the/shell:"))
    );
    assert!(!lines.iter().any(|line| line.starts_with("CARGO_PKG_NAME=")));
    adopted.end(std::time::Duration::ZERO)?;
    drop(pty);
    Ok(())
}

/// Windows would try `C:\Program.exe` first, and `cmd.exe` would read a `&`.
#[cfg(windows)]
#[test]
fn a_batch_file_runs_in_the_terminal() -> Answer {
    let app = App::new()?;
    let file = app.path("my tool.cmd");
    std::fs::write(&file, format!("@\"{HELPER}\" hold %1\r\n"))?;
    let held = app.path("a & b");
    let programs = app.open()?;
    let start = app.start(&file)?.argument(Word::path(&held)?);
    let pty = open(programs.for_terminal(start)?)?;
    let adopted = programs.adopt(pty.child_watcher().raw_handle())?;
    assert!(appears(&held));
    adopted.end();
    assert!(is_freed(&held)?);
    drop(pty);
    Ok(())
}
