// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The start of one process, which each system does in its own way.
//!
//! - `linux`: a new session, with the standard library
//! - `macos`: a new session, without a copy of the app in between
//! - `order`: what the app tells the new process there, and on Linux for a terminal
//! - `hand_over`: gives it the order and waits for the answer
//! - `starter`: the short part of that start that runs in the new process
//! - `windows`: a job object

#[cfg(unix)]
mod hand_over;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(unix)]
mod order;
#[cfg(unix)]
mod starter;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub(super) use linux::start;
#[cfg(target_os = "macos")]
pub(super) use macos::start;
#[cfg(unix)]
pub(crate) use starter::become_program;
#[cfg(windows)]
pub(super) use windows::start;

use std::io::Read;

use super::PipeWriter;

/// Is a process that was just started, with our ends of its pipes.
pub(super) struct Process {
    pub(super) id: u32,
    pub(super) input: Option<PipeWriter>,
    pub(super) output: Option<Box<dyn Read + Send>>,
    pub(super) errors: Option<Box<dyn Read + Send>>,
    #[cfg(windows)]
    pub(super) child: Box<dyn process_wrap::std::ChildWrapper>,
}

fn boxed(pipe: impl Read + Send + 'static) -> Box<dyn Read + Send> {
    Box::new(pipe)
}

/// Returns the command without what differs between the systems.
#[cfg(not(target_os = "macos"))]
#[expect(
    clippy::disallowed_types,
    reason = "this is the one place that starts programs"
)]
fn command(blueprint: &super::Blueprint) -> std::process::Command {
    use std::process::Stdio;

    use super::{Input, Output};
    let mut command = std::process::Command::new(&blueprint.program);
    let pipe = |wanted: Output| match wanted {
        Output::Ignore => Stdio::null(),
        Output::Keep { .. } | Output::Direct => Stdio::piped(),
    };
    command
        .args(&blueprint.arguments)
        .env_clear()
        .envs(blueprint.environment.iter())
        .current_dir(&blueprint.folder)
        .stdin(match blueprint.input {
            Input::Nothing => Stdio::null(),
            Input::Open => Stdio::piped(),
        })
        .stdout(pipe(blueprint.output))
        .stderr(pipe(blueprint.errors));
    command
}
