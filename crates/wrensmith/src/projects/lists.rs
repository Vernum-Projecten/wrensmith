// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The projects that were opened last, outside the window: in the File menu, in the Dock menu
//! of macOS and in the jump list of Windows.

use std::path::{Path, PathBuf};

use gpui_kit::{Action, App, Context, MenuItem, OperatingSystem, SharedString};
use schemars::JsonSchema;
use serde::Deserialize;
use wrensmith_project::recent::ProjectPlace;

use super::{Projects, Recent, words};
use crate::language::Text;
use crate::menus::{self, MenuName, Menus, Name, Place, SYSTEM};
use crate::{home, messages, opening, tasks};

/// The group of the File menu that holds the projects.
const RECENT: u16 = 10;

/// Where they begin in that group, behind the commands that open a project.
const FIRST: u16 = 100;

/// The group with what else can be done with them, which only the palette shows.
const COMMANDS: u16 = 16;

/// Menus show so many projects. The start screen has all of them.
const MOST: usize = 10;

/// Opens a project that was open before.
#[expect(
    clippy::unsafe_derive_deserialize,
    reason = "GPUI derives an unsafe method, which does not depend on the values"
)]
#[derive(Action, Clone, Debug, Deserialize, Eq, JsonSchema, PartialEq)]
#[action(namespace = projects)]
pub(crate) struct OpenRecent {
    /// The folder of the project.
    pub(crate) folder: SharedString,
}

/// Shows the folder of a project of the list in the file manager.
#[expect(
    clippy::unsafe_derive_deserialize,
    reason = "GPUI derives an unsafe method, which does not depend on the values"
)]
#[derive(Action, Clone, Debug, Deserialize, Eq, JsonSchema, PartialEq)]
#[action(namespace = projects)]
pub(crate) struct ShowRecentFolder {
    /// The folder of the project.
    pub(crate) folder: SharedString,
}

/// Takes a project out of the list, and leaves its files as they are.
#[expect(
    clippy::unsafe_derive_deserialize,
    reason = "GPUI derives an unsafe method, which does not depend on the values"
)]
#[derive(Action, Clone, Debug, Deserialize, Eq, JsonSchema, PartialEq)]
#[action(namespace = projects)]
pub(crate) struct ForgetRecent {
    /// The folder of the project.
    pub(crate) folder: SharedString,
}

/// One project as the menus show it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Listed {
    folder: PathBuf,
    name: SharedString,
    is_missing: bool,
}

impl Listed {
    /// Returns the words of the menu item. A missing project says so.
    fn text(&self) -> Name {
        if self.is_missing {
            Name::Named(Text::new("projects.missing_named"), self.name.clone())
        } else {
            Name::Foreign(self.name.clone())
        }
    }

    fn action(&self) -> Option<OpenRecent> {
        let folder = self.folder.to_str()?.to_owned().into();
        Some(OpenRecent { folder })
    }
}

pub(super) fn add_items(menus: &mut Menus) {
    menus.item(
        Place(MenuName::File, 10, 900),
        Text::new("menu.file.projects"),
        home::ShowProjects,
    );
}

pub(crate) fn connect(cx: &mut App) {
    cx.on_action(|action: &OpenRecent, cx| {
        opening::open_again(PathBuf::from(action.folder.as_ref()), cx);
    });
    cx.on_action(|action: &ShowRecentFolder, cx| {
        messages::show_file(PathBuf::from(action.folder.as_ref()), cx);
    });
    cx.on_action(|action: &ForgetRecent, cx| {
        let folder = PathBuf::from(action.folder.as_ref());
        super::the(cx).update(cx, |projects, cx| projects.forget(folder, cx));
    });
}

/// Returns the projects for the menus. Two with one name also show the folder above them.
fn listed(recent: &Recent) -> Vec<Listed> {
    let Recent::Known(entries) = recent else {
        return Vec::new();
    };
    let entries: Vec<_> = entries.iter().take(MOST).collect();
    let is_double = |name: &str| {
        let same = entries
            .iter()
            .filter(|entry| entry.project.name.raw() == name);
        same.count() > 1
    };
    let listed = entries.iter().map(|entry| {
        let folder = entry.project.folder.raw();
        let is_double = is_double(entry.project.name.raw());
        let name = entry.project.name.to_string();
        let name = match folder.parent().filter(|_| is_double) {
            Some(above) => format!("{name}, {}", words::folder(above, None)),
            None => name,
        };
        Listed {
            folder: folder.clone(),
            name: name.into(),
            is_missing: is_missing(entry.place),
        }
    });
    listed.collect()
}

/// Whether a project cannot be opened now, as far as anyone knows.
pub(crate) fn is_missing(place: Option<ProjectPlace>) -> bool {
    matches!(
        place,
        Some(ProjectPlace::Gone | ProjectPlace::DiskMissing | ProjectPlace::NoProject)
    )
}

impl Projects {
    /// Brings the menus up to date with the list.
    pub(super) fn show_lists(&mut self, cx: &mut Context<Self>) {
        let listed = listed(&self.recent);
        if listed == self.listed {
            return;
        }
        self.listed.clone_from(&listed);
        // The menus make their words from this entity, which is busy now.
        let projects = cx.entity();
        cx.defer(move |cx| {
            show_in_menu(&listed, cx);
            match SYSTEM {
                OperatingSystem::Mac => show_in_dock(&listed, cx),
                OperatingSystem::Windows => {
                    let folders = listed.iter().map(|one| [one.folder.clone()]);
                    let entries = folders.map(|one| one.into_iter().collect()).collect();
                    // Windows says which ones the person took out of its list, and refuses a
                    // list that has them again.
                    let removed = cx.update_jump_list(Vec::new(), entries);
                    let task = cx.spawn(async move |cx| {
                        for folder in removed.await.into_iter().flatten() {
                            cx.update(|cx| {
                                projects.update(cx, |projects, cx| projects.forget(folder, cx));
                            });
                        }
                    });
                    tasks::keep(task, cx);
                }
                _ => {}
            }
        });
    }
}

fn show_in_menu(listed: &[Listed], cx: &mut App) {
    menus::add(cx, |menus| {
        menus.clear_submenu(MenuName::File, RECENT);
        menus.clear(MenuName::File, COMMANDS);
        for (order, one) in (0..).zip(listed) {
            if let Some(action) = one.action() {
                menus.item_in(
                    Text::new("menu.file.open_recent"),
                    Place(MenuName::File, RECENT, FIRST.saturating_add(order)),
                    one.text(),
                    action.clone(),
                );
                let OpenRecent { folder } = action;
                let place = Place(MenuName::File, COMMANDS, order);
                let show = ShowRecentFolder {
                    folder: folder.clone(),
                };
                let name = Name::Named(Text::new("projects.show_folder_of"), one.name.clone());
                menus.command(place, name, show);
                let name = Name::Named(Text::new("projects.remove_named"), one.name.clone());
                menus.command(place, name, ForgetRecent { folder });
            }
        }
    });
}

fn show_in_dock(listed: &[Listed], cx: &App) {
    let items = listed.iter().filter_map(|one| {
        let words = one.text().words();
        Some(MenuItem::action(words, one.action()?))
    });
    cx.set_dock_menu(items.collect());
}

/// Returns the folder that holds the project that was opened last, for the next new one.
pub(crate) fn last_place(recent: &Recent) -> Option<&Path> {
    let Recent::Known(entries) = recent else {
        return None;
    };
    let mut there = entries
        .iter()
        .filter(|entry| entry.place == Some(ProjectPlace::Present));
    there.next()?.project.folder.raw().parent()
}
