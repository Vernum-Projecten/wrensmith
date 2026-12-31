// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Tests of the public side of `wrensmith_git`, with the real Git in temporary folders.
//!
//! Nothing here reads a setting, a key or a name of the person at this computer, and nothing leaves it.

#![expect(
    clippy::panic_in_result_fn,
    reason = "a test uses `?` for its setup and an assertion for its answer"
)]

mod anytime;
mod beside;
mod branches;
mod changes;
mod commit;
mod copy;
#[cfg(target_os = "macos")]
mod disks;
// A hook ends the Git around it, and the shell of Git for Windows cannot do that.
#[cfg(unix)]
mod ended;
#[cfg(unix)]
mod gap;
mod gone;
mod killed;
mod left;
mod locks;
mod lost;
mod mixed;
mod names;
mod nested;
mod odd;
mod picks;
mod servers;
mod speed;
mod state;
mod steps;
mod support;
mod throwing;
mod thrown;
mod tools;
mod twins;
mod web;
