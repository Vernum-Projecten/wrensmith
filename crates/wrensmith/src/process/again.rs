// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The projects that open again after a restart that a person asked for in the app.
//!
//! The run that ends writes them in a file, and the next one reads it, also when that is the old version again.
//! It removes the file before it opens the first one, so a project that stops the app does that only once.

use std::path::{Path, PathBuf};
use std::{fs, io};

use gpui_kit::{App, Global};
use wrensmith_project::{Access, Folders, save};

use super::later;
use crate::opening::{self, Again};
use crate::projects;
use crate::tasks::{self, LastWork};

const FILE: &str = "open-again.json";

/// What the run before this one left. It waits for the first window.
pub(super) struct Before {
    file: PathBuf,
    projects: Vec<Again>,
}

impl Global for Before {}

impl Before {
    /// Reads the file, or returns nothing when there is none. It waits for the disk.
    pub(super) fn read(folders: &Folders) -> Option<Self> {
        let file = path(folders);
        let read = match fs::read(&file) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return None,
            read => read.and_then(|bytes| Ok(serde_json::from_slice(&bytes)?)),
        };
        let projects = read.unwrap_or_else(|error| {
            tracing::warn!(kind = ?error.kind(), "the projects of before the restart cannot be read");
            Vec::new()
        });
        Some(Self { file, projects })
    }
}

/// Returns where the file stands.
pub(super) fn path(folders: &Folders) -> PathBuf {
    folders.data().join(FILE)
}

/// Returns what writes the open projects down, for the end of the app.
pub(super) fn save_the_open_ones(file: PathBuf, cx: &mut App) -> Option<LastWork> {
    let projects = projects::the(cx).read(cx).to_open_again(cx);
    if projects.is_empty() {
        return None;
    }
    Some(Box::new(move || {
        if write(&file, &projects).is_err() {
            // The path in the error can name the person.
            tracing::warn!("the open projects are not written down, so they do not open again");
        }
    }))
}

fn write(file: &Path, projects: &[Again]) -> io::Result<()> {
    let bytes = serde_json::to_vec(projects)?;
    save(file, &bytes, Access::OnlyUser).map_err(io::Error::other)
}

/// Opens the projects of before the restart. Call it when the first window is there.
pub(crate) fn open(cx: &mut App) {
    if !cx.has_global::<Before>() {
        return;
    }
    let Before { file, projects } = cx.remove_global::<Before>();
    let removing = tasks::on_own_thread("again", move || fs::remove_file(file), cx);
    let task = cx.spawn(async move |cx| {
        if let Err(error) = removing.await {
            tracing::warn!(kind = ?error.kind(), "the list stays, so its projects do not open");
            return;
        }
        if !projects.is_empty() {
            cx.update(|cx| {
                later::come_forward(cx);
                opening::open_after_restart(projects, cx);
            });
        }
    });
    tasks::keep(task, cx);
}

#[cfg(test)]
mod tests {
    use wrensmith_project::{Build, Folders};

    use super::{Before, path, write};
    use crate::opening::Again;

    /// A new version can stop before it has a window. The list is there for the start after it, of any version.
    #[test]
    fn a_start_without_a_window_keeps_the_list() {
        let around = tempfile::tempdir().unwrap();
        let folders = Folders::inside(around.path(), Build::Release);
        let project = Again {
            folder: around.path().join("herd"),
            game: Some("herd".to_owned()),
            is_trusted: true,
        };
        write(&path(&folders), &[project]).unwrap();
        for _ in 0..2 {
            let before = Before::read(&folders).unwrap();
            assert_eq!(before.projects.len(), 1);
            assert_eq!(before.projects[0].folder, around.path().join("herd"));
        }
    }
}
