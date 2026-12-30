// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Work on the interface thread that lives as long as the app.
//!
//! A detached task can outlive the app, and GPUI panics when it then asks for it. A task that
//! the app itself holds is cancelled together with the app.

use gpui_kit::{App, Global, Task};

#[derive(Default)]
struct Kept(Vec<Task<()>>);

impl Global for Kept {}

/// Lets a task go on until it is done or the app is gone.
pub(crate) fn keep(task: Task<()>, cx: &mut App) {
    let kept = &mut cx.default_global::<Kept>().0;
    kept.retain(|task| !task.is_ready());
    kept.push(task);
}
