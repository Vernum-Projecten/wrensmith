// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Questions over a real connection, with both sides in this process and no graphics card.

mod copy;
mod edits;

use std::fs;
use std::io;
use std::time::Instant;

use bevy::app::App;
use bevy::asset::io::Reader;
use bevy::asset::{Asset, AssetApp as _, AssetLoader, AssetServer, Assets, Handle, LoadContext};
use bevy::reflect::TypePath;
use wrensmith_link::app::AskError;
use wrensmith_link::engine::{FromApp, Link};
use wrensmith_link::message::{CloseProject, LoadScene, PathInProject, Refusal};
use wrensmith_project::ProjectRoot;

use super::{Questions, close_project, work};
use crate::desk::{self, LONG, Outcome, both_sides};
use crate::scene::Files;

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
    let mut app = desk::app();
    app.init_asset::<Word>().register_asset_loader(WordLoader);
    app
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
    let (editor, link) = both_sides(around.path())?;
    let closing = editor.ask(CloseProject::default(), LONG);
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
    crate::scene::add(app.world_mut(), crate::scene::opened(&path, "#A"));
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
