// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The desk as the app and an agent use it, with files on a real disk and no engine.

mod closing;
mod compare;
mod drags;
mod edits;
mod ended;
mod engine;
mod files;
mod folder;
mod gestures;
mod inside;
mod names;
mod reading;
mod sky;
mod turns;
mod view;

use std::error::Error;
use std::fs;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use tempfile::TempDir;
use wrensmith_link::message::{
    EditScene, Event, LoadScene, LookAtScene, PathInProject, ProjectFolder, SceneAuthor,
    SceneChanges, SceneCommand, SceneEdit, SceneEdited, SceneState,
};
use wrensmith_project::ProjectRoot;
use wrensmith_project::trust::FolderMark;
use wrensmith_scene::file::Recovery;

use crate::closing::Writes;
use crate::desk::{Look, Message};
use crate::room::Room;
use crate::{Ask, Desk, DeskError, News, Pending, Project, ProjectNews, Unsaved};

type Outcome<T = ()> = Result<T, Box<dyn Error>>;

/// Much longer than anything here takes.
const LONG: Duration = Duration::from_secs(60);

/// The scene that most tests use.
const SCENE: &str = "assets/a.bsn";

/// The folders of a project and of the app. They stay when the app crashes.
struct Place {
    folder: TempDir,
}

impl Place {
    /// Makes a project with one scene.
    fn with(scene: &str) -> Outcome<Self> {
        let folder = tempfile::tempdir()?;
        fs::create_dir_all(folder.path().join("game/assets"))?;
        let place = Self { folder };
        place.write(scene)?;
        Ok(place)
    }

    fn file(&self) -> PathBuf {
        self.folder.path().join("game").join(SCENE)
    }

    fn write(&self, content: impl AsRef<[u8]>) -> Outcome {
        Ok(fs::write(self.file(), content)?)
    }

    fn read(&self) -> Outcome<String> {
        Ok(fs::read_to_string(self.file())?)
    }

    fn work(&self) -> PathBuf {
        self.folder.path().join("recovery")
    }

    /// Returns how many scenes are kept for a crash.
    fn kept(&self) -> usize {
        Recovery::left_behind(&self.work()).map_or(0, |files| files.len())
    }

    /// Opens a desk with the project and the scene in it.
    fn start(&self) -> Outcome<App> {
        let app = self.start_empty()?;
        app.ask(LoadScene { scene: scene() })?;
        Ok(app)
    }

    fn start_empty(&self) -> Outcome<App> {
        let desk = Desk::open(Some(self.work()))?;
        let folder = self.project()?;
        let (project, news) = desk.open_project(folder, Unsaved::Keep).wait()?;
        Ok(App {
            desk,
            project,
            news,
        })
    }

    fn project(&self) -> Outcome<ProjectFolder> {
        let project = ProjectRoot::open(self.folder.path().join("game"))?;
        folder_of(&project)
    }
}

/// Marks a folder as the trusted one.
fn folder_of(project: &ProjectRoot) -> Outcome<ProjectFolder> {
    let mark = FolderMark::of(project.folder(), false).ok_or("a folder without a mark")?;
    Ok(ProjectFolder::new(project.folder(), mark)?)
}

fn wait(what: &str, is_so: impl Fn() -> Outcome<bool>) -> Outcome {
    let start = Instant::now();
    while !is_so()? {
        if start.elapsed() > LONG {
            return Err(format!("{what} never comes").into());
        }
        thread::sleep(Duration::from_millis(5));
    }
    Ok(())
}

fn scene() -> PathInProject {
    PathInProject::try_from(SCENE.to_owned()).expect("a path in a project")
}

/// A command of the person.
const fn command(scene: PathInProject, edits: Vec<SceneEdit>) -> EditScene {
    EditScene {
        scene,
        command: SceneCommand {
            name: None,
            author: SceneAuthor::Person,
            edits,
            gesture: None,
        },
    }
}

struct App {
    desk: Desk,
    project: Project,
    news: ProjectNews,
}

