// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Whether the library of the game fits this Wrensmith, and the newer one for a game that has an older.
//!
//! Nothing is written before the person saw the line and agreed. Only the version in `Cargo.toml` changes.

mod question;

use gpui_kit::component::WindowExt;
use gpui_kit::component::dialog::DialogId;
use gpui_kit::{AnyWindowHandle, App, Context, SharedString, Task};
use semver::Version;
use wrensmith_desk::ReadsLists;
use wrensmith_project::loader::{Library, LoaderSource, TextChange, WriteProblem, library};

use super::{Project, Stage, TakeLibraryBack, UpdateLibrary};
use crate::language::Text;
use crate::menus::{self, Item, MenuName, Menus, Name, Place};
use crate::{projects, tasks, tools};

pub(crate) use question::ask;

/// The group of these commands in the menu Game.
const GROUP: u16 = 40;

/// Adds the commands. The second one names the version that a person can go back to.
pub(super) fn add_items(back_to: Option<&Version>, menus: &mut Menus) {
    menus.item(
        Place(MenuName::Game, GROUP, 10),
        Text::new("library.update"),
        UpdateLibrary,
    );
    menus.item(
        Place(MenuName::Game, GROUP, 20),
        name_of_the_way_back(back_to),
        TakeLibraryBack,
    );
}

fn name_of_the_way_back(version: Option<&Version>) -> Name {
    let Some(version) = version else {
        return Text::new("library.back").into();
    };
    Name::Named(Text::new("library.back_to"), version.to_string().into())
}

/// Lets the menus name the version of the project in front. All windows have the same menus.
pub(crate) fn renew_menus(cx: &mut App) {
    // The project can be busy with what changed.
    cx.defer(|cx| {
        let project = projects::the(cx).read(cx).in_front().cloned();
        let version = project.and_then(|project| {
            let given = project.read(cx).library.given.as_ref()?;
            Some(given.from.clone())
        });
        let name = name_of_the_way_back(version.as_ref()).words();
        let items = cx.try_global::<Menus>().map(Menus::items);
        let is_same = items.is_none_or(|items| {
            let is_it = |item: &&Item| {
                item.action()
                    .is_some_and(|it| it.partial_eq(&TakeLibraryBack))
            };
            items
                .iter()
                .find(is_it)
                .is_none_or(|item| item.name() == name)
        });
        if !is_same {
            menus::add(cx, |menus| {
                menus.clear(MenuName::Game, GROUP);
                add_items(version.as_ref(), menus);
            });
        }
    });
}

/// What the app knows about the library of one game.
#[derive(Default)]
pub(super) struct Known {
    /// Nothing until the first look has an answer.
    found: Option<Library>,
    /// The version that the person does not want now.
    refused: Option<Version>,
    /// What the person agreed to since the project opened, so that they can take it back.
    given: Option<Given>,
    trouble: Option<Trouble>,
    is_writing: bool,
    /// The question, which closes when the line is written.
    asks: Option<(AnyWindowHandle, DialogId)>,
    /// Looks or writes. A later look takes the place of an older one.
    work: Option<Task<()>>,
}

/// A newer library for the game.
#[derive(Clone)]
struct Given {
    from: Version,
    to: Version,
    change: TextChange,
}

/// Why `Cargo.toml` stayed as it was.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Trouble {
    /// It says something else than what the person saw.
    Changed,
    /// The same, when the person wanted the old line back.
    ChangedSince,
    NotSaved,
    /// The folder is not there now, or not the one that the person trusted.
    Folder,
}

impl Trouble {
    const fn words(self) -> Text {
        match self {
            Self::Changed => Text::new("library.trouble.changed"),
            Self::ChangedSince => Text::new("library.trouble.changed_since"),
            Self::NotSaved => Text::new("library.trouble.not_saved"),
            Self::Folder => Text::new("library.trouble.folder"),
        }
    }
}

