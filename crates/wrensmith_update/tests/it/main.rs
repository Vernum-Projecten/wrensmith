// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Tests of the public side of `wrensmith_update`, with a server on this computer (Q-7).
//!
//! The keys are made for each test and thrown away. Nothing leaves this computer, and nothing is
//! installed: on Windows the tests end where `msiexec` begins. Only `installing` goes on, when
//! `packaging/windows/try.ps1` asks for it.

#![expect(
    clippy::panic_in_result_fn,
    reason = "a test uses `?` for its setup and an assertion for its answer"
)]

mod answers;
mod choices;
mod disk;
mod disks;
mod full;
#[cfg(windows)]
mod installing;
mod keeping;
mod kept;
mod package;
#[cfg(unix)]
mod placing;
mod release;
mod server;
mod stopped;
mod support;
mod transfer;
mod trying;
