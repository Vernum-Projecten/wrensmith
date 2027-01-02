// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError};

use gpui_kit::component::notification::NotificationType;
use gpui_kit::{AppContext, Context};
use jiff::Timestamp;
use semver::Version;
use wrensmith_project::recent::{ProjectPlace, RecentFile, RecentProject};
use wrensmith_project::{ChangeError, Changed, ListError, ProjectRoot};

use super::Projects;
use crate::language::Text;
use crate::messages::{self, Message, Topic, words};
use crate::tasks;

/// The projects that were opened before, the last one first.
pub(crate) enum Recent {
    /// The app has no folder of its own, so it keeps no list.
    NoHome,
    Loading,
    Known(Vec<Entry>),
    Unread(Unread),
}

/// One project of the list.
pub(crate) struct Entry {
    pub(crate) project: RecentProject,
    /// Whether it is there, or nothing while nobody knows. A disk can take long to answer.
    pub(crate) place: Option<ProjectPlace>,
}

/// Says what is wrong with the place of a project, or that nobody could look.
pub(crate) fn state_of(place: Option<ProjectPlace>) -> Option<Text> {
    Some(match place? {
        ProjectPlace::Gone => Text::new("projects.state.gone"),
        ProjectPlace::DiskMissing => Text::new("projects.state.disk_missing"),
        ProjectPlace::NoProject => Text::new("projects.state.no_project"),
        ProjectPlace::Unknown => Text::new("projects.state.unknown"),
        ProjectPlace::Present => return None,
    })
}

impl Unread {
    /// Says it in a title and a text.
    pub(crate) fn words(&self) -> (Text, Text) {
        match self {
            Self::Broken(_) => (
                Text::new("projects.unread.broken.title"),
                Text::new("projects.unread.broken.text"),
            ),
            Self::Newer => (
                Text::new("projects.unread.newer.title"),
                Text::new("projects.unread.newer.text"),
            ),
            Self::NoAccess(_) => (
                Text::new("projects.unread.no_access.title"),
                Text::new("projects.unread.no_access.text"),
            ),
        }
    }
}

/// Why the list cannot be shown.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Unread {
    /// The next project that opens starts a new list.
    Broken(PathBuf),
    /// A newer app wrote the file.
    Newer,
    NoAccess(PathBuf),
}

impl From<ListError> for Unread {
    fn from(error: ListError) -> Self {
        match error {
            ListError::Broken { path, .. } => Self::Broken(path),
            ListError::Newer { .. } => Self::Newer,
            ListError::Unreadable { path, .. } => Self::NoAccess(path),
            _ => Self::NoAccess(PathBuf::new()),
        }
    }
}

type Read = Result<Vec<RecentProject>, ListError>;

impl Projects {
    /// Reads the list again, and looks where each project is.
    pub(crate) fn read(&mut self, cx: &mut Context<Self>) {
        self.change_and_read(|_| Ok(Changed::default()), cx);
    }

    /// Puts a project at the start of the list, with the package of its game and what people call that.
    pub(crate) fn opened(
        &mut self,
        root: ProjectRoot,
        package: String,
        title: String,
        cx: &mut Context<Self>,
    ) {
        let now = Timestamp::now();
        self.change_and_read(move |file| file.opened(&root, &package, &title, now), cx);
    }

    /// Does the same for a project that the person just made. The next new one goes beside it.
    pub(crate) fn made(
        &mut self,
        root: ProjectRoot,
        package: String,
        title: String,
        cx: &mut Context<Self>,
    ) {
        let now = Timestamp::now();
        self.change_and_read(move |file| file.made(&root, &package, &title, now), cx);
    }

    /// Takes a project out of the list. The project itself stays as it is.
    pub(crate) fn forget(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        // The row goes at once, and comes back when the file could not be changed.
        if let Recent::Known(entries) = &mut self.recent {
            entries.retain(|entry| *entry.project.folder.raw() != folder);
            self.show_lists(cx);
            cx.notify();
        }
        self.change_and_read(move |file| file.remove(&folder), cx);
    }

    /// Remembers that the person does not want this version of our library in a project.
    pub(crate) fn refuse_library(
        &mut self,
        root: ProjectRoot,
        version: Version,
        cx: &mut Context<Self>,
    ) {
        self.change_and_read(move |file| file.refuse_library(&root, &version), cx);
    }

