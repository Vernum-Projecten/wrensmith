// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the open projects set for their own windows.
//!
//! Only a project that the person trusts has a say. GPUI Kit has one theme for the whole app, so
//! the look follows the project of the window in front, and changes with it.

use std::sync::Arc;

use gpui_kit::{App, BorrowAppContext, Context, Entity, Subscription, Window};
use wrensmith_project::ProjectRoot;

use super::job::{Choice, OfProject};
use super::trouble::Reading;
use super::values::{Edit, Name, Values};
use super::{Follows, Preferences, apply, look_again};
use crate::project::Project;
use crate::{projects, tasks};

/// A trusted project with a window.
pub(super) struct Open {
    root: ProjectRoot,
    /// What its files say.
    edits: Vec<Edit>,
    /// What they said when they could last be used. Only a difference with this is a change by
    /// someone.
    usable: Option<Vec<Edit>>,
    /// Follows changes of its files.
    follows: Follows,
}

/// The projects whose settings the app follows.
#[derive(Default)]
pub(super) struct Projects {
    open: Vec<Open>,
    /// The project of the window that was in front last, whether it is trusted or not.
    front: Option<ProjectRoot>,
}

impl Projects {
    pub(super) fn roots(&self) -> Vec<ProjectRoot> {
        self.open.iter().map(|open| open.root.clone()).collect()
    }

    /// Returns what looks for changes in the files of each project.
    pub(super) fn looks(&self) -> impl Iterator<Item = &tasks::Look> {
        self.open.iter().map(|open| &open.follows.look)
    }

    fn in_front(&self) -> Option<&Open> {
        let front = self.front.as_ref()?;
        self.open.iter().find(|open| open.root == *front)
    }

    /// Puts what the project in front sets over the values of the person.
    pub(super) fn apply(&self, values: &mut Values) -> Option<&ProjectRoot> {
        let front = self.in_front()?;
        for edit in &front.edits {
            edit.apply(values);
        }
        Some(&front.root)
    }

    /// Returns the project in front when it decides a setting, so that a choice belongs there.
    pub(super) fn deciding(&self, name: Name) -> Option<&ProjectRoot> {
        let front = self.in_front()?;
        let decides = front.edits.iter().any(|edit| edit.name() == name);
        decides.then_some(&front.root)
    }

    /// Takes over what the files of a project say, and returns the settings that someone changed.
    /// Nothing changes for a project that closed in the meantime.
    pub(super) fn take(&mut self, read: OfProject) -> Vec<Name> {
        let open = self.open.iter_mut().find(|open| open.root == read.root);
        // A file that the system refuses for a moment does not let the look jump there and back.
        let Some(open) = open.filter(|_| read.reading != Reading::Refused) else {
            return Vec::new();
        };
        open.edits = read.edits;
        if read.reading == Reading::Unusable {
            return Vec::new();
        }
        let Some(old) = open.usable.replace(open.edits.clone()) else {
            return Vec::new();
        };
        let value = |edits: &[Edit], name| edits.iter().copied().find(|edit| edit.name() == name);
        let names = [Name::Theme, Name::Contrast, Name::Size].into_iter();
        names
            .filter(|name| value(&old, *name) != value(&open.edits, *name))
            .collect()
    }
}

/// Follows which projects are open and trusted, from now on.
pub(super) fn connect(cx: &mut App) {
    let projects = projects::the(cx);
    cx.observe(&projects, |projects, cx| {
        if !cx.has_global::<Preferences>() {
            return;
        }
        let trusted = projects.read(cx).trusted(cx);
        follow_only(&trusted, cx);
    })
    .detach();
}

/// Follows the settings of these projects, and of no others.
fn follow_only(trusted: &[ProjectRoot], cx: &mut App) {
    let this = cx.global_mut::<Preferences>();
    let before = this.projects.open.len();
    this.projects
        .open
        .retain(|open| trusted.contains(&open.root));
    let any_left = this.projects.open.len() < before;
    let known = this.projects.roots();
    let files = Arc::clone(&this.files);
    let new: Vec<_> = trusted
        .iter()
        .filter(|root| !known.contains(root))
        .collect();
    if new.is_empty() && !any_left {
        return;
    }
    for root in new {
        let follows = Follows::begin(&files, Some(root.clone()), cx);
        cx.global_mut::<Preferences>().projects.open.push(Open {
            root: root.clone(),
            edits: Vec::new(),
            usable: None,
            follows,
        });
    }
    if any_left {
        apply(cx);
    }
    // It also takes back what the app told about a project that is gone.
    look_again(cx);
}

/// Shows what the project of a window sets, whenever that window comes to the front.
///
/// The start screen has no project. A small window such as About changes nothing.
pub(crate) fn follow_front<V: 'static>(
    project: Option<&Entity<Project>>,
    window: &mut Window,
    cx: &mut Context<V>,
) -> Subscription {
    let root = project.map(|project| project.read(cx).root().clone());
    if window.is_window_active() {
        let root = root.clone();
        // The window is still being made.
        cx.defer(move |cx| in_front(root, cx));
    }
    cx.observe_window_activation(window, move |_, window, cx| {
        if window.is_window_active() {
            in_front(root.clone(), cx);
        }
    })
}

fn in_front(root: Option<ProjectRoot>, cx: &mut App) {
    if !cx.has_global::<Preferences>() || cx.global::<Preferences>().projects.front == root {
        return;
    }
    cx.update_global(|this: &mut Preferences, _| this.projects.front = root);
    apply(cx);
}

/// Makes a choice for the project in front when that decides the setting now, and otherwise for
/// everything.
pub(super) fn choice(edit: Edit, projects: &Projects) -> Choice {
    Choice {
        edit,
        project: projects.deciding(edit.name()).cloned(),
    }
}
