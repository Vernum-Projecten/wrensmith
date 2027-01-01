// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The projects of the person: those that were opened before, and those that are open now.
//!
//! - `badge`: the letters and the colour of a project
//! - `recent`: the list from the file, and whether each project is still there
//! - `places`: whether the projects of the list are still there
//! - `open`: the projects that have a window
//! - `lists`: the same projects in the File menu, the Dock menu and the jump list
//! - `words`: how the app writes a folder and a moment

mod badge;
mod lists;
mod open;
mod places;
mod recent;
pub(crate) mod words;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use gpui_kit::{
    AnyWindowHandle, App, AppContext, Entity, Global, SharedString, Subscription, Window,
};
use wrensmith_project::Folders;
use wrensmith_project::recent::RecentFile;
use wrensmith_project::trust::TrustFile;

use crate::language::LanguageChanged;
use crate::menus::Menus;
use crate::project::Project;
use open::Opened;

pub(crate) use badge::Badge;
pub(crate) use lists::{
    ForgetRecent, OpenRecent, ShowRecentFolder, WISHES, is_missing, last_place,
};
pub(crate) use recent::{Entry, Recent, Unread, state_of};

/// Everything the app knows about projects as a whole.
pub(crate) struct Projects {
    /// Nothing when the app has no folder of its own.
    files: Option<Files>,
    recent: Recent,
    /// The number of the change after which that list was read.
    read_after: u64,
    places: places::Places,
    open: Vec<Opened>,
    /// The window of a project that was in front last.
    used_last: Option<AnyWindowHandle>,
    stopped_build: Option<SharedString>,
    /// What the menus show now, so that they only change when that does.
    listed: Option<Vec<lists::Listed>>,
    home: Option<PathBuf>,
    _language: Subscription,
}

#[derive(Clone)]
struct Files {
    recent: Arc<RecentFile>,
    trust: Arc<TrustFile>,
    /// One change of the list after the other, with the number of the last one.
    turn: Arc<Mutex<u64>>,
}

struct TheProjects(Entity<Projects>);

impl Global for TheProjects {}

/// Reads the list in the background. Call it before the first window opens.
pub(crate) fn connect(folders: &Folders, cx: &mut App) {
    let files = Files {
        recent: Arc::new(RecentFile::new(folders)),
        trust: Arc::new(TrustFile::new(folders)),
        turn: Arc::default(),
    };
    let home = folders.home().map(Path::to_owned);
    the(cx).update(cx, |projects, cx| {
        projects.files = Some(files);
        projects.home = home;
        projects.recent = Recent::Loading;
        projects.read(cx);
    });
}

/// Returns the projects, which every window shares.
pub(crate) fn the(cx: &mut App) -> Entity<Projects> {
    if let Some(TheProjects(projects)) = cx.try_global::<TheProjects>() {
        return projects.clone();
    }
    let projects = cx.new(|cx| Projects {
        files: None,
        recent: Recent::NoHome,
        read_after: 0,
        places: places::Places::default(),
        open: Vec::new(),
        used_last: None,
        stopped_build: None,
        listed: None,
        home: None,
        _language: cx.observe_global::<LanguageChanged>(Projects::language_changed),
    });
    cx.set_global(TheProjects(projects.clone()));
    projects
}

/// Returns the project of a window. The start screen has none.
pub(crate) fn of_window(window: &Window, cx: &mut App) -> Option<Entity<Project>> {
    let projects = the(cx);
    projects
        .read(cx)
        .project_of(window.window_handle())
        .cloned()
}

/// Lets the commands for projects work in every window. The app calls it once.
pub(crate) fn hear_commands(cx: &mut App) {
    lists::connect(cx);
}

/// Writes a folder for the screen, in its short form when it is inside the home folder.
pub(crate) fn folder_words(folder: &Path, cx: &App) -> SharedString {
    let projects = cx.try_global::<TheProjects>();
    let home = projects.and_then(|TheProjects(projects)| projects.read(cx).home());
    words::folder(folder, home)
}

/// Whether a folder is in the list of projects.
pub(crate) fn is_listed(folder: &Path, cx: &App) -> bool {
    let projects = cx.try_global::<TheProjects>();
    projects.is_some_and(|TheProjects(projects)| match &projects.read(cx).recent {
        Recent::Known(entries) => entries
            .iter()
            .any(|entry| entry.project.folder.raw() == folder),
        _ => false,
    })
}

pub(crate) fn add_items(menus: &mut Menus) {
    lists::add_items(menus);
}

impl Projects {
    /// Returns the file with the answers about trust, or nothing when the app keeps no files.
    pub(crate) fn trust_file(&self) -> Option<Arc<TrustFile>> {
        self.files.as_ref().map(|files| Arc::clone(&files.trust))
    }

    /// Returns the file with the list of projects, or nothing when the app keeps no files.
    pub(crate) fn recent_file(&self) -> Option<Arc<RecentFile>> {
        self.files.as_ref().map(|files| Arc::clone(&files.recent))
    }

    pub(crate) fn recent(&self) -> &Recent {
        &self.recent
    }

    /// Returns the home folder of the person.
    pub(crate) fn home(&self) -> Option<&Path> {
        self.home.as_deref()
    }
}