    fn change_and_read(
        &mut self,
        change: impl FnOnce(&RecentFile) -> Result<Changed, ChangeError> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(files) = &self.files else {
            return;
        };
        let file = Arc::clone(&files.recent);
        let turn = Arc::clone(&files.turn);
        let work = cx.background_spawn(async move {
            let mut turn = turn.lock().unwrap_or_else(PoisonError::into_inner);
            *turn = turn.saturating_add(1);
            (change(&file), file.read(), *turn)
        });
        let task = cx.spawn(async move |this, cx| {
            let (changed, read, turn) = work.await;
            // Fails when the app ends.
            drop(this.update(cx, |this, cx| {
                match changed {
                    Ok(_) => messages::withdraw(Topic::RecentNotKept, cx),
                    Err(error) => messages::show(not_kept(&error), cx),
                }
                this.take(turn, read, cx);
            }));
        });
        tasks::keep(task, cx);
    }

    /// Takes a list, unless a later one came first. That one has this change too.
    fn take(&mut self, turn: u64, read: Read, cx: &mut Context<Self>) {
        if turn <= self.read_after {
            return;
        }
        self.read_after = turn;
        match read {
            Ok(list) => {
                self.show(list, cx);
                self.ask_for_places(cx);
            }
            Err(error) => {
                tracing::warn!("the list of projects cannot be used");
                self.recent = Recent::Unread(error.into());
                self.show_lists(cx);
                cx.notify();
            }
        }
    }

    /// Shows these projects. What was known about their place stays until the next answer.
    pub(super) fn show(&mut self, list: Vec<RecentProject>, cx: &mut Context<Self>) {
        let entries = list.into_iter().map(|project| Entry {
            place: self.place_of(project.folder.raw()),
            project,
        });
        self.recent = Recent::Known(entries.collect());
        self.show_lists(cx);
        cx.notify();
    }

    fn place_of(&self, folder: &Path) -> Option<ProjectPlace> {
        let Recent::Known(entries) = &self.recent else {
            return None;
        };
        let mut entries = entries.iter();
        entries
            .find(|entry| *entry.project.folder.raw() == folder)?
            .place
    }

    pub(super) fn set_place(&mut self, folder: &Path, place: ProjectPlace, cx: &mut Context<Self>) {
        let Recent::Known(entries) = &mut self.recent else {
            return;
        };
        let mut entries = entries.iter_mut();
        let entry = entries.find(|entry| *entry.project.folder.raw() == folder);
        if let Some(entry) = entry.filter(|entry| entry.place != Some(place)) {
            entry.place = Some(place);
            self.show_lists(cx);
            cx.notify();
        }
    }
}

fn not_kept(error: &ChangeError) -> Message {
    tracing::warn!("the list of projects was not saved");
    let reason = match error {
        ChangeError::Newer { .. } => Text::new("projects.not_kept.newer"),
        _ => Text::new("projects.not_kept.what_to_do"),
    };
    Message {
        topic: Topic::RecentNotKept,
        kind: NotificationType::Warning,
        title: words(Text::new("projects.not_kept.title")),
        lines: vec![words(reason)],
        offers: Vec::new(),
        on_close: None,
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use gpui_kit::TestAppContext;
    use wrensmith_project::Foreign;
    use wrensmith_project::recent::RecentProject;

    use super::Recent;
    use crate::projects;

    #[gpui_kit::test]
    fn an_older_list_that_comes_late_changes_nothing(cx: &mut TestAppContext) {
        let list = |name: &str| {
            Ok(vec![RecentProject {
                folder: Foreign::from(PathBuf::from("/srv/game")),
                name: Foreign::from(name),
                package: Foreign::from(name),
                opened: None,
                is_made_here: false,
            }])
        };
        // The threads for the places are real ones.
        cx.executor().allow_parking();
        cx.update(crate::start);
        let projects = cx.update(projects::the);
        projects.update(cx, |projects, cx| {
            projects.take(2, list("new"), cx);
            projects.take(1, list("old"), cx);
            let Recent::Known(entries) = projects.recent() else {
                panic!("no list");
            };
            assert_eq!(entries[0].project.name.raw(), "new");
        });
    }
}
