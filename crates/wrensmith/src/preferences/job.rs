// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The work with the settings files, which only a background task does.

use std::collections::BTreeMap;
use std::path::PathBuf;

use wrensmith_project::settings::{Level, Place, SetError, SettingsFiles};
use wrensmith_project::{ProjectRoot, Stamp};

use super::trouble::{self, Failure, Found, Reading};
use super::values::{self, Edit, Name, Values};
use crate::saving::Inbox;

/// The name of the file that a person's choices go to.
pub(super) const FILE: &str = "settings.toml";

pub(super) struct Files {
    settings: SettingsFiles,
    folder: PathBuf,
    /// The choices to save.
    pub(super) wanted: Inbox<Choice>,
}

/// What a person chose, and where it belongs.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Choice {
    pub(super) edit: Edit,
    /// The project that sets this for its own window, which gets the choice on this computer only.
    pub(super) project: Option<ProjectRoot>,
}

/// Which setting a choice is about, and the folder of its project.
pub(super) type Which = (Option<PathBuf>, Name);

impl Choice {
    pub(super) fn which(&self) -> Which {
        let folder = self.project.as_ref().map(|root| root.folder().to_owned());
        (folder, self.edit.name())
    }

    fn place(&self) -> Place<'_> {
        self.project
            .as_ref()
            .map_or(Place::User, Place::LocalProject)
    }
}

/// What the files of a project say about its own window.
pub(super) struct OfProject {
    pub(super) root: ProjectRoot,
    pub(super) edits: Vec<Edit>,
    pub(super) found: Vec<Found>,
    pub(super) reading: Reading,
}

/// What one job did, and what the files say after it.
pub(super) struct Round {
    pub(super) values: Values,
    pub(super) found: Vec<Found>,
    pub(super) reading: Reading,
    pub(super) projects: Vec<OfProject>,
    pub(super) saved: Vec<Choice>,
    pub(super) failed: Vec<(Choice, Failure)>,
    /// A broken file that had to make room for the choice, and where it went.
    pub(super) set_aside: Option<(PathBuf, PathBuf)>,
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

    /// Returns the file that a choice goes to.
    pub(super) fn file_of(&self, choice: &Choice) -> PathBuf {
        // Only a shared file can be refused, and no choice goes there.
        let file = self.settings.file(choice.place());
        file.unwrap_or_else(|_| self.file())
    }

    /// Saves the choices that wait, and reads the files of the person. The projects are not in it.
    pub(super) fn work(&self) -> Round {
        self.wanted.empty(|wanted| {
            let newest = wanted.into_iter().map(|choice| (choice.which(), choice));
            let newest: BTreeMap<_, _> = newest.collect();
            let (mut saved, mut failed, mut set_aside) = (Vec::new(), Vec::new(), None);
            for choice in newest.into_values() {
                match self.save(&choice) {
                    Ok(copy) => {
                        set_aside = copy.map(|copy| (self.file_of(&choice), copy)).or(set_aside);
                        saved.push(choice);
                    }
                    Err(error) => {
                        let failure = Failure::of(&error);
                        tracing::warn!(kind = failure.name(), "a setting was not saved");
                        failed.push((choice, failure));
                    }
                }
            }
            let (values, found) = trouble::sort(&self.settings.read(None));
            let reading = Reading::of(&found, &self.file());
            Round {
                values,
                found,
                reading,
                projects: Vec::new(),
                saved,
                failed,
                set_aside,
            }
        })
    }

    /// Writes a choice. A broken file goes elsewhere for it, and then that place comes back.
    fn save(&self, choice: &Choice) -> Result<Option<PathBuf>, SetError> {
        let changed = choice.edit.save(&self.settings, choice.place())?;
        Ok(changed.set_aside)
    }

    /// Reads what each of these projects sets.
    pub(super) fn read_projects(&self, projects: &[ProjectRoot]) -> Vec<OfProject> {
        projects
            .iter()
            .map(|root| self.read_project(root))
            .collect()
    }

    /// Reads what a project sets for its own window, in the project and on this computer.
    fn read_project(&self, root: &ProjectRoot) -> OfProject {
        let settings = self.settings.read(Some(root));
        let (_, found) = trouble::sort_where(&settings, |level| level > Level::User);
        OfProject {
            root: root.clone(),
            edits: values::of_project(&settings),
            reading: Reading::of_all(&found),
            found,
        }
    }

    /// Says what tells a change of the files of the person, or of a project. Nothing stands for a
    /// file that is not there or cannot be asked for.
    pub(super) fn stamps(&self, project: Option<&ProjectRoot>) -> Vec<Option<Stamp>> {
        let places = match project {
            Some(root) => vec![Place::SharedProject(root), Place::LocalProject(root)],
            None => vec![Place::User],
        };
        let stamp = |place| {
            // One that leads out of the project does not count, and a message says so.
            let file = self.settings.file(place).ok()?;
            // This is about the file behind a link.
            file.metadata().ok().map(|found| Stamp::of(&found))
        };
        places.into_iter().map(stamp).collect()
    }
}
