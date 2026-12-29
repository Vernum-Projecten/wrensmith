// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a start of the app was asked to open.
//!
//! This is the one place where the paths of the first start and of later ones arrive.

use std::path::PathBuf;

use gpui_kit::{App, Global};
use wrensmith_desktop::start::Request;

/// The paths of the newest start that named any.
#[derive(Default)]
pub(super) struct Asked(
    #[cfg_attr(not(test), expect(dead_code, reason = "issue #88 opens them"))]
    pub(super)  Vec<PathBuf>,
);

impl Global for Asked {}

/// Makes the request of this process from its arguments.
pub(super) fn request(arguments: impl Iterator<Item = PathBuf>) -> Request {
    // NOTE: no specification governs this: our own design. Without paths the app still comes
    // to the front, which is the rest of what a start asks for.
    Request::open(arguments).unwrap_or_default()
}

/// Keeps what a start asked for.
pub(super) fn keep(request: &Request, cx: &mut App) {
    let paths: Vec<_> = request.paths().map(ToOwned::to_owned).collect();
    if paths.is_empty() {
        return;
    }
    // The number only: a path can hold the name of a project or a person.
    tracing::info!(count = paths.len(), "a start asked to open something");
    // TODO(#88): open the project, and say so when a path is none.
    cx.set_global(Asked(paths));
}
