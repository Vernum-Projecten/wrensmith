// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError};

use gpui_kit::component::notification::NotificationType;
use gpui_kit::{AppContext, Context, Task};
use jiff::Timestamp;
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
    /// Asks for the place. It ends with the entry.
    _asks: Task<()>,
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

    /// Puts a project at the start of the list.
    pub(crate) fn opened(&mut self, root: ProjectRoot, name: String, cx: &mut Context<Self>) {
        let now = Timestamp::now();
        self.change_and_read(move |file| file.opened(&root, &name, now), cx);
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
                // A later change can arrive first, and its list has this one too.
                if turn > this.read_after {
                    this.read_after = turn;
                    this.take(read, cx);
                }
            }));
        });
        tasks::keep(task, cx);
    }

    fn take(&mut self, read: Read, cx: &mut Context<Self>) {
        self.recent = match read {
            Ok(list) => {
                let entries = list.into_iter().map(|project| self.entry(project, cx));
                Recent::Known(entries.collect())
            }
            Err(error) => {
                tracing::warn!("the list of projects cannot be used");
                Recent::Unread(error.into())
            }
        };
        self.show_lists(cx);
        cx.notify();
    }

    /// Asks where a project is, in a task of its own. What was known stays until the answer.
    fn entry(&self, project: RecentProject, cx: &Context<Self>) -> Entry {
        let place = self.place_of(project.folder.raw());
        let look = {
            let project = project.clone();
            cx.background_spawn(async move { project.place() })
        };
        let folder = project.folder.raw().clone();
        let asks = cx.spawn(async move |this, cx| {
            let place = look.await;
            // Fails when the app ends.
            drop(this.update(cx, |this, cx| this.set_place(&folder, place, cx)));
        });
        Entry {
            project,
            place,
            _asks: asks,
        }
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

    fn set_place(&mut self, folder: &Path, place: ProjectPlace, cx: &mut Context<Self>) {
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