impl App {
    fn begin<Q: Ask>(&self, question: Q) -> Pending<Q::Answer> {
        self.project.ask(question)
    }

    /// Closes the scene with its edits, after asking about them.
    fn throw_away(&self) -> Outcome {
        let unsaved = match self.project.close_scene(scene(), Unsaved::Keep).wait() {
            Err(DeskError::UnsavedEdits(scenes)) => scenes,
            other => return Ok(other?),
        };
        let unsaved = Unsaved::ThrowAway(unsaved);
        Ok(self.project.close_scene(scene(), unsaved).wait()?)
    }

    fn ask<Q: Ask>(&self, question: Q) -> Result<Q::Answer, DeskError> {
        self.begin(question).wait()
    }

    fn edit(&self, edit: SceneEdit) -> Result<SceneEdited, DeskError> {
        self.ask(command(scene(), vec![edit]))
    }

    fn state(&self) -> Outcome<SceneState> {
        Ok(self.ask(LookAtScene { scene: scene() })?)
    }

    /// Waits until the scene stands as wanted.
    fn wait(&self, what: &str, is_so: impl Fn(&SceneState) -> bool) -> Outcome {
        wait(what, || Ok(is_so(&self.state()?)))
    }

    /// Ends the desk at once, as when the app crashes.
    fn crash(self) {
        self.desk.send(Message::Crash);
    }

    fn heard(&self) -> Vec<Event> {
        // The news of an answer comes right behind it, so another answer is later than it.
        for _ in 0..2 {
            let _is_open = self.state();
        }
        let news = std::iter::from_fn(|| self.news.now());
        let events = news.filter_map(|news| match news {
            News::Event(event) => Some(event),
            _ => None,
        });
        events.collect()
    }

    /// Returns the changes that the app heard of since the last call.
    fn changes(&self) -> Vec<(SceneChanges, SceneState)> {
        let heard = self.heard().into_iter();
        let changes = heard.filter_map(|event| match event {
            Event::SceneChanged { changes, state, .. } => Some((changes, state)),
            _ => None,
        });
        changes.collect()
    }

    /// Returns the problems that the app heard of since the last call.
    fn problems(&self) -> Vec<String> {
        let heard = self.heard().into_iter();
        let texts = heard.filter_map(|event| match event {
            Event::Problem { text, .. } => Some(text.as_str().to_owned()),
            _ => None,
        });
        texts.collect()
    }

    /// Returns the text of the scene as it is open.
    fn text(&self) -> String {
        self.text_of(&scene())
    }

    fn text_of(&self, scene: &PathInProject) -> String {
        let scene = scene.clone();
        self.look(move |room| {
            let opened = room.scenes.get(&scene).expect("an open scene");
            opened.scene.document().write()
        })
    }

    /// Looks at everything that the thread of the desk has.
    fn look<T: Send + 'static>(&self, look: impl FnOnce(&mut Room) -> T + Send + 'static) -> T {
        let (tell, found) = std::sync::mpsc::channel();
        self.desk.send(Message::Test(Look(Box::new(move |room| {
            tell.send(look(room)).expect("a test that waits");
        }))));
        found.recv().expect("an open desk")
    }

    /// Writes down what is not saved, as when the desk closes.
    fn finish(&self) {
        self.look(|room| room.finish_with_the_disk(Writes::new().0));
    }

    /// Asks two things right after each other, and returns both answers.
    fn ask_both<A: Ask, B: Ask>(
        &self,
        first: A,
        second: B,
    ) -> (Result<A::Answer, DeskError>, Result<B::Answer, DeskError>) {
        let first = self.begin(first);
        let second = self.begin(second);
        (first.wait(), second.wait())
    }

    /// Waits until the disk has what is kept for a crash, or no longer has it.
    fn wait_for_kept(&self, place: &Place, count: usize) -> Outcome {
        wait("the kept edits", || {
            Ok(place.kept() == count && self.look(|room| room.disk.is_idle()))
        })
    }
}