/// What the page of the game says about the library.
pub(super) enum News<'a> {
    /// The game has an older one, and the person did not say "Not now" to the one of this Wrensmith.
    Older { from: &'a Version, to: &'a Version },
    /// A newer Wrensmith gave it to the game.
    Newer { from: &'a Version },
    /// The person gave the game the one of this Wrensmith.
    Given { to: &'a Version },
}

impl Known {
    /// Returns the versions of the game and of this Wrensmith when the game has an older one.
    pub(super) const fn older(&self) -> Option<(&Version, &Version, &TextChange)> {
        match &self.found {
            Some(Library::Older { from, to, change }) => Some((from, to, change)),
            _ => None,
        }
    }

    pub(super) fn news(&self) -> Option<News<'_>> {
        match &self.found {
            Some(Library::Older { from, to, .. }) => {
                (self.refused.as_ref() != Some(to)).then_some(News::Older { from, to })
            }
            Some(Library::Newer { from }) => Some(News::Newer { from }),
            _ => {
                let given = self.given.as_ref()?;
                Some(News::Given { to: &given.to })
            }
        }
    }

    /// Says why the last change was not written.
    pub(super) fn trouble(&self) -> Option<Text> {
        self.trouble.map(Trouble::words)
    }

    /// Whether the question is there, which says itself what went wrong.
    pub(super) const fn is_asking(&self) -> bool {
        self.asks.is_some()
    }

    /// Returns the name of the button that puts the old line back.
    pub(super) fn way_back(&self) -> SharedString {
        name_of_the_way_back(self.given.as_ref().map(|given| &given.from)).words()
    }

    pub(super) const fn can_go_back(&self) -> bool {
        self.given.is_some() && !self.is_writing
    }

    /// Returns why there is no newer library for the game.
    pub(super) const fn why_none(&self) -> Option<Text> {
        match &self.found {
            Some(Library::Older { .. }) => None,
            Some(Library::Newer { .. }) => Some(Text::new("library.why.is_newer")),
            Some(Library::Fits) => Some(Text::new("library.why.fits")),
            Some(Library::Unknown) => Some(Text::new("library.why.unknown")),
            None => Some(Text::new("library.why.not_read")),
        }
    }
}

impl Project {
    /// Keeps what was found, and tells the scenes what the game can read.
    fn found_library(&mut self, found: Option<Library>, cx: &mut Context<Self>) {
        let reads = match found.as_ref().and_then(Library::reads_lists) {
            Some(true) => ReadsLists::Yes,
            Some(false) => ReadsLists::No,
            None => ReadsLists::Unknown,
        };
        self.library.found = found;
        let scenes = self.engine.read(cx).scenes().clone();
        scenes.update(cx, |scenes, _| scenes.game_reads_lists(reads));
    }

    /// Looks at the line in `Cargo.toml` in the background, for a project that the person trusts.
    pub(crate) fn look_at_the_library(&mut self, cx: &mut Context<Self>) {
        if self.library.is_writing {
            return;
        }
        let (Some(project), Some(game)) = (self.trusted().cloned(), self.game.clone()) else {
            self.library = Known::default();
            self.found_library(None, cx);
            return;
        };
        let disk = tools::disk(cx);
        let recent = projects::the(cx).read(cx).recent_file();
        let look = move || {
            disk.begins();
            let root = project.root();
            let found = library(root, &game, &LoaderSource::of_this_version());
            let refused = recent.and_then(|recent| recent.refused_library(root));
            // The build says what is wrong with a file that cannot be read.
            (found.ok(), refused)
        };
        let look = tasks::on_own_thread("library", look, cx);
        self.library.work = Some(cx.spawn(async move |this, cx| {
            let (found, refused) = look.await;
            // Fails when the window closed in the meantime.
            drop(this.update(cx, |this, cx| {
                let known = &mut this.library;
                let refused = refused.or_else(|| known.refused.clone());
                if known.found == found && known.refused == refused {
                    return;
                }
                if matches!(found, Some(Library::Older { .. })) {
                    // Somebody else took the newer one out again.
                    known.given = None;
                }
                known.refused = refused;
                this.found_library(found, cx);
                renew_menus(cx);
                cx.notify();
            }));
        }));
    }

