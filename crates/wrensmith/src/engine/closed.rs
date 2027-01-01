// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The scenes that stay closed also the next time that their project opens (Q-19). What a person hid or locked is in the
//! same file, and comes with them.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::{App, AppContext as _, Task};
use wrensmith_link::message::PathInProject;
use wrensmith_project::ListError;
use wrensmith_project::scenes::{HiddenOrLocked, SceneFile};

use crate::saving::Inbox;
use crate::{tasks, tools};

struct Change {
    game: PathBuf,
    scene: PathInProject,
    is_closed: bool,
}

/// What the app knows about the scenes of a game before they open.
pub(super) struct Known {
    /// The ones that ended an engine before.
    pub(super) left_closed: BTreeSet<PathInProject>,
    pub(super) apart: BTreeMap<PathInProject, HiddenOrLocked>,
}

/// What still has to be saved, in the order in which it happened.
pub(super) struct Closed(Arc<Inbox<Change>>);

impl Closed {
    pub(super) fn new() -> Self {
        Self(Arc::new(Inbox::new()))
    }

    /// Reads what is known about the scenes of a game.
    pub(super) fn find(game: PathBuf, cx: &App) -> Option<Task<Known>> {
        let file = SceneFile::new(&tools::folders(cx)?);
        Some(cx.background_spawn(async move {
            let scenes = file.left_closed(&game).unwrap_or_else(|error| {
                tracing::warn!(kind = %kind_of(&error), "the list of closed scenes is not known");
                BTreeSet::new()
            });
            let scenes = scenes.into_iter().map(PathInProject::try_from);
            let apart = file.hidden_or_locked(&game).unwrap_or_default();
            let apart = apart.into_iter();
            Known {
                left_closed: scenes.filter_map(Result::ok).collect(),
                apart: apart
                    .filter_map(|(scene, things)| Some((scene.try_into().ok()?, things)))
                    .collect(),
            }
        }))
    }

    /// Remembers whether a scene stays closed.
    pub(super) fn remember(
        &self,
        game: PathBuf,
        scene: PathInProject,
        is_closed: bool,
        cx: &mut App,
    ) {
        let Some(folders) = tools::folders(cx) else {
            return;
        };
        self.0.add(Change {
            game,
            scene,
            is_closed,
        });
        let wanted = Arc::clone(&self.0);
        let work = cx.background_spawn(async move {
            let file = SceneFile::new(&folders);
            wanted.empty(|changes| {
                for change in changes {
                    let scene = change.scene.as_str();
                    let saved = file.leave_closed(&change.game, scene, change.is_closed);
                    // NOTE: no specification governs this: our own design. The scene can then end
                    // the 3D view once more, and nothing of the person is lost.
                    if saved.is_err() {
                        tracing::warn!("the list of closed scenes was not saved");
                    }
                }
            });
        });
        tasks::keep(work, cx);
    }
}

/// Names what is wrong for the log, without a path.
const fn kind_of(error: &ListError) -> &'static str {
    match error {
        ListError::Broken { .. } => "broken",
        ListError::Newer { .. } => "newer",
        _ => "unreadable",
    }
}
