// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! How the person left the panel, so that it comes back the same after a restart.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::{App, AppContext, Task};
use wrensmith_project::scenes::{AssetsView, SceneFile};

use super::stock::TOP;
use crate::saving::Inbox;
use crate::{tasks, tools};

/// The panel before anybody changed something: `assets` itself, with the folders in it.
pub(super) fn at_first() -> AssetsView {
    AssetsView {
        open: BTreeSet::from([TOP.to_owned()]),
        ..AssetsView::default()
    }
}

/// Reads how the person left the panel of this game.
pub(super) fn read(game: PathBuf, cx: &App) -> Task<Option<AssetsView>> {
    let folders = tools::folders(cx);
    cx.background_spawn(async move {
        let view = SceneFile::new(&folders?).assets_view(&game);
        // The panel then begins as for a new project, and no file of the person is different.
        view.unwrap_or_else(|error| {
            tracing::warn!(%error, "nobody knows how the files were shown");
            None
        })
    })
}

/// What still has to be saved, in the order in which it happened.
pub(super) struct Unsaved(Arc<Inbox<AssetsView>>);

impl Unsaved {
    pub(super) fn new() -> Self {
        Self(Arc::new(Inbox::new()))
    }

    pub(super) fn save(&self, game: PathBuf, view: AssetsView, cx: &mut App) {
        let Some(folders) = tools::folders(cx) else {
            return;
        };
        self.0.add(view);
        let wanted = Arc::clone(&self.0);
        let work = cx.background_spawn(async move {
            wanted.empty(|views| {
                // A job before this one can have taken it along.
                let Some(view) = views.last() else {
                    return;
                };
                if let Err(error) = SceneFile::new(&folders).keep_assets_view(&game, view) {
                    tracing::warn!(%error, "how the files are shown was not saved");
                }
            });
        });
        tasks::keep(work, cx);
    }
}
