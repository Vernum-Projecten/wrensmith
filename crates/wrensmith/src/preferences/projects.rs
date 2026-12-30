// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the open projects say wrongly about settings, which the person has to know.
//!
//! No setting of today can stand in a project, so nothing here changes the app. Only a project
//! that the person trusts is read. Each one has its own thread, so a disk that is away holds up
//! neither the settings of the person nor another project.

use std::sync::Arc;
use std::thread;

use gpui_kit::{App, Task};
use wrensmith_project::ProjectRoot;

use super::job::Files;
use super::trouble::Found;
use super::{Preferences, QUIET, tell};
use crate::{projects, tasks};

/// A trusted project with a window.
pub(super) struct Open {
    root: ProjectRoot,
    /// What is wrong in its files.
    found: Vec<Found>,
    look: tasks::Look,
    _listens: Task<()>,
}

impl Open {
    fn begin(files: Arc<Files>, root: ProjectRoot, cx: &App) -> Self {
        let find = {
            let root = root.clone();
            move |last: Option<&Vec<Found>>| {
                let found = files.read_project(&root);
                if found.is_empty() || last == Some(&found) {
                    return found;
                }
                // Many programs save a file in several steps, and half of it looks wrong.
                thread::sleep(QUIET);
                files.read_project(&root)
            }
        };
        let (look, changes) = tasks::Look::begin("project settings", find, cx);
        let of = root.clone();
        let listens = cx.spawn(async move |cx| {
            while let Ok(found) = changes.recv().await {
                cx.update(|cx| take(&of, found, cx));
            }
        });
        Self {
            root,
            found: Vec::new(),
            look,
            _listens: listens,
        }
    }

    pub(super) fn found(&self) -> &[Found] {
        &self.found
    }

    pub(super) fn look(&self) -> &tasks::Look {
        &self.look
    }
}

/// Follows which projects are open and trusted, from now on.
pub(super) fn connect(cx: &mut App) {
    let projects = projects::the(cx);
    cx.observe(&projects, |projects, cx| {
        if !cx.has_global::<Preferences>() {
            return;
        }
        let trusted = projects.read(cx).trusted(cx);
        follow_only(&trusted, cx);
    })
    .detach();
}

/// Follows the files of these projects, and of no others.
fn follow_only(trusted: &[ProjectRoot], cx: &mut App) {
    let this = cx.global_mut::<Preferences>();
    this.projects.retain(|open| trusted.contains(&open.root));
    let is_new = |root: &&ProjectRoot| !this.projects.iter().any(|open| open.root == **root);
    let new: Vec<_> = trusted.iter().filter(is_new).cloned().collect();
    let files = Arc::clone(&this.files);
    for root in new {
        let open = Open::begin(Arc::clone(&files), root, cx);
        cx.global_mut::<Preferences>().projects.push(open);
    }
    // It takes back what the app told about a project that is gone.
    tell(cx);
}

/// Tells what a project has wrong now, when it is still open.
fn take(root: &ProjectRoot, found: Vec<Found>, cx: &mut App) {
    let this = cx.global_mut::<Preferences>();
    if let Some(open) = this.projects.iter_mut().find(|open| open.root == *root) {
        open.found = found;
        tell(cx);
    }
}
