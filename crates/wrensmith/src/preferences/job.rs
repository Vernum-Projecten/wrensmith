// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The work with the settings files, which only a background task does.

use std::collections::BTreeMap;
use std::path::PathBuf;

use wrensmith_project::settings::SettingsFiles;
use wrensmith_project::{ProjectRoot, Stamp};

use super::trouble::{self, Failure, Found, Reading};
use super::values::{Edit, Values};
use crate::saving::Inbox;

/// The name of the file that a person's choices go to.
pub(super) const FILE: &str = "settings.toml";

pub(super) struct Files {
    settings: SettingsFiles,
    folder: PathBuf,
    /// The choices to save.
    pub(super) wanted: Inbox<Edit>,
}

/// What one job did, and what the files say after it.
pub(super) struct Round {
    pub(super) values: Values,
    pub(super) found: Vec<Found>,
    pub(super) reading: Reading,
    pub(super) saved: Vec<Edit>,
    pub(super) failed: Vec<(Edit, Failure)>,
    /// Where a broken file went that had to make room for the choice.
    pub(super) set_aside: Option<PathBuf>,
}

impl Files {
    pub(super) fn new(settings: SettingsFiles, folder: PathBuf) -> Self {
        Self {
            settings,
            folder,
            wanted: Inbox::new(),
        }
    }

    pub(super) fn file(&self) -> PathBuf {
        self.folder.join(FILE)
    }

    /// Saves the choices that wait, and reads the file of the person.
    pub(super) fn work(&self) -> Round {
        self.wanted.empty(|wanted| {
            let newest: BTreeMap<_, _> =
                wanted.into_iter().map(|edit| (edit.name(), edit)).collect();
            let (mut saved, mut failed, mut set_aside) = (Vec::new(), Vec::new(), None);
            for edit in newest.into_values() {
                match edit.save(&self.settings) {
                    Ok(changed) => {
                        saved.push(edit);
                        set_aside = changed.set_aside.or(set_aside);
                    }
                    Err(error) => {
                        let failure = Failure::of(&error);
                        tracing::warn!(kind = failure.name(), "a setting was not saved");
                        failed.push((edit, failure));
                    }
                }
            }
            let (values, found) = trouble::sort(&self.settings.read(None));
            let reading = Reading::of(&found, &self.file());
            Round {
                values,
                found,
                reading,
                saved,
                failed,
                set_aside,
            }
        })
    }

    /// Reads what the files of a project say wrongly, in the project and on this computer.
    pub(super) fn read_project(&self, root: &ProjectRoot) -> Vec<Found> {
        trouble::of_project(&self.settings.read(Some(root)))
    }

    /// Says what tells a change of the file. Nothing stands for one that is not there or cannot
    /// be asked for.
    pub(super) fn stamp(&self) -> Option<Stamp> {
        // This is about the file behind a link.
        let found = self.file().metadata().ok()?;
        Some(Stamp::of(&found))
    }
}
