// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! One open project: whether it is trusted, and its build.
//!
//! Its window owns it. When the window closes, the game ends and the build stops, and what is finished stays on
//! the disk for the next time.
//!
//! - `build`: the build from the first check to its end
//! - `folder`: whether its folder is still the one that the person trusted
//! - `ended`: the question when it is not
//! - `moved`: what happens to its window when the folder is opened at another place
//! - `library`: whether the library of the game fits this Wrensmith
//! - `play`: the game in its own window
//! - `page`: the panel about the game
//! - `card`: the build itself on that page
//! - `problems`: the panel with what the compiler says
//! - `report`: what the list of background work says about the build
//! - `status`: the same in short, in the bars of the window
//! - `notes`: what else a person has to know, such as a question about Git
//! - `words`: what went wrong, and what helps

mod build;
mod card;
mod ended;
mod first_build;
mod folder;
pub(crate) mod library;
mod moved;
mod notes;
mod page;
mod play;
mod problems;
mod report;
mod status;
pub(crate) mod words;

use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::{
    App, AppContext, Context, Entity, SharedString, Subscription, Task, WeakEntity, actions,
};
use semver::Version;
use wrensmith_build::{RepositoryError, start_repository};
use wrensmith_project::look::{BevyVersion, Game, Support};
use wrensmith_project::trust::{GitTrust, TrustQuestion, TrustedProject};
use wrensmith_project::{Foreign, ProjectRoot};

use crate::computer::{self, Computer, Cover};
use crate::engine::{Engine, LacksTheFolder};
use crate::language::Text;
use crate::menus::{MenuName, Menus, Place};
use crate::panels::{self, PanelKind, Side};
use crate::scenes::open::Saves;
use crate::scenes::report::{Report, follow_a_save};
use crate::scenes::unsaved::{self, Closes, Left};
use crate::work::Running;
use crate::{home, opening, projects, tools};

pub(crate) use build::Stage;
pub(crate) use ended::leave_when_known;
pub(crate) use folder::look_again_with;
pub(crate) use library::renew_menus;
pub(crate) use moved::leave_the_old_place;
pub(crate) use notes::support as about_bevy;
pub(crate) use page::handle;

actions!(
    wrensmith,
    [
        /// Builds what changed, and starts the game of this window.
        RunGame,
        /// Ends the game of this window.
        StopGame,
        /// Builds the game of this window.
        BuildGame,
        /// Stops the build of this window.
        StopBuild,
        /// Shows the line that gives the game the newer library, and changes it after a yes.
        UpdateLibrary,
        /// Puts the line of the library back as it was.
        TakeLibraryBack,
        /// Shows the folder of the project in the file manager.
        ShowProjectFolder,
        /// Takes back that the project is trusted.
        StopTrusting,
        /// Closes the window of the project, and shows the start screen after the last one.
        CloseProject,
    ]
);

pub(crate) fn add_items(menus: &mut Menus) {
    // As in Godot. On a Mac the keys at the top change the light and the sound, and Command with a point cancels.
    let (run, stop) = if menus.is_mac() {
        ("cmd-r", "cmd-.")
    } else {
        ("f5", "f8")
    };
    menus.item_with_keys(
        Place(MenuName::Game, 20, 10),
        Text::new("game.run"),
        RunGame,
        run,
    );
    menus.item_with_keys(
        Place(MenuName::Game, 20, 20),
        Text::new("game.stop"),
        StopGame,
        stop,
    );
    menus.item(
        Place(MenuName::Game, 30, 10),
        Text::new("menu.game.build"),
        BuildGame,
    );
    menus.item(
        Place(MenuName::Game, 30, 20),
        Text::new("menu.game.stop_build"),
        StopBuild,
    );
    library::add_items(None, menus);
    let place = |order| Place(MenuName::File, 70, order);
    menus.item(
        place(10),
        Text::new("project.show_folder"),
        ShowProjectFolder,
    );
    menus.item(place(20), Text::new("project.stop_trusting"), StopTrusting);
    menus.item(
        Place(MenuName::File, 80, 20),
        Text::new("menu.file.close_project"),
        CloseProject,
    );
}

/// Adds the panels and the parts of the bars that every project has.
pub(crate) fn add_panels(cx: &mut App) {
    let title = Text::new("panel.game");
    panels::add(
        PanelKind::of_project("game", title, Side::Middle, 10, page::Page::new)
            .icon(IconName::Gamepad2),
        cx,
    );
    let title = Text::new("panel.problems");
    panels::add(
        PanelKind::of_project("problems", title, Side::Bottom, 30, problems::Problems::new)
            .icon(IconName::TriangleAlert),
        cx,
    );
    status::add(cx);
}

