// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Questions over a real connection, with both sides in this process and no graphics card.

use std::error::Error;
use std::fs;
use std::io;
use std::thread;
use std::time::{Duration, Instant};

use bevy::MinimalPlugins;
use bevy::app::App;
use bevy::asset::io::Reader;
use bevy::asset::{Asset, AssetApp as _, AssetLoader, AssetServer, Assets, Handle, LoadContext};
use bevy::image::Image;
use bevy::reflect::TypePath;
use bevy::transform::TransformPlugin;
use wrensmith_link::Invitation;
use wrensmith_link::app::{AskError, Door, Engine, Expected, Pulse};
use wrensmith_link::engine::{Abilities, FromApp, Introduction, Link};
use wrensmith_link::message::{CloseProject, LoadScene, PathInProject, Refusal};
use wrensmith_project::{Build, Folders, ProjectRoot};

use super::{QuestionPlugin, Questions, close_project, work};
use crate::pace::Redraw;
use crate::scene::{Files, ScenePlugin};
use crate::view::ViewPlugin;

type Outcome<T = ()> = Result<T, Box<dyn Error>>;

/// Much longer than anything here takes.
const LONG: Duration = Duration::from_secs(60);

/// A file whose content is its value.
#[derive(Asset, TypePath)]
struct Word(Vec<u8>);

#[derive(TypePath)]
struct WordLoader;

impl AssetLoader for WordLoader {
    type Asset = Word;
    type Settings = ();
    type Error = io::Error;

    async fn load(
        &self,
        reader: &mut dyn Reader,
        (): &(),
        _: &mut LoadContext<'_>,
    ) -> Result<Word, io::Error> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).await?;
        Ok(Word(bytes))
    }

    fn extensions(&self) -> &[&str] {
        &["word"]
    }
}

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        ScenePlugin::sources(Files::default()),
        ScenePlugin::assets(),
        TransformPlugin,
        ViewPlugin,
        ScenePlugin,
        QuestionPlugin,
    ))
    .init_asset::<Image>()
    .init_asset::<Word>()
    .register_asset_loader(WordLoader)
    .init_resource::<Redraw>();
    app.update();
    app
}

/// Joins both sides, each on its own thread as in two processes.
fn both_sides(folders: &Folders) -> Outcome<(Engine, Link)> {
    let door = Door::open(folders)?;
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

fn hear(link: &Link, app: &mut App) -> Outcome {
    match link.next_within(LONG) {
        Some(FromApp::Asked(asked)) => app.world_mut().resource_mut::<Questions>().add(asked),
        other => return Err(format!("no question, but {other:?}").into()),
    }
    Ok(())
}

#[test]
fn a_question_that_was_taken_back_while_it_waited_changes_nothing() -> Outcome {
    let around = tempfile::tempdir()?;
    let mut app = app();
    let project = ProjectRoot::open(around.path())?;
    app.world().resource::<Files>().open(project);
    let (editor, link) = both_sides(&Folders::inside(around.path(), Build::Release))?;
    let closing = editor.ask(CloseProject {}, LONG);
    hear(&link, &mut app)?;
    drop(closing);
    let missing = PathInProject::try_from("assets/none.bsn".to_owned())?;
    // It is behind the news that the first one was taken back, so the engine knows that now.
    let loading = editor.ask(LoadScene { scene: missing }, LONG);
    hear(&link, &mut app)?;
    let start = Instant::now();
    while app.world().resource::<Questions>().is_busy() {
        assert!(start.elapsed() < LONG, "no end");
        work(app.world_mut());
        app.update();
    }
    let answer = loading.wait();
    assert_eq!(answer, Err(AskError::Refused(Refusal::SceneNotFound)));
    Ok(())
}

/// Loads the word of the open project.
fn word(app: &mut App) -> Outcome<(Handle<Word>, Vec<u8>)> {
    let handle: Handle<Word> = app.world().resource::<AssetServer>().load("a.word");
    let start = Instant::now();
    loop {
        if let Some(word) = app.world().resource::<Assets<Word>>().get(&handle) {
            let bytes = word.0.clone();
            return Ok((handle, bytes));
        }
        if start.elapsed() > LONG {
            return Err("it never loads".into());
        }
        app.update();
    }
}

#[test]
fn bevy_forgets_the_files_of_a_project_before_the_next_question() -> Outcome {
    let (first, second) = (tempfile::tempdir()?, tempfile::tempdir()?);
    for (folder, text) in [(&first, "first"), (&second, "second")] {
        fs::create_dir_all(folder.path().join("assets"))?;
        fs::write(folder.path().join("assets/a.word"), text)?;
    }
    let open = |app: &App, folder: &tempfile::TempDir| -> Outcome {
        let project = ProjectRoot::open(folder.path())?;
        app.world().resource::<Files>().open(project);
        Ok(())
    };
    let mut app = app();
    open(&app, &first)?;
    let (used, bytes) = word(&mut app)?;
    assert_eq!(bytes, b"first");
    let path = PathInProject::try_from("assets/a.bsn".to_owned())?;
    let scene = crate::scene::parse("#A").map_err(|refusal| refusal.to_string())?;
    crate::scene::add(app.world_mut(), &path, scene);
    let mut questions = Questions::default();
    close_project(app.world_mut(), &mut questions);
    drop(used);
    app.insert_resource(questions);
    while app.world().resource::<Questions>().is_busy() {
        work(app.world_mut());
        app.update();
    }
    open(&app, &second)?;
    let (_used, bytes) = word(&mut app)?;
    assert_eq!(bytes, b"second");
    Ok(())
}
