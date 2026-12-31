// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! When unsaved edits are kept for a crash, and when they are thrown away.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use wrensmith_link::Trouble;
use wrensmith_link::message::{PathInProject, ReasonCode};
use wrensmith_project::{ProjectPath, SaveError};
use wrensmith_scene::OpenScene;
use wrensmith_scene::file::{self, RecoverError, Recovery};

use super::worker::Job;
use crate::scene::{Opened, Scenes, describe};

/// A scene is kept when nobody edits it for so long.
const QUIET: Duration = Duration::from_secs(1);

/// While somebody goes on editing, it is kept after so long. A crash loses at most this.
const LONGEST: Duration = Duration::from_secs(5);

/// How long it waits after the disk refused.
const AFTER_AN_ERROR: Duration = Duration::from_secs(10);

/// What is known of the kept edits of a scene when it opens.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Came {
    /// There are none.
    #[default]
    Fresh,
    /// The scene has them, and they are still in their file.
    Back,
    /// This version cannot read them, and somebody else may. So it does not touch them.
    LeftAlone,
}

#[derive(Default)]
pub(super) struct Keeper {
    pub(super) folder: Option<PathBuf>,
    scenes: HashMap<PathInProject, Kept>,
}

#[derive(Debug, Default)]
struct Kept {
    /// The state of the scene that is in the file, or on its way there.
    revision: Option<u64>,
    is_on_its_way: bool,
    is_left_alone: bool,
    /// The state of the scene in the last round, and since when it has that.
    last: Option<(u64, Instant)>,
    /// Since when there are edits that the file does not have.
    behind: Option<Instant>,
    refused: Option<Instant>,
}

/// Returns the name of a scene in the folder for kept edits.
pub(crate) fn name_of(place: &ProjectPath) -> String {
    place.absolute().display().to_string()
}

impl Keeper {
    pub(super) fn opened(&mut self, path: &PathInProject, came: Came) {
        let kept = Kept {
            // No scene has this number yet, so the first round writes it again.
            revision: (came == Came::Back).then_some(u64::MAX),
            is_left_alone: came == Came::LeftAlone,
            ..Kept::default()
        };
        self.scenes.insert(path.clone(), kept);
    }

    pub(super) fn closed(&mut self, opened: &Opened) -> Option<Job> {
        let kept = self.scenes.remove(&opened.path)?;
        kept.revision?;
        Some(Job::Forget {
            folder: self.folder.clone()?,
            file: name_of(&opened.place),
        })
    }

    /// Takes note that the kept edits of an open scene were thrown away. They are kept again.
    pub(super) fn forgot(&mut self, path: &PathInProject) {
        if let Some(kept) = self.scenes.get_mut(path) {
            let is_on_its_way = kept.is_on_its_way;
            *kept = Kept {
                is_on_its_way,
                ..Kept::default()
            };
        }
    }

    /// Returns what has to be written before a scene is saved, so that a crash after the save does
    /// not find edits that are older than the file.
    pub(super) fn before_save(&mut self, opened: &Opened) -> Option<Job> {
        let folder = self.folder.clone()?;
        let kept = self.scenes.entry(opened.path.clone()).or_default();
        let is_needed = opened.scene.has_unsaved_edits() && !kept.is_left_alone;
        let is_needed = is_needed && kept.is_due(&opened.scene, Instant::now(), true);
        is_needed.then(|| Job::Keep {
            path: opened.path.clone(),
            folder,
            recovery: Recovery::of(&opened.scene, &name_of(&opened.place)),
        })
    }

    /// Returns what has to be written now. When the engine ends, that is everything.
    pub(super) fn jobs(&mut self, scenes: &Scenes, is_the_end: bool) -> Vec<Job> {
        let Some(folder) = &self.folder else {
            return Vec::new();
        };
        let now = Instant::now();
        let mut jobs = Vec::new();
        for opened in scenes.iter() {
            let kept = self.scenes.entry(opened.path.clone()).or_default();
            if kept.is_left_alone {
                continue;
            }
            let file = || name_of(&opened.place);
            if !opened.scene.has_unsaved_edits() {
                if kept.revision.take().is_some() {
                    let folder = folder.clone();
                    jobs.push(Job::Forget {
                        folder,
                        file: file(),
                    });
                }
                kept.behind = None;
                continue;
            }
            if kept.is_due(&opened.scene, now, is_the_end) {
                jobs.push(Job::Keep {
                    path: opened.path.clone(),
                    folder: folder.clone(),
                    recovery: Recovery::of(&opened.scene, &file()),
                });
            }
        }
        jobs
    }

