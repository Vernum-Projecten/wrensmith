// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Asking for trust once, and again when it matters (PRJ-4, GIT-6, threats T-1, T-2 and T-16).
//!
//! - `place`: a project and the answers about it, in a folder of its own
//! - `answers`: what is remembered, and what asks again
//! - `programs`: the settings of Cargo, `rustup` and `rust-analyzer`
//! - `git`: the settings and hooks of Git
//! - `owner`: a repository of somebody else, beside the real Git
//! - `real_git`: the same beside the real Git

mod answers;
mod git;
mod owner;
pub(crate) mod place;
mod programs;
mod real_git;
mod taken;
