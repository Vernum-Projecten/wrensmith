// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! When unsaved edits are kept for a crash, and when they are thrown away.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use wrensmith_link::Trouble;
use wrensmith_link::message::{PathInProject, ReasonCode};
use wrensmith_project::{ProjectPath, ProjectRoot, SaveError, trust};
use wrensmith_scene::OpenScene;
use wrensmith_scene::file::{self, Belongs, InProject, RecoverError, Recovery, SceneName};

use super::worker::Job;
use crate::open::{Opened, Scenes};
use crate::read::describe;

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
    /// Keeps edits only before a save, for a test that must not go by the clock.
    #[cfg(test)]
    pub(super) rests: bool,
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
    /// Why the last write failed.
    why: Option<String>,
}

/// Returns what the unsaved edits of a scene are kept under. It asks the disk for the identity of the folder.
pub(crate) fn name_of(place: &ProjectPath, project: &ProjectRoot) -> SceneName {
    let own = trust::identity(project).and_then(|project| {
        let path = PathInProject::new(place).ok()?.as_str().to_owned();
        Some(InProject { project, path })
    });
    SceneName::new(place.absolute().display().to_string(), own)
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
            name: opened.kept_as.clone(),
            claims: false,
        })
    }

    /// Lets what is kept of a scene follow its new name. The old one goes when the new one is on the disk.
    pub(super) fn renamed(
        &mut self,
        from: &PathInProject,
        opened: &Opened,
        old: SceneName,
    ) -> Option<Job> {
        let before = self.scenes.remove(from).unwrap_or_default();
        let mut kept = Kept::default();
        let folder = self.folder.clone()?;
        let has_old = before.revision.is_some();
        let job = if opened.scene.has_unsaved_edits() {
            (kept.revision, kept.is_on_its_way) = (Some(opened.scene.revision()), true);
            Some(Job::Keep {
                path: opened.path.clone(),
                folder,
                recovery: Recovery::of(&opened.scene, &opened.kept_as),
                instead_of: has_old.then_some(old),
            })
        } else {
            has_old.then_some(Job::Forget {
                folder,
                name: old,
                claims: false,
            })
        };
        self.scenes.insert(opened.path.clone(), kept);
        job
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
            recovery: Recovery::of(&opened.scene, &opened.kept_as),
            instead_of: None,
        })
    }

    /// Returns what has to be written now. When the desk closes, that is everything.
    pub(super) fn jobs(&mut self, scenes: &Scenes, is_the_end: bool) -> Vec<Job> {
        let Some(folder) = &self.folder else {
            return Vec::new();
        };
        #[cfg(test)]
        if self.rests && !is_the_end {
            return Vec::new();
        }
        let now = Instant::now();
        let mut jobs = Vec::new();
        for opened in scenes.iter() {
            let kept = self.scenes.entry(opened.path.clone()).or_default();
            if kept.is_left_alone {
                continue;
            }
            if !opened.scene.has_unsaved_edits() {
                if kept.revision.take().is_some() {
                    let folder = folder.clone();
                    jobs.push(Job::Forget {
                        folder,
                        name: opened.kept_as.clone(),
                        claims: false,
                    });
                }
                kept.behind = None;
                continue;
            }
            if kept.is_due(&opened.scene, now, is_the_end) {
                jobs.push(Job::Keep {
                    path: opened.path.clone(),
                    folder: folder.clone(),
                    recovery: Recovery::of(&opened.scene, &opened.kept_as),
                    instead_of: None,
                });
            }
        }
        jobs
    }

    /// Lets the time after an error be over, for a test that must not wait for it. Returns whether there was an error.
    #[cfg(test)]
    pub(super) fn may_try_again(&mut self) -> bool {
        let mut refused = self.scenes.values_mut().map(|kept| kept.refused.take());
        refused.any(|refused| refused.is_some())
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
            (kept.refused, kept.why) = (None, None);
            return None;
        };
        kept.refused = Some(Instant::now());
        // An older file can still be there, so there is something to throw away later.
        kept.revision = Some(u64::MAX);
        let why = describe(&error);
        kept.why = Some(why.clone());
        Some(not_kept(&why))
    }

    /// Says why the unsaved edits of a scene are not in the folder. Returns nothing when they are, or when there are
    /// none.
    pub(super) fn is_missing(&self, opened: &Opened) -> Option<Trouble> {
        if !opened.scene.has_unsaved_edits() {
            return None;
        }
        if self.folder.is_none() {
            return Some(not_kept("there is no folder for them"));
        }
        let kept = self.scenes.get(&opened.path);
        let is_there =
            |kept: &Kept| kept.revision == Some(opened.scene.revision()) && !kept.is_on_its_way;
        match kept {
            Some(kept) if is_there(kept) => None,
            Some(kept) if kept.is_left_alone => {
                Some(not_kept("others are there that this version cannot read"))
            }
            kept => {
                let why = kept.and_then(|kept| kept.why.as_deref());
                Some(not_kept(why.unwrap_or("the writing ended too early")))
            }
        }
    }
}