    /// Asks no more for this version. The problems still name it.
    pub(super) fn refuse_the_library(&mut self, cx: &mut Context<Self>) {
        let Some((_, to, _)) = self.library.older() else {
            return;
        };
        self.remember_refused(to.clone(), cx);
        self.library.trouble = None;
        cx.notify();
    }

    fn remember_refused(&mut self, version: Version, cx: &mut Context<Self>) {
        self.library.refused = Some(version.clone());
        let root = self.root.clone();
        projects::the(cx).update(cx, |projects, cx| {
            projects.refuse_library(root, version, cx);
        });
    }

    /// Writes the change that the person saw and agreed to.
    fn give_the_library(&mut self, given: Given, cx: &mut Context<Self>) {
        let change = given.change.clone();
        let done = move |this: &mut Self, cx: &mut Context<Self>| {
            this.library.given = Some(given);
            if let Some((window, question)) = this.library.asks.take() {
                cx.defer(move |cx| {
                    // Fails when the window closed in the meantime.
                    drop(window.update(cx, |_, window, cx| {
                        window.close_dialog_by_id(question, cx);
                    }));
                });
            }
        };
        self.write_library(change, Trouble::Changed, done, cx);
    }

    /// Puts the old line back, when the file is still as the app left it.
    pub(super) fn take_library_back(&mut self, cx: &mut Context<Self>) {
        let Some(given) = self.library.given.clone() else {
            return;
        };
        let back = given.change.back();
        let done = move |this: &mut Self, cx: &mut Context<Self>| {
            this.library.given = None;
            this.remember_refused(given.to, cx);
        };
        self.write_library(back, Trouble::ChangedSince, done, cx);
    }

    fn write_library(
        &mut self,
        change: TextChange,
        when_changed: Trouble,
        done: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(project) = self.trusted().cloned().filter(|_| !self.library.is_writing) else {
            return;
        };
        self.library.is_writing = true;
        self.library.trouble = None;
        let write = move || {
            project.is_the_folder().map_err(|why| {
                tracing::warn!(?why, "the library of the game was not changed");
                Trouble::Folder
            })?;
            change.write(project.root()).map_err(|error| {
                tracing::warn!(reason = %error.reason, "the library of the game was not changed");
                match error.reason {
                    WriteProblem::Changed => when_changed,
                    WriteProblem::Place => Trouble::Folder,
                    _ => Trouble::NotSaved,
                }
            })
        };
        let write = tasks::on_own_thread("library", write, cx);
        self.library.work = Some(cx.spawn(async move |this, cx| {
            let written = write.await;
            drop(this.update(cx, |this, cx| {
                this.library.is_writing = false;
                match written {
                    Ok(()) => {
                        this.found_library(Some(Library::Fits), cx);
                        done(this, cx);
                        this.build_with_another_library(cx);
                    }
                    Err(trouble) => {
                        this.library.trouble = Some(trouble);
                        if trouble == Trouble::ChangedSince {
                            this.library.given = None;
                        }
                        // It asks in the window when the answer about trust does not hold any more.
                        this.follow_the_folder(cx);
                    }
                }
                this.look_at_the_library(cx);
                renew_menus(cx);
                cx.notify();
            }));
        }));
        cx.notify();
    }

    /// Builds with the line that is there now. A game that runs goes on, and its next start builds.
    fn build_with_another_library(&mut self, cx: &mut Context<Self>) {
        // A person who stopped the build wants none, and one that lacks a part begins by itself.
        if self.is_playing() || matches!(self.stage, Stage::Stopped | Stage::PartsMissing) {
            return;
        }
        let runs_after = self.is_busy() && self.build.runs_after;
        self.start_build(cx);
        self.build.runs_after = runs_after;
    }
}