/// What a person agreed to, and what they saw then.
pub(crate) struct Agreed {
    pub(crate) project: TrustedProject,
    pub(crate) git: Git,
    pub(crate) question: Arc<TrustQuestion>,
    /// Files for AI tools that can start programs and are new since the last answer.
    pub(crate) new_ai_files: Vec<Foreign<PathBuf>>,
}

/// Whether the app may use Git in the project.
#[derive(Clone, Debug)]
pub(crate) enum Git {
    Known(GitTrust),
    /// Git did not say where its settings are, so a program that it starts can be missed.
    NoAnswer,
}

/// What opening a project found out.
pub(crate) struct Found {
    pub(crate) root: ProjectRoot,
    pub(crate) game: Game,
    /// Nothing when the person opened it without trust.
    pub(crate) agreed: Option<Agreed>,
}

/// A project with a window.
pub(crate) struct Project {
    root: ProjectRoot,
    game: Option<Game>,
    agreed: Option<Agreed>,
    stage: Stage,
    build: build::Told,
    /// Draws its scenes, as long as the person trusts it.
    engine: Entity<Engine>,
    /// Why a new project got no repository.
    no_repository: Option<RepositoryError>,
    /// Waits for tools, or listens to the build. Another one takes its place.
    work: Option<Task<()>>,
    /// Saves the scenes before the game starts. Dropping it starts none.
    saves_first: Option<Task<()>>,
    /// Stands in the list of background work while the build runs.
    report: Option<Running>,
    /// Stands in the same list while a scene takes long to open.
    scenes: Report,
    /// Keeps the look at the tools out of that list while the build waits for it.
    covers_the_check: Option<Entity<Cover>>,
    computer: Entity<Computer>,
    follows: folder::Follows,
    library: library::Known,
    /// The question with the unsaved work of a folder that is not here any more, as long as it is open.
    left: WeakEntity<Left>,
    _changes: [Subscription; 5],
}

impl Project {
    /// Makes a project of which only the folder is known.
    pub(crate) fn new(root: ProjectRoot, cx: &mut Context<Self>) -> Self {
        let computer = computer::the(cx);
        let engine = cx.new(Engine::new);
        let scenes = engine.read(cx).scenes().clone();
        Self {
            root,
            game: None,
            agreed: None,
            stage: Stage::NotTrusted(None),
            build: build::Told::default(),
            no_repository: None,
            work: None,
            saves_first: None,
            report: None,
            scenes: Report::default(),
            covers_the_check: None,
            follows: folder::Follows::default(),
            library: library::Known::default(),
            left: WeakEntity::new_invalid(),
            _changes: [
                cx.observe(&computer, |this, _, cx| this.the_computer_changed(cx)),
                cx.observe_self(Self::report),
                cx.observe(&engine, |this, _, cx| this.report_the_scenes(cx)),
                cx.subscribe(&scenes, |this, _, save: &Saves, cx| {
                    follow_a_save(this, save, cx);
                }),
                cx.subscribe(&engine, |this, _, _: &LacksTheFolder, cx| {
                    this.engine_lacks_the_folder(cx);
                }),
            ],
            engine,
            computer,
        }
    }

    /// Takes over what a look and the person said, and builds when that is allowed.
    pub(crate) fn take(&mut self, found: Found, cx: &mut Context<Self>) {
        self.game = Some(found.game);
        self.agreed = found.agreed;
        if let (Some(agreed), Some(game)) = (&self.agreed, &self.game) {
            let project = &agreed.project;
            // Its scenes do not need the build.
            self.engine
                .update(cx, |engine, cx| engine.allow(project, game, cx));
            self.start_build(cx);
            self.follow_the_folder(cx);
            self.look_at_the_library(cx);
            cx.notify();
        } else {
            self.stop_without_trust(cx);
        }
    }

    /// Takes over another answer about Git. The build goes on.
    pub(crate) fn take_answer_about_git(&mut self, found: Found, cx: &mut Context<Self>) {
        if self.agreed.is_some() && found.agreed.is_some() {
            self.agreed = found.agreed;
            if let (Some(agreed), Some(game)) = (&self.agreed, &self.game) {
                self.engine
                    .update(cx, |engine, cx| engine.follow(&agreed.project, game, cx));
            }
            self.follow_the_folder(cx);
            cx.notify();
        } else {
            // The look at Git found more, and the person did not agree to that. Or the trust ended
            // while they read the question.
            self.take(found, cx);
        }
    }

    pub(crate) const fn stage(&self) -> &Stage {
        &self.stage
    }

    pub(crate) fn root(&self) -> &ProjectRoot {
        &self.root
    }

    pub(crate) const fn engine(&self) -> &Entity<Engine> {
        &self.engine
    }

    /// Returns the game, once the app looked at the folder.
    pub(crate) const fn game(&self) -> Option<&Game> {
        self.game.as_ref()
    }

