// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The work with the settings files, which only a background task does.

use std::collections::BTreeMap;
use std::path::PathBuf;

use wrensmith_project::Stamp;
use wrensmith_project::settings::SettingsFiles;

use super::trouble::{self, Failure, Found, Reading};
use super::values::{Edit, Values};
use crate::saving::Inbox;

pub(super) struct Files {
    settings: SettingsFiles,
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
    pub(super) fn new(settings: SettingsFiles) -> Self {
        Self {
            settings,
            wanted: Inbox::new(),
        }
    }

    pub(super) fn file(&self) -> PathBuf {
        self.settings.user_file()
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
            let (values, found) = trouble::sort(&self.settings.read(None), &self.file());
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

    /// Says what tells a change of the file. Nothing stands for one that is not there or cannot
    /// be asked for.
    pub(super) fn stamp(&self) -> Option<Stamp> {
        // This is about the file behind a link, and the number of a link says nothing about it.
        let file = self.file().canonicalize().ok()?;
        Some(Stamp::at(&file, &file.symlink_metadata().ok()?))
    }
}
