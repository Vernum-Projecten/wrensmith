// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The environment of the user, which every program gets.
//!
//! - `variables`: names and values, which never reach a log
//! - `appimage`: takes out what an `AppImage` added for itself
//! - `answer`: reads what a shell printed
//! - `shell`: asks the login shell of the user, on macOS and Linux
//! - `present`: joins the present values on Windows with those of the app
//! - `registry`: reads those present values, on Windows
//! - `store`: asks in the background and keeps the answer

#[cfg(unix)]
mod answer;
#[cfg(unix)]
mod appimage;
#[cfg(any(windows, test))]
mod present;
#[cfg(windows)]
mod registry;
#[cfg(unix)]
mod shell;
mod store;
mod variables;

#[cfg(unix)]
pub(crate) use shell::shell_of_the_user;
pub(crate) use store::{Answer, FIRST, Store, ask, too_late};
pub use store::{EnvironmentProblem, Origin, ShellError, Source};
pub use variables::Environment;
#[cfg(windows)]
pub(crate) use variables::folder_of_windows;
