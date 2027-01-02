// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The projects that were opened last, outside the window: in the File menu, in the Dock menu
//! of macOS and in the jump list of Windows.

use std::path::{Path, PathBuf};

use gpui_kit::{Action, App, Context, MenuItem, OperatingSystem, SharedString};
use schemars::JsonSchema;
use serde::Deserialize;
use wrensmith_desktop::start::Wish;
use wrensmith_project::recent::ProjectPlace;
use wrensmith_project::{Foreign, readable};

use super::{Projects, Recent, words};
use crate::language::Text;
use crate::menus::{self, MenuName, Menus, Name, Place, SYSTEM};
use crate::{home, messages, opening, process, tasks};

/// The group of the File menu that holds the projects.
const RECENT: u16 = 10;

/// Where they begin in that group, behind the commands that open a project.
const FIRST: u16 = 100;

/// The group with what else can be done with them, which only the palette shows.
const COMMANDS: u16 = 16;

/// Menus show so many projects. The start screen has all of them.
const MOST: usize = 10;

/// What a person can begin with from the Dock menu and from the jump list, in this order.
///
/// Windows keeps the number of an item also while another version is installed, so a new one goes at the end.
pub(crate) const WISHES: [Wish; 2] = [Wish::NewProject, Wish::OpenProject];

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
        process::come_forward(cx);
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
    /// Writes the lists outside the window again, which hold their words.
    pub(super) fn language_changed(&mut self, cx: &mut Context<Self>) {
        if self.listed.take().is_some() {
            self.show_lists(cx);
        }
    }

    /// Brings the menus up to date with the list.
    pub(super) fn show_lists(&mut self, cx: &mut Context<Self>) {
        let listed = listed(&self.recent);
        if self.listed.as_ref() == Some(&listed) {
            return;
        }
        self.listed = Some(listed.clone());
        // The menus make their words from this entity, which is busy now.
        let projects = cx.entity();
        cx.defer(move |cx| {
            show_in_menu(&listed, cx);
            match SYSTEM {
                OperatingSystem::Mac => {
                    let items = for_the_dock(&listed);
                    #[cfg(all(test, debug_assertions, any(target_os = "macos", windows)))]
                    handed_over::note(&items, cx);
                    cx.set_dock_menu(items);
                }
                OperatingSystem::Windows => {
                    let entries = for_the_jump_list(&listed);
                    let entries = entries.into_iter().map(|one| [one].into_iter().collect());
                    let entries = entries.collect();
                    // Windows takes no list without one of our commands. NOTE: Microsoft,
                    // ICustomDestinationList::AddUserTasks, "one or more".
                    //
                    // Windows says which ones the person took out of its list, and refuses a
                    // list that has them again.
                    let items = beginnings();
                    #[cfg(all(test, debug_assertions, any(target_os = "macos", windows)))]
                    handed_over::note(&items, cx);
                    let removed = cx.update_jump_list(items, entries);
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

fn for_the_dock(listed: &[Listed]) -> Vec<MenuItem> {
    let projects = listed.iter().filter_map(|one| {
        let words = one.text().words();
        Some(MenuItem::action(words, one.action()?))
    });
    let mut items: Vec<_> = projects.collect();
    if !items.is_empty() {
        items.push(MenuItem::separator());
    }
    items.extend(beginnings());
    items
}

/// Returns the items for [`WISHES`], with the words of the File menu.
fn beginnings() -> Vec<MenuItem> {
    let item = |wish| match wish {
        Wish::NewProject => Some(MenuItem::action(
            Text::new("menu.file.new_project"),
            home::NewProject,
        )),
        Wish::OpenProject => Some(MenuItem::action(
            Text::new("menu.file.open_project"),
            opening::OpenProject,
        )),
        _ => None,
    };
    WISHES.into_iter().filter_map(item).collect()
}

/// Returns the folders for the jump list. Windows writes their names itself, so one with a sign
/// that misleads, such as one that turns the direction, stays out. The app shows it.
fn for_the_jump_list(listed: &[Listed]) -> Vec<PathBuf> {
    let folders = listed.iter().map(|one| &one.folder);
    let honest = folders.filter(|folder| {
        let folder = readable(folder);
        folder.to_str() == Some(&Foreign::<PathBuf>::from(&*folder).to_string())
    });
    honest.cloned().collect()
}

/// Returns the folder that holds the last project that the person made here, for the next new one.
///
/// A project that came from somewhere else says nothing about where a person wants new ones.
pub(crate) fn last_place(recent: &Recent) -> Option<&Path> {
    let Recent::Known(entries) = recent else {
        return None;
    };
    // The app possibly did not look at it yet, when a person is fast.
    let is_there = |place: ProjectPlace| place == ProjectPlace::Present;
    let mut there = entries
        .iter()
        .filter(|entry| entry.project.is_made_here && entry.place.is_none_or(is_there));
    there.next()?.project.folder.raw().parent()
}

/// What the system gets for the Dock menu or the jump list. GPUI's stand-in for the system keeps neither.
///
/// Linux has no such list, and a release does not have the test language.
#[cfg(all(test, debug_assertions, any(target_os = "macos", windows)))]
mod handed_over {
    use gpui_kit::{App, Global, MenuItem, TestAppContext};

    /// The words that the system got last.
    struct Shown(Vec<String>);

    impl Global for Shown {}

    /// Notes the items right before the system gets them.
    pub(super) fn note(items: &[MenuItem], cx: &mut App) {
        let words = items.iter().filter_map(|item| match item {
            MenuItem::Action { name, .. } => Some(name.to_string()),
            _ => None,
        });
        cx.set_global(Shown(words.collect()));
    }

    #[gpui_kit::test]
    fn the_dock_and_the_jump_list_follow_the_language_at_once(cx: &mut TestAppContext) {
        let around = tempfile::tempdir().unwrap();
        crate::process::tests::start_app(around.path(), cx);
        let shown = |cx: &mut TestAppContext| cx.read(|cx| cx.global::<Shown>().0.clone());
        assert_eq!(shown(cx), ["New project…", "Open project…"]);
        cx.update(|cx| crate::language::set_language("en-XA", cx))
            .unwrap();
        cx.run_until_parked();
        let new = shown(cx);
        assert_eq!(new.len(), 2, "{new:?}");
        assert!(new.iter().all(|words| words.starts_with('[')), "{new:?}");
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use gpui_kit::{Action, MenuItem, TestAppContext, VisualTestContext};

    use super::{Listed, OpenRecent, WISHES, beginnings, for_the_dock, for_the_jump_list};
    use crate::MainWindow;
    use crate::opening::OpenProject;

    fn listed(folder: &str, name: &'static str, is_missing: bool) -> Listed {
        Listed {
            folder: PathBuf::from(folder),
            name: name.into(),
            is_missing,
        }
    }

    #[gpui_kit::test]
    fn the_dock_has_the_projects_and_says_which_one_is_missing(cx: &mut TestAppContext) {
        cx.update(crate::start);
        let listed = [
            listed("/srv/herd", "herd", false),
            listed("/srv/old", "old", true),
        ];
        let items = cx.update(|_| for_the_dock(&listed)).into_iter();
        let items: Vec<_> = items
            .map(|item| match item {
                MenuItem::Action { name, action, .. } => {
                    let recent = action.as_any().downcast_ref::<OpenRecent>();
                    let what =
                        recent.map_or_else(|| action.name().into(), |one| one.folder.clone());
                    (name.to_string(), what.to_string())
                }
                MenuItem::Separator => (String::new(), String::new()),
                _ => panic!("nothing else belongs there"),
            })
            .collect();
        let expected = [
            ("herd", "/srv/herd"),
            ("old (missing)", "/srv/old"),
            ("", ""),
            ("New project…", "wrensmith::NewProject"),
            ("Open project…", "wrensmith::OpenProject"),
        ];
        assert_eq!(
            items,
            expected.map(|(name, folder)| (name.into(), folder.into()))
        );
    }

    /// The Dock menu sends its commands while another app is in front.
    #[gpui_kit::test]
    fn what_a_person_chooses_in_the_dock_comes_to_the_front(cx: &mut TestAppContext) {
        // The thread that looks at the folder is a real one.
        cx.executor().allow_parking();
        cx.update(crate::start);
        cx.update(MainWindow::open).detach();
        cx.run_until_parked();
        let window = cx.windows()[0];
        let recent = OpenRecent {
            folder: "/srv/no-herd".into(),
        };
        let commands: [&dyn Action; 2] = [&OpenProject, &recent];
        for command in commands {
            VisualTestContext::from_window(window, cx).deactivate_window();
            cx.update(|cx| cx.dispatch_action(command));
            let front = cx.update(|cx| cx.active_window());
            assert_eq!(front, Some(window), "{}", command.name());
        }
    }

    /// Windows refuses the whole list without one, and the number of an item says what it does.
    #[gpui_kit::test]
    fn the_jump_list_has_an_item_for_each_wish(cx: &mut TestAppContext) {
        cx.update(crate::start);
        let items = cx.update(|_| beginnings());
        assert_eq!(items.len(), WISHES.len());
        assert!(!items.is_empty());
    }

    #[test]
    fn a_name_that_turns_the_direction_stays_out_of_the_jump_list() {
        let listed = [
            listed("/srv/herd", "herd", false),
            listed("/srv/game\u{202e}exe", "game", false),
        ];
        assert_eq!(for_the_jump_list(&listed), [PathBuf::from("/srv/herd")]);
    }
}