    /// Returns the unsaved work of a folder that is not here any more, while the question about it is open.
    pub(crate) fn left_work(&self) -> Option<Entity<Left>> {
        self.left.upgrade()
    }

    /// Returns the folder with the `Cargo.toml` of the game, once the app looked at it.
    pub(crate) fn game_folder(&self) -> Option<PathBuf> {
        let manifest = self.game.as_ref()?.manifest.absolute();
        Some(manifest.parent()?.to_owned())
    }

    /// Returns the proof that the person trusts the project.
    pub(crate) fn trusted(&self) -> Option<&TrustedProject> {
        self.agreed.as_ref().map(|agreed| &agreed.project)
    }

    /// Returns the name of the game as its package has it, once the app looked at the folder.
    pub(crate) fn game_name(&self) -> Option<String> {
        self.game.as_ref().map(|game| game.name.raw().clone())
    }

    /// Returns the name of the game, or else of the folder.
    pub(crate) fn name(&self) -> SharedString {
        match &self.game {
            Some(game) => game.title.to_string().into(),
            None => folder_name(&self.root),
        }
    }

    /// Says in a few words how far the project is, for a list of projects.
    pub(crate) fn status(&self) -> SharedString {
        match &self.stage {
            Stage::Building(running) => words::progress(&running.progress),
            Stage::Playing(_) => Text::new("game.title.runs").into(),
            _ => Text::new("projects.state.open").into(),
        }
    }

    /// Returns the version of Bevy that Cargo builds the game with, when the files of the game say it.
    pub(crate) fn bevy_version(&self) -> Option<&Version> {
        match &self.game.as_ref()?.bevy.version {
            BevyVersion::Exact(version) => Some(version),
            BevyVersion::Wanted(_) | BevyVersion::Unknown => None,
        }
    }

    fn support(&self) -> Option<Support> {
        self.game.as_ref().map(|game| game.bevy.support)
    }

    /// Starts a Git repository for a new project. The project works without one too.
    pub(crate) fn start_repository(&mut self, cx: &mut Context<Self>) {
        let (Some(project), Some(places)) = (self.trusted().cloned(), tools::places(cx)) else {
            return;
        };
        let programs = tools::programs(cx);
        let work = cx.background_spawn(async move {
            let programs = programs.await.ok_or(RepositoryError::NoAnswer)?;
            start_repository(&programs, &project, &places)
        });
        cx.spawn(async move |this, cx| {
            let started = work.await;
            // Fails when the window closed in the meantime.
            drop(this.update(cx, |this, cx| {
                this.no_repository = started.err();
                cx.notify();
            }));
        })
        .detach();
    }

    fn stop_trusting(&mut self, cx: &mut Context<Self>) {
        self.stop_without_trust(cx);
        opening::forget(self.root.clone(), cx);
    }

    /// Looks at the folder again, and asks what has to be asked.
    pub(crate) fn ask_again(&self, cx: &mut Context<Self>) {
        let folder = self.root.folder().to_owned();
        let game = self.game_name();
        let project = cx.entity();
        cx.defer(move |cx| opening::ask_again(folder, game, &project, cx));
    }
}

fn folder_name(root: &ProjectRoot) -> SharedString {
    let name = root.folder().file_name().unwrap_or_default();
    Foreign::from(name.to_string_lossy().into_owned())
        .to_string()
        .into()
}

/// Closes a window as the button of the system or a command asks. When it has a project, that
/// goes as [`close`] does it, and this says so.
pub(crate) fn closes(window: &mut gpui_kit::Window, cx: &mut App) -> bool {
    let projects = projects::the(cx);
    let has_project = projects
        .read(cx)
        .project_of(window.window_handle())
        .is_some();
    if has_project {
        close(window, cx);
    }
    has_project
}

/// Closes the project of a window, after a question when it has unsaved work. After the last one comes the start
/// screen, and the app stays.
///
/// It is so on all three systems. `AppKit` leaves the choice to the app, with
/// `applicationShouldTerminateAfterLastWindowClosed`.
pub(crate) fn close(window: &mut gpui_kit::Window, cx: &mut App) {
    // The project and its window are busy with the command that asks for this.
    window.defer(cx, move |window, cx| {
        match projects::of_window(window, cx) {
            Some(project) => unsaved::ask(&project, Closes::Project, window, cx, close_now),
            None => close_now(window, cx),
        }
    });
}

fn close_now(window: &mut gpui_kit::Window, cx: &mut App) {
    let is_last = projects::the(cx).read(cx).open_count() < 2;
    let window = window.window_handle();
    if !is_last {
        cx.defer(move |cx| drop(window.update(cx, |_, window, _| window.remove_window())));
        return;
    }
    // The app ends with its last window, so the other one comes first.
    home::show_then(
        home::Page::Projects,
        move |cx| drop(window.update(cx, |_, window, _| window.remove_window())),
        cx,
    );
}
