// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! An app and an engine at one desk, for tests: both sides of a real connection in this process, and
//! no graphics card.

use std::error::Error;
use std::fs;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use bevy::MinimalPlugins;
use bevy::app::App;
use bevy::asset::AssetApp as _;
use bevy::image::Image;
use bevy::transform::TransformPlugin;
use tempfile::TempDir;
use wrensmith_link::Invitation;
use wrensmith_link::app::{AskError, Door, Engine, Expected, News, Pulse};
use wrensmith_link::engine::{Abilities, FromApp, Introduction, Link};
use wrensmith_link::message::{
    Event, FolderFound, LoadScene, OpenProject, PathInProject, ProjectFolder, Question,
    UnsavedEdits,
};
use wrensmith_project::trust::FolderMark;
use wrensmith_project::{Build, Folders, ProjectRoot};

use crate::disk::{self, DiskPlugin};
use crate::pace::Redraw;
use crate::questions::{self, QuestionPlugin, Questions};
use crate::scene::{Files, Problems, ScenePlugin, Scenes};
use crate::view::ViewPlugin;

pub(crate) type Outcome<T = ()> = Result<T, Box<dyn Error>>;

/// Much longer than anything here takes.
pub(crate) const LONG: Duration = Duration::from_secs(60);

/// The scene that most tests use.
pub(crate) const SCENE: &str = "assets/a.bsn";

pub(crate) fn app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        ScenePlugin::sources(Files::default()),
        ScenePlugin::assets(),
        TransformPlugin,
        bevy::scene::ScenePlugin,
        ViewPlugin,
        ScenePlugin,
        QuestionPlugin,
        DiskPlugin,
    ))
    .init_asset::<Image>()
    .init_resource::<Redraw>();
    app.update();
    app
}

/// Joins both sides, each on its own thread as in two processes.
pub(crate) fn both_sides(around: &Path) -> Outcome<(Engine, Link)> {
    let door = Door::open(&Folders::inside(around, Build::Release))?;
    let mut paper = Vec::new();
    door.invitation().give(&mut paper)?;
    let invitation = Invitation::get(paper.as_slice())?;
    let ours = Introduction {
        engine: "0.1.0".parse()?,
        bevy: crate::BEVY.parse()?,
        abilities: Abilities::all(),
    };
    let expected = Expected {
        app: "0.1.0".parse()?,
        bevy: crate::BEVY.parse()?,
        pulse: Pulse::default(),
    };
    let engine = thread::spawn(move || Link::join(invitation, ours, LONG));
    let app = door.wait(&expected, LONG)?;
    let engine = engine.join().map_err(|_panic| "the engine panics")??;
    Ok((app, engine))
}

/// The folders of a project and of the app. They stay when an engine crashes.
pub(crate) struct Room {
    folder: TempDir,
}

impl Room {
    /// Makes a project with one scene.
    pub(crate) fn with(scene: &str) -> Outcome<Self> {
        let folder = tempfile::tempdir()?;
        fs::create_dir_all(folder.path().join("game/assets"))?;
        let room = Self { folder };
        room.write(scene)?;
        Ok(room)
    }

    pub(crate) fn file(&self) -> std::path::PathBuf {
        self.folder.path().join("game").join(SCENE)
    }

    pub(crate) fn write(&self, content: impl AsRef<[u8]>) -> Outcome {
        Ok(fs::write(self.file(), content)?)
    }

    /// Starts an engine, and opens the project and the scene in it.
    pub(crate) fn start(&self) -> Outcome<Desk> {
        let mut desk = self.start_empty()?;
        desk.ask(LoadScene { scene: scene() })?;
        Ok(desk)
    }

    pub(crate) fn project(&self) -> Outcome<ProjectFolder> {
        let project = ProjectRoot::open(self.folder.path().join("game"))?;
        let mark = FolderMark::of(project.folder(), false).ok_or("a folder without a mark")?;
        Ok(ProjectFolder::new(project.folder(), mark)?)
    }

    pub(crate) fn start_empty(&self) -> Outcome<Desk> {
        let (editor, link) = both_sides(self.folder.path())?;
        let mut desk = Desk {
            app: app(),
            editor,
            link,
            heard: Vec::new(),
        };
        let handle = desk.link.handle();
        desk.app.world().resource::<Files>().tell_main_loop(handle);
        desk.ask(OpenProject {
            folder: self.project()?,
            unsaved: UnsavedEdits::Keep,
        })?;
        Ok(desk)
    }
}

pub(crate) fn scene() -> PathInProject {
    PathInProject::try_from(SCENE.to_owned()).expect("a path in a project")
}

/// An engine without pictures, and the app that talks to it.
pub(crate) struct Desk {
    pub(crate) app: App,
    editor: Engine,
    link: Link,
    heard: Vec<Event>,
}

impl Desk {
    /// Does what a round of the main loop does.
    pub(crate) fn round(&mut self) {
        while let Some(message) = self.link.next_within(Duration::from_millis(1)) {
            if let FromApp::Asked(asked) = message {
                self.app.world_mut().resource_mut::<Questions>().add(asked);
            }
        }
        let world = self.app.world_mut();
        disk::work(world);
        questions::work(world);
        self.app.update();
        let world = self.app.world_mut();
        world.resource_mut::<Problems>().tell(&self.link);
        while let Some(news) = self.editor.news() {
            if let News::Event(event) = news {
                self.heard.push(event);
            }
        }
    }

    /// Works for some time.
    pub(crate) fn work_for(&mut self, time: Duration) {
        let start = Instant::now();
        while start.elapsed() < time {
            self.round();
        }
    }

    pub(crate) fn ask<Q: Question>(&mut self, question: Q) -> Result<Q::Answer, AskError> {
        let answer = self.editor.ask(question, LONG);
        let answer = thread::spawn(move || answer.wait());
        while !answer.is_finished() {
            self.round();
        }
        answer.join().expect("no panic")
    }

    /// Works until something is so.
    pub(crate) fn wait(&mut self, what: &str, is_so: impl Fn(&Self) -> bool) -> Outcome {
        let start = Instant::now();
        while !is_so(self) {
            if start.elapsed() > LONG {
                return Err(format!("{what} never comes, and the scene is {}", self.text()).into());
            }
            self.round();
        }
        Ok(())
    }

    /// Returns what the app heard about the folder since the last call.
    pub(crate) fn found(&mut self) -> Vec<FolderFound> {
        self.round();
        self.round();
        let heard = std::mem::take(&mut self.heard).into_iter();
        let found = heard.filter_map(|event| match event {
            Event::FolderMissing { found } => Some(found),
            _ => None,
        });
        found.collect()
    }

    /// Returns the text of the scene as it is in the engine.
    pub(crate) fn text(&self) -> String {
        self.text_of(&scene())
    }

    pub(crate) fn text_of(&self, scene: &PathInProject) -> String {
        let scenes = self.app.world().resource::<Scenes>();
        let opened = scenes.get(scene).expect("an open scene");
        opened.scene.document().write()
    }
}
