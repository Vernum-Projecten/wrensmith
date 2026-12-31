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
    EditScene, Event, FolderFound, KeepWork, LoadScene, LookAtScene, OpenProject, PathInProject,
    ProjectFolder, Question, SceneAuthor, SceneChanges, SceneCommand, SceneEdit, SceneEdited,
    SceneState, UnsavedEdits, WorkFolder,
};
use wrensmith_project::trust::FolderMark;
use wrensmith_project::{Build, Folders, ProjectRoot};
use wrensmith_scene::file::Recovery;

use crate::disk::{self, Disk, DiskPlugin};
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

    pub(crate) fn read(&self) -> Outcome<String> {
        Ok(fs::read_to_string(self.file())?)
    }

    pub(crate) fn work(&self) -> std::path::PathBuf {
        self.folder.path().join("recovery")
    }

    /// Returns how many scenes are kept for a crash.
    pub(crate) fn kept(&self) -> usize {
        Recovery::left_behind(&self.work()).map_or(0, |files| files.len())
    }

    /// Starts an engine, and opens the project and the scene in it.
    pub(crate) fn start(&self) -> Outcome<Desk> {
        let mut desk = self.start_empty()?;
        desk.ask(LoadScene { scene: scene() })?;
        Ok(desk)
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
        let folder = WorkFolder::new(self.work())?;
        desk.ask(KeepWork { folder })?;
        let project = ProjectRoot::open(self.folder.path().join("game"))?;
        let mark = FolderMark::of(project.folder(), false).ok_or("a folder without a mark")?;
        let folder = ProjectFolder::new(project.folder(), mark)?;
        desk.ask(OpenProject {
            folder,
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

impl Drop for Desk {
    /// Otherwise a last write makes the folder again that the test removes.
    fn drop(&mut self) {
        let world = self.app.world_mut();
        let files = world.resource::<Files>().clone();
        let mut disk = world.resource_mut::<Disk>();
        disk.wait_for_writes(&files).until_done();
    }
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
        world.resource_mut::<Scenes>().tell(&self.link);
        world.resource_mut::<Problems>().tell(&self.link);
        while let Some(news) = self.editor.news() {
            if let News::Event(event) = news {
                self.heard.push(event);
            }
        }
    }

    /// Asks two things right after each other, and returns both answers.
    pub(crate) fn ask_both<A: Question, B: Question>(
        &mut self,
        first: A,
        second: B,
    ) -> (Result<A::Answer, AskError>, Result<B::Answer, AskError>) {
        self.ask_while(first, |desk| desk.ask(second))
    }

    /// Asks something, and does something else before the answer is looked at.
    pub(crate) fn ask_while<Q: Question, T>(
        &mut self,
        question: Q,
        other: impl FnOnce(&mut Self) -> T,
    ) -> (Result<Q::Answer, AskError>, T) {
        let first = self.editor.ask(question, LONG);
        let first = thread::spawn(move || first.wait());
        let second = other(self);
        while !first.is_finished() {
            self.round();
        }
        (first.join().expect("no panic"), second)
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

    pub(crate) fn edit(&mut self, edit: SceneEdit) -> Result<SceneEdited, AskError> {
        self.ask(EditScene {
            scene: scene(),
            command: SceneCommand {
                name: None,
                author: SceneAuthor::Person,
                edits: vec![edit],
                gesture: None,
            },
        })
    }

    pub(crate) fn state(&mut self) -> Outcome<SceneState> {
        Ok(self.ask(LookAtScene { scene: scene() })?)
    }

    /// Works until the scene stands as wanted.
    pub(crate) fn wait(&mut self, what: &str, is_so: impl Fn(&SceneState) -> bool) -> Outcome {
        let start = Instant::now();
        loop {
            let state = self.state()?;
            if is_so(&state) {
                return Ok(());
            }
            if start.elapsed() > LONG {
                return Err(format!("{what} never comes, and the scene is {state:?}").into());
            }
            self.round();
        }
    }

    /// Returns the changes that the app heard of since the last call.
    pub(crate) fn changes(&mut self) -> Vec<(SceneChanges, SceneState)> {
        self.round();
        self.round();
        let heard = std::mem::take(&mut self.heard).into_iter();
        let changes = heard.filter_map(|event| match event {
            Event::SceneChanged { changes, state, .. } => Some((changes, state)),
            _ => None,
        });
        changes.collect()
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

    /// Returns the problems that the app heard of since the last call.
    pub(crate) fn problems(&mut self) -> Vec<String> {
        self.round();
        self.round();
        let heard = std::mem::take(&mut self.heard).into_iter();
        let texts = heard.filter_map(|event| match event {
            Event::Problem { text, .. } => Some(text.as_str().to_owned()),
            _ => None,
        });
        texts.collect()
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