    /// Notes that the thread that writes is gone. What was on its way is not written, and is tried again.
    pub(super) fn lost(&mut self) {
        for kept in self.scenes.values_mut().filter(|kept| kept.is_on_its_way) {
            kept.is_on_its_way = false;
            // An older file can still be there, so there is something to throw away later.
            kept.revision = Some(u64::MAX);
            kept.refused = Some(Instant::now());
        }
    }

    /// Notes how a write ended, and returns what the user has to hear of it.
    pub(super) fn is_kept(
        &mut self,
        path: &PathInProject,
        result: Result<(), SaveError>,
    ) -> Option<Trouble> {
        let kept = self.scenes.get_mut(path)?;
        kept.is_on_its_way = false;
        let Err(error) = result else {
            kept.refused = None;
            return None;
        };
        kept.refused = Some(Instant::now());
        // An older file can still be there, so there is something to throw away later.
        kept.revision = Some(u64::MAX);
        let why = describe(&error);
        let text = format!("The unsaved edits of this scene are not kept for a crash: {why}.");
        Some(Trouble::new(ReasonCode::WorkNotKept, text).with(&why))
    }
}

impl Kept {
    /// Whether the scene has to be written now, and then takes it as written.
    fn is_due(&mut self, scene: &OpenScene, now: Instant, is_the_end: bool) -> bool {
        let revision = scene.revision();
        if self.revision == Some(revision) {
            self.behind = None;
            return false;
        }
        let since = match self.last {
            Some((last, since)) if last == revision => since,
            _ => now,
        };
        self.last = Some((revision, since));
        let behind = *self.behind.get_or_insert(now);
        let waited = |since: Instant| now.saturating_duration_since(since);
        let is_time = waited(since) >= QUIET || waited(behind) >= LONGEST;
        let may_try = self
            .refused
            .is_none_or(|refused| waited(refused) >= AFTER_AN_ERROR);
        if !is_the_end && (self.is_on_its_way || !is_time || !may_try) {
            return false;
        }
        (self.revision, self.is_on_its_way, self.behind) = (Some(revision), true, None);
        true
    }
}

/// Looks for the edits that a crash left of a scene. It waits for the disk.
///
/// Returns the scene with them, when there are any, and what the user has to hear.
pub(crate) fn look_for_work(
    folder: &Path,
    place: &ProjectPath,
) -> (Option<OpenScene>, Came, Option<Trouble>) {
    let name = name_of(place);
    match Recovery::find(folder, &name) {
        Ok(None) => (None, Came::Fresh, None),
        Ok(Some(back)) => {
            let trouble = back.lost_steps.then(|| {
                let text = "The list of undo of this scene was damaged by a crash. The scene itself \
                            is whole.";
                Trouble::new(ReasonCode::UndoLost, text)
            });
            let mut scene = back.scene;
            // The crash came after a save. The file has the scene, and the list of undo is here.
            let is_saved = file::read(place).is_ok_and(|text| {
                text == scene.document().write() && scene.read_again(&text).is_ok()
            });
            if is_saved || scene.has_unsaved_edits() {
                (Some(scene), Came::Back, trouble)
            } else {
                // The file has all of it. It is thrown away in the first round.
                (None, Came::Back, None)
            }
        }
        Err(RecoverError::Newer(_)) => {
            let text = "A newer version of Wrensmith kept unsaved edits of this scene. Open the \
                        scene there to get them back. This version keeps none for it.";
            let trouble = Trouble::new(ReasonCode::WorkFromNewer, text);
            (None, Came::LeftAlone, Some(trouble))
        }
        Err(error) => {
            let why = describe(&error);
            let mut text = format!(
                "The unsaved edits that a crash left of this scene cannot be read, so it comes \
                 from its file: {why}."
            );
            let aside = match error {
                RecoverError::Damaged => Recovery::put_aside(folder, &name).ok(),
                // The disk may give them another time.
                _ => None,
            };
            let aside = aside.map(|aside| aside.display().to_string());
            if let Some(aside) = &aside {
                text = format!("{text} They are in {aside} now.");
            }
            let trouble = Trouble::new(ReasonCode::WorkDamaged, text).with(&why);
            match aside {
                Some(aside) => (None, Came::Fresh, Some(trouble.with(&aside))),
                None => (None, Came::LeftAlone, Some(trouble)),
            }
        }
    }
}
