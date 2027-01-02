// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the desks still write after they closed, also while the app ends.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use async_channel::Receiver;
use gpui_kit::{App, Global, WeakEntity};
use wrensmith_desk::Closing;
use wrensmith_desktop::run::LostWork;
use wrensmith_link::message::{PathInProject, ProjectFolder};

use super::{OpenScenes, send_typed};

/// The scenes of every window, and the desks that closed and still write what nobody saved.
#[derive(Default)]
pub(super) struct Desks {
    pub(super) scenes: Vec<WeakEntity<OpenScenes>>,
    pub(super) writes: Vec<Writes>,
}

impl Global for Desks {}

impl Desks {
    pub(super) fn writes(cx: &mut App) -> Vec<Writes> {
        let all = &mut cx.default_global::<Self>().writes;
        // One that lost work stays until the app ends, because only the end notes that.
        all.retain(|writes| !writes.ends.is_closed() || !writes.lost().is_empty());
        all.clone()
    }
}

/// What a desk still writes after it closed.
#[derive(Clone)]
pub(super) struct Writes {
    pub(super) folder: ProjectFolder,
    pub(super) closing: Arc<Closing>,
    /// The scenes that could not be written, as soon as the desk said it.
    pub(super) missing: Arc<OnceLock<Vec<PathInProject>>>,
    /// The scenes that the person has somewhere else, or gave up.
    pub(super) settled: Arc<Mutex<BTreeSet<PathInProject>>>,
    /// Nobody sends anything. The end of the channel is the sign.
    pub(super) ends: Receiver<()>,
}

impl Writes {
    pub(super) async fn done(&self) {
        while self.ends.recv().await.is_ok() {}
    }

    /// Whether it writes for this folder, which can have another path since.
    pub(super) fn is_for(&self, folder: &Path, identity: Option<&str>) -> bool {
        let is_known = identity.is_some() && self.folder.identity() == identity;
        is_known || self.folder.path() == folder
    }

    /// Returns the scenes whose work is not on the disk until now.
    fn lost(&self) -> Vec<LostWork> {
        let (scenes, is_sure) = match self.missing.get() {
            Some(missing) => (missing.clone(), true),
            // The disk can still take these.
            None => (self.closing.left(), false),
        };
        let settled = self.settled.lock().unwrap_or_else(PoisonError::into_inner);
        let scenes = scenes.into_iter().filter(|scene| !settled.contains(scene));
        let lost = scenes.map(|scene| {
            let file = self.folder.path().join(scene.as_str());
            LostWork {
                file: file.display().to_string(),
                is_sure,
            }
        });
        lost.collect()
    }
}

/// Waits until no desk writes for this folder any more.
pub(super) async fn until_written(all: Vec<Writes>, folder: &ProjectFolder) {
    let is_it = |writes: &&Writes| writes.is_for(folder.path(), folder.identity());
    for writes in all.iter().filter(is_it) {
        writes.done().await;
    }
}

/// What the desks of all windows write while the app ends.
pub(crate) struct LastWrites {
    writes: Vec<Writes>,
    /// The changes that still waited for a file. No scene gets them any more.
    came_too_late: Vec<LostWork>,
}

/// Closes every desk, because the app ends.
pub(crate) fn write_the_rest(cx: &mut App) -> LastWrites {
    let scenes = cx.default_global::<Desks>().scenes.clone();
    let mut came_too_late = Vec::new();
    for scenes in scenes {
        if let Some(scenes) = scenes.upgrade() {
            drop(send_typed(&scenes, None, cx));
            came_too_late.extend(scenes.read(cx).lost_on_the_way());
        }
        // Fails when that window is gone, and its desk closes already.
        drop(scenes.update(cx, |scenes, cx| scenes.write_and_close(cx)));
    }
    LastWrites {
        writes: Desks::writes(cx),
        came_too_late,
    }
}

impl LastWrites {
    pub(crate) async fn done(&self) {
        for writes in &self.writes {
            writes.done().await;
        }
    }

    /// Returns the files of the scenes whose work is not written down until now, each one once.
    pub(crate) fn lost(&self) -> Vec<LostWork> {
        let mut files = BTreeMap::new();
        let written = self.writes.iter().flat_map(Writes::lost);
        for lost in written.chain(self.came_too_late.iter().cloned()) {
            *files.entry(lost.file).or_default() |= lost.is_sure;
        }
        let files = files.into_iter();
        files
            .map(|(file, is_sure)| LostWork { file, is_sure })
            .collect()
    }
}
