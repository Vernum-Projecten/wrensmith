// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::Path;

use gpui_kit::{AnyWindowHandle, App, Context, Entity, SharedString, Subscription};
use wrensmith_project::{ProjectRoot, readable};

use super::Projects;
use crate::opening::Again;
use crate::project::{self, Project, Stage};

/// A project that has a window, or gets one in a moment.
pub(super) struct Opened {
    root: ProjectRoot,
    project: Entity<Project>,
    /// Nothing until the window is there.
    window: Option<AnyWindowHandle>,
    /// The list shows how far a build is.
    _follows: Subscription,
}

impl Projects {
    /// Returns every open project.
    pub(crate) fn all(&self) -> impl Iterator<Item = &Entity<Project>> {
        self.open.iter().map(|open| &open.project)
    }

    /// Returns the open project of a folder, as the system names that folder.
    pub(crate) fn open_in(&self, folder: &Path) -> Option<&Entity<Project>> {
        let mut open = self.open.iter();
        let found = open.find(|open| {
            open.root.folder() == folder || readable(open.root.folder()) == readable(folder)
        });
        found.map(|open| &open.project)
    }

    /// Returns the project of a folder, and remembers a new one until its window closes.
    pub(crate) fn project(
        &mut self,
        root: &ProjectRoot,
        make: impl FnOnce(&mut Context<Self>) -> Entity<Project>,
        cx: &mut Context<Self>,
    ) -> Entity<Project> {
        if let Some(project) = self.open_in(root.folder()) {
            return project.clone();
        }
        let project = make(cx);
        self.stopped_build = None;
        self.open.push(Opened {
            root: root.clone(),
            project: project.clone(),
            window: None,
            _follows: cx.observe(&project, |_, _, cx| cx.notify()),
        });
        cx.notify();
        project
    }

    /// Remembers the window of a project.
    pub(crate) fn has_window(&mut self, root: &ProjectRoot, window: AnyWindowHandle) {
        let mut open = self.open.iter_mut();
        if let Some(open) = open.find(|open| open.root == *root) {
            open.window = Some(window);
            self.used_last = Some(window);
        }
    }

    /// Remembers that the window of a project came to the front. Not every system tells their order later.
    pub(crate) const fn is_used(&mut self, window: AnyWindowHandle) {
        self.used_last = Some(window);
    }

    /// Lets go of a project, which stops its build. What is finished stays on the disk.
    pub(crate) fn closed(&mut self, root: &ProjectRoot, cx: &mut Context<Self>) {
        let closed = self.open.extract_if(.., |open| open.root == *root);
        for project in closed.map(|open| open.project) {
            let project = project.read(cx);
            if matches!(project.stage(), Stage::Building(_)) {
                self.stopped_build = Some(project.name());
            }
        }
        project::renew_menus(cx);
        cx.notify();
    }

    /// Brings the window of an open project to the front, and says whether the project is open.
    pub(crate) fn bring_forward(&self, folder: &Path, cx: &mut App) -> bool {
        let mut open = self.open.iter();
        let found = open.find(|open| {
            open.root.folder() == folder || readable(open.root.folder()) == readable(folder)
        });
        let Some(found) = found else {
            return false;
        };
        cx.activate(true);
        // A window that is not there yet comes to the front by itself.
        if let Some(window) = found.window {
            // The window can be busy with the click that asks for this.
            cx.defer(move |cx| {
                // NOTE: no specification governs this: our own design. A window that closes at
                // this moment cannot come forward.
                drop(window.update(cx, |_, window, _| window.activate_window()));
            });
        }
        true
    }

    /// Returns the window of an open project.
    pub(crate) fn window_of(&self, project: &Entity<Project>) -> Option<AnyWindowHandle> {
        let mut open = self.open.iter();
        open.find(|open| open.project == *project)?.window
    }

    /// Returns the project that a window belongs to.
    pub(crate) fn project_of(&self, window: AnyWindowHandle) -> Option<&Entity<Project>> {
        let mut open = self.open.iter();
        let found = open.find(|open| open.window == Some(window));
        found.map(|open| &open.project)
    }

    /// Returns every project that has a window.
    pub(crate) fn all_open(&self) -> Vec<(Entity<Project>, AnyWindowHandle)> {
        let open = self.open.iter();
        open.filter_map(|open| Some((open.project.clone(), open.window?)))
            .collect()
    }

    /// Returns the project whose window the person used last.
    pub(crate) fn in_front(&self) -> Option<&Entity<Project>> {
        self.project_of(self.used_last?)
    }

    /// Returns the name of the project whose build stopped, because its window was closed.
    pub(crate) const fn stopped_build(&self) -> Option<&SharedString> {
        self.stopped_build.as_ref()
    }

    /// Forgets that a build stopped, because the person knows it.
    pub(crate) fn forget_stopped_build(&mut self, cx: &mut Context<Self>) {
        self.stopped_build = None;
        cx.notify();
    }

    /// Whether a build or a game goes on with another Cargo than the one that counts now.
    pub(crate) fn runs_with_another_cargo(&self, now: Option<&Path>, cx: &App) -> bool {
        let mut runs = self.open.iter();
        runs.any(|open| open.project.read(cx).runs_with_another_cargo(now))
    }

    /// Returns the open projects for the next run of the app. The one that the person used last comes
    /// last, so it is in front again.
    pub(crate) fn to_open_again(&self, cx: &App) -> Vec<Again> {
        let mut open: Vec<_> = self.open.iter().collect();
        open.sort_by_key(|open| open.window.is_some() && open.window == self.used_last);
        let projects = open.into_iter().map(|open| {
            let project = open.project.read(cx);
            Again {
                folder: open.root.folder().to_owned(),
                game: project.game_name(),
                is_trusted: project.trusted().is_some(),
            }
        });
        projects.collect()
    }

    /// Returns how many projects have a window.
    pub(crate) fn open_count(&self) -> usize {
        self.open.len()
    }
}
