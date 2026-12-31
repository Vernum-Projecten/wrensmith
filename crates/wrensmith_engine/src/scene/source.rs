// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Where Bevy gets the files of a project from.
//!
//! Bevy gives the same handle for the same path as long as anybody holds it, also a thread that
//! still reads the file. A file of the next project with the same name would then be the old one. So
//! each project that opens has an asset source of its own, and none of its paths was there before.

use std::any::TypeId;
use std::path::Path;

use bevy::app::{App, Plugin};
use bevy::asset::io::{
    AssetReader, AssetReaderError, AssetSourceBuilder, AssetSourceId, PathStream, Reader,
};
use bevy::asset::{AssetApp as _, AssetPath, AssetServer, UntypedHandle};
use bevy::ecs::world::World;

use super::files::Files;

/// Bevy wants to know every source before it starts, so they take turns.
///
/// When a file is still read or held after so many more projects were opened, a file with the same
/// name in the last of them shows as the old one. Nothing prevents that, and only an engine that was
/// never ended in between can meet it.
pub(super) const SOURCES: usize = 256;

/// How the names of these sources begin.
const NAME: &str = "project-";

fn name_of(turn: usize) -> String {
    format!("{NAME}{}", turn % SOURCES)
}

/// Returns a path as a scene names it, without the source of the project.
pub(super) fn as_written(path: &AssetPath<'_>) -> AssetPath<'static> {
    let path = path.clone_owned();
    let source = path.source().as_str().unwrap_or_default();
    if source.starts_with(NAME) {
        path.with_source(AssetSourceId::Default)
    } else {
        path
    }
}

/// Lets Bevy load what a scene names, from the project that is open.
#[derive(Clone)]
pub(super) struct Loader {
    server: AssetServer,
    files: Files,
}

impl Loader {
    pub(super) fn of(world: &World) -> Self {
        Self {
            server: world.resource::<AssetServer>().clone(),
            files: world.resource::<Files>().clone(),
        }
    }

    pub(super) fn load(&self, asset: TypeId, path: AssetPath<'static>) -> UntypedHandle {
        let path = match path.source() {
            AssetSourceId::Default => path.with_source(name_of(self.files.turn())),
            // Such as one of Bevy's own, which are in the program.
            AssetSourceId::Name(_) => path,
        };
        self.server.load_builder().load_erased(asset, path)
    }
}

/// The files of the project that had this turn, and of no other one.
struct OfOneProject {
    files: Files,
    place: usize,
}

impl OfOneProject {
    fn open(&self, path: &Path) -> Result<&Files, AssetReaderError> {
        if self.files.turn() % SOURCES == self.place {
            Ok(&self.files)
        } else {
            Err(AssetReaderError::NotFound(path.to_owned()))
        }
    }
}

impl AssetReader for OfOneProject {
    async fn read<'a>(&'a self, path: &'a Path) -> Result<impl Reader + 'a, AssetReaderError> {
        AssetReader::read(self.open(path)?, path).await
    }

    async fn read_meta<'a>(&'a self, path: &'a Path) -> Result<impl Reader + 'a, AssetReaderError> {
        self.open(path)?.read_meta(path).await
    }

    async fn read_directory<'a>(
        &'a self,
        path: &'a Path,
    ) -> Result<Box<PathStream>, AssetReaderError> {
        self.open(path)?.read_directory(path).await
    }

    async fn is_directory<'a>(&'a self, path: &'a Path) -> Result<bool, AssetReaderError> {
        self.open(path)?.is_directory(path).await
    }
}

/// Adds the sources. The one without a name is for code that loads a file itself, as a game does.
pub(super) struct SourcePlugin(pub(super) Files);

impl Plugin for SourcePlugin {
    fn build(&self, app: &mut App) {
        let files = self.0.clone();
        let source = files.clone();
        app.insert_resource(files.clone()).register_asset_source(
            AssetSourceId::Default,
            AssetSourceBuilder::new(move || Box::new(source.clone())),
        );
        for place in 0..SOURCES {
            let files = files.clone();
            let source = AssetSourceBuilder::new(move || {
                Box::new(OfOneProject {
                    files: files.clone(),
                    place,
                })
            });
            app.register_asset_source(name_of(place), source);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::any::TypeId;
    use std::error::Error;
    use std::fs;
    use std::time::{Duration, Instant};

    use bevy::MinimalPlugins;
    use bevy::app::App;
    use bevy::asset::io::Reader;
    use bevy::asset::{
        Asset, AssetApp as _, AssetLoader, AssetPath, AssetPlugin, Assets, LoadContext,
        UntypedHandle,
    };
    use bevy::reflect::TypePath;
    use wrensmith_project::ProjectRoot;

    use super::{Loader, SourcePlugin, as_written};
    use crate::scene::Files;

    #[derive(Asset, TypePath)]
    struct Word(Vec<u8>);

    #[derive(TypePath)]
    struct WordLoader;

    impl AssetLoader for WordLoader {
        type Asset = Word;
        type Settings = ();
        type Error = std::io::Error;

        async fn load(
            &self,
            reader: &mut dyn Reader,
            (): &(),
            _: &mut LoadContext<'_>,
        ) -> Result<Word, Self::Error> {
            let mut bytes = Vec::new();
            reader.read_to_end(&mut bytes).await?;
            Ok(Word(bytes))
        }

        fn extensions(&self) -> &[&str] {
            &["word"]
        }
    }

    /// Somebody may still hold a file of the project before, and it may still be read.
    #[test]
    fn no_file_of_the_project_before_comes_back() -> Result<(), Box<dyn Error>> {
        let files = Files::default();
        let mut app = App::new();
        app.add_plugins((
            SourcePlugin(files.clone()),
            MinimalPlugins,
            AssetPlugin::default(),
        ))
        .init_asset::<Word>()
        .register_asset_loader(WordLoader);
        let (first, second) = (tempfile::tempdir()?, tempfile::tempdir()?);
        for (folder, text) in [(&first, "first"), (&second, "second")] {
            fs::create_dir_all(folder.path().join("assets"))?;
            fs::write(folder.path().join("assets/a.word"), text)?;
        }
        let load = |app: &App, folder: &tempfile::TempDir| -> Result<_, Box<dyn Error>> {
            files.open(ProjectRoot::open(folder.path())?);
            let path = AssetPath::parse("a.word").into_owned();
            Ok(Loader::of(app.world()).load(TypeId::of::<Word>(), path))
        };
        let read = |app: &mut App, handle: &UntypedHandle| {
            let start = Instant::now();
            loop {
                app.update();
                let words = app.world().resource::<Assets<Word>>();
                if let Some(word) = words.get(handle.id().typed::<Word>()) {
                    break String::from_utf8_lossy(&word.0).into_owned();
                }
                assert!(start.elapsed() < Duration::from_secs(60), "it never loads");
            }
        };
        let done = load(&app, &first)?;
        assert_eq!(read(&mut app, &done), "first");
        let held = load(&app, &second)?;
        assert_eq!(read(&mut app, &held), "second");
        // Nobody waits for this one.
        let begun = load(&app, &first)?;
        let last = load(&app, &second)?;
        assert_eq!(read(&mut app, &last), "second");
        assert_ne!(begun, last);
        assert_eq!(read(&mut app, &done), "first", "it stays what it was");
        let path = last.path().ok_or("a path")?;
        assert_eq!(as_written(path).to_string(), "a.word");
        Ok(())
    }
}