fn not_kept(why: &str) -> Trouble {
    let text = format!("The unsaved edits of this scene are not kept for a crash: {why}.");
    Trouble::new(ReasonCode::WorkNotKept, text).with(why)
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
    name: &SceneName,
) -> (Option<OpenScene>, Came, Vec<Trouble>) {
    let (belongs, found) = match Recovery::claim(folder, name) {
        Ok(belongs) => (belongs, Recovery::find(folder, name)),
        Err(source) => {
            let path = folder.to_owned();
            (None, Err(RecoverError::System { path, source }))
        }
    };
    match found {
        Ok(None) => (None, Came::Fresh, Vec::new()),
        Ok(Some(back)) => {
            let mut troubles = Vec::new();
            if back.lost_steps {
                let text = "The list of undo of this scene was damaged by a crash. The scene itself \
                            is whole.";
                troubles.push(Trouble::new(ReasonCode::UndoLost, text));
            }
            let mut scene = back.scene;
            // The crash came after a save. The file has the scene, and the list of undo is here.
            let is_saved = file::read(place).is_ok_and(|text| {
                text == scene.document().write() && scene.read_again(&text).is_ok()
            });
            let is_unsaved = scene.has_unsaved_edits();
            if is_unsaved && belongs != Some(Belongs::Surely) {
                let text = "These unsaved edits were kept for a project in this folder, and nobody knows whether \
                            it was this one. Look at them before you save.";
                troubles.push(Trouble::new(ReasonCode::WorkOfUnknownProject, text));
            }
            if is_saved || is_unsaved {
                (Some(scene), Came::Back, troubles)
            } else {
                // The file has all of it. It is thrown away in the first round.
                (None, Came::Back, Vec::new())
            }
        }
        Err(RecoverError::Newer(_)) => {
            let text = "A newer version of Wrensmith kept unsaved edits of this scene. Open the \
                        scene there to get them back. This version keeps none for it.";
            let trouble = Trouble::new(ReasonCode::WorkFromNewer, text);
            (None, Came::LeftAlone, vec![trouble])
        }
        Err(error) => {
            let why = describe(&error);
            let mut text = format!(
                "The unsaved edits that a crash left of this scene cannot be read, so it comes \
                 from its file: {why}."
            );
            let aside = match error {
                RecoverError::Damaged => Recovery::put_aside(folder, name).ok(),
                // The disk may give them another time.
                _ => None,
            };
            let aside = aside.map(|aside| aside.display().to_string());
            if let Some(aside) = &aside {
                text = format!("{text} They are in {aside} now.");
            }
            let trouble = Trouble::new(ReasonCode::WorkDamaged, text).with(&why);
            match aside {
                Some(aside) => (None, Came::Fresh, vec![trouble.with(&aside)]),
                None => (None, Came::LeftAlone, vec![trouble]),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use wrensmith_scene::{Author, Command, Edit};

    use super::*;

    /// Somebody who goes on editing gives the disk no quiet second.
    #[test]
    fn edits_without_a_pause_are_kept_after_five_seconds() {
        let mut scene = OpenScene::from_file("#Door").expect("a scene");
        let things = vec![scene.document().all_things()[0]];
        let mut kept = Kept::default();
        let start = Instant::now();
        let mut written = Vec::new();
        for tenths in 0..120 {
            let edit = Edit::Duplicate {
                things: things.clone(),
            };
            let command = Command::new(Author::Person, vec![edit]);
            scene.run(&command).expect("an edit");
            let now = start + Duration::from_millis(tenths * 100);
            if kept.is_due(&scene, now, false) {
                written.push(tenths);
                kept.is_on_its_way = false;
            }
        }
        assert_eq!(written, [50, 101]);
        // The last edit came after 11.9 seconds, and then there is a pause.
        let now = start + Duration::from_millis(12_899);
        assert!(!kept.is_due(&scene, now, false));
        assert!(kept.is_due(&scene, now + Duration::from_millis(1), false));
    }
}
