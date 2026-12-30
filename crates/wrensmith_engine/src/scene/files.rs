// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, RwLock};

use bevy::app::{App, Plugin};
use bevy::asset::io::{
    AssetReader, AssetReaderError, AssetSourceBuilder, AssetSourceId, PathStream, Reader, VecReader,
};
use bevy::asset::{AssetApp as _, AssetPath};
use bevy::ecs::resource::Resource;
use bevy::tasks::futures_lite::stream;
use wrensmith_link::engine::Handle;
use wrensmith_link::message::PathInProject;
use wrensmith_project::{PathError, ProjectRoot};

use super::limits::{LARGEST_FILE, read_at_most};
use super::model::{Beside, check_model};
use super::picture::check_picture;

/// The folder where a game made with Bevy keeps its files.
pub(super) const ASSETS: &str = "assets";

/// The files of the project that is open. The threads of Bevy that load files share it.
#[derive(Clone, Default, Resource)]
pub(crate) struct Files(Arc<Shared>);

#[derive(Default)]
struct Shared {
    project: RwLock<Option<ProjectRoot>>,
    /// Lets the main loop come round when something was read.
    main_loop: OnceLock<Handle>,
    longest_side: OnceLock<u32>,
    /// The scene in the view.
    scene: Mutex<Option<PathInProject>>,
}

/// The files that a model names, which stand beside it.
struct Neighbours<'a> {
    files: &'a Files,
    path: &'a Path,
}

impl Neighbours<'_> {
    /// Finds a file as the reader of models does.
    fn find(&self, name: &str) -> Option<PathBuf> {
        let path = AssetPath::from_path(self.path)
            .resolve_embed_str(name)
            .ok()?;
        let place = self.files.find(path.path()).ok()?;
        place.is_file().then_some(place)
    }
}

impl Beside for Neighbours<'_> {
    fn size(&self, name: &str) -> Option<u64> {
        Some(self.find(name)?.metadata().ok()?.len())
    }

    fn read(&self, name: &str) -> Option<Vec<u8>> {
        read_at_most(&self.find(name)?, LARGEST_FILE).ok()
    }
}

impl Files {
    pub(crate) fn open(&self, project: ProjectRoot) {
        self.set(Some(project));
    }

    pub(crate) fn close(&self) {
        self.set(None);
    }

    fn set(&self, project: Option<ProjectRoot>) {
        let place = &self.0.project;
        *place.write().unwrap_or_else(|broken| {
            place.clear_poison();
            broken.into_inner()
        }) = project;
    }

    /// Takes the way to the main loop. The first one counts.
    pub(crate) fn tell_main_loop(&self, main_loop: Handle) {
        drop(self.0.main_loop.set(main_loop));
    }

    /// Notes which scene is in the view.
    pub(super) fn set_scene(&self, scene: Option<PathInProject>) {
        *self.0.scene.lock().unwrap_or_else(PoisonError::into_inner) = scene;
    }

    /// Returns the scene in the view, also for another thread while the main loop is busy.
    pub(crate) fn scene(&self) -> Option<PathInProject> {
        let scene = self.0.scene.lock();
        scene.unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Says that something was read. The main loop rests between two rounds and would find it
    /// only then.
    pub(crate) fn have_news(&self) {
        if let Some(main_loop) = self.0.main_loop.get() {
            main_loop.wake();
        }
    }

    pub(crate) fn project(&self) -> Option<ProjectRoot> {
        let project = self.0.project.read();
        let project = project.unwrap_or_else(PoisonError::into_inner);
        project.clone()
    }

    /// Finds a file below `assets`, after every link in its path is followed.
    ///
    /// A path that leads out of the project is refused.
    fn find(&self, path: &Path) -> Result<PathBuf, AssetReaderError> {
        let missing = || AssetReaderError::NotFound(path.to_owned());
        let project = self.project().ok_or_else(missing)?;
        let place = project.resolve(Path::new(ASSETS).join(path));
        match place {
            Ok(place) => Ok(place.absolute().to_owned()),
            Err(PathError::Lookup { source, .. }) => Err(source.into()),
            Err(error) => {
                let refused = io::Error::new(io::ErrorKind::PermissionDenied, error);
                Err(refused.into())
            }
        }
    }

    /// Reads a file as a whole, which every loader of Bevy does too.
    fn read_all(&self, path: &Path) -> Result<VecReader, AssetReaderError> {
        let place = self.find(path)?;
        let missing = || AssetReaderError::NotFound(path.to_owned());
        // A pipe or a device would let the reader wait for ever.
        if !place
            .metadata()
            .map_err(|error| not_there(error, path))?
            .is_file()
        {
            return Err(missing());
        }
        let bytes = read_at_most(&place, LARGEST_FILE).map_err(|error| not_there(error, path))?;
        let longest = self.longest_side();
        let beside = Neighbours { files: self, path };
        check_picture(&bytes, longest)
            .and_then(|_| check_model(&bytes, longest, &beside))
            .map_err(io::Error::from)?;
        Ok(VecReader::new(bytes))
    }

    /// Takes the longest side of a picture that the graphics card draws. The first one counts.
    pub(crate) fn tell_longest_side(&self, longest: u32) {
        self.0.longest_side.get_or_init(|| longest);
    }

    fn longest_side(&self) -> u32 {
        const USUAL: u32 = 16384;
        self.0.longest_side.get().copied().unwrap_or(USUAL)
    }
}

/// Bevy has its own error for a file that is not there, and asks for a `.meta` file that way.
fn not_there(error: io::Error, path: &Path) -> AssetReaderError {
    if error.kind() == io::ErrorKind::NotFound {
        AssetReaderError::NotFound(path.to_owned())
    } else {
        error.into()
    }
}

/// Returns the file with the settings of a file, which has `.meta` behind its name.
fn meta_of(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".meta");
    name.into()
}

#[expect(
    clippy::unused_async_trait_impl,
    reason = "Bevy calls these on threads that may wait for the disk"
)]
impl AssetReader for Files {
    async fn read<'a>(&'a self, path: &'a Path) -> Result<impl Reader + 'a, AssetReaderError> {
        let read = self.read_all(path);
        self.have_news();
        read
    }

    async fn read_meta<'a>(&'a self, path: &'a Path) -> Result<impl Reader + 'a, AssetReaderError> {
        self.read_all(&meta_of(path))
    }

    async fn read_directory<'a>(
        &'a self,
        path: &'a Path,
    ) -> Result<Box<PathStream>, AssetReaderError> {
        let folder = self.find(path)?;
        let entries = std::fs::read_dir(folder).map_err(|error| not_there(error, path))?;
        let names: Vec<PathBuf> = entries
            .filter_map(|entry| Some(path.join(entry.ok()?.file_name())))
            .filter(|path| !is_hidden_or_settings(path))
            .collect();
        Ok(Box::new(stream::iter(names)))
    }

    async fn is_directory<'a>(&'a self, path: &'a Path) -> Result<bool, AssetReaderError> {
        Ok(self.find(path)?.is_dir())
    }
}

/// Bevy leaves these out of a folder too.
fn is_hidden_or_settings(path: &Path) -> bool {
    let is_settings = path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("meta"));
    let name = path.file_name().unwrap_or_default();
    is_settings || name.as_encoded_bytes().starts_with(b".")
}

/// Bevy asks for its sources of files when it is built, and a project opens later. So the source
/// stays, and looks up the project each time.
pub(super) struct SourcePlugin;

impl Plugin for SourcePlugin {
    fn build(&self, app: &mut App) {
        let files = Files::default();
        let source = files.clone();
        app.insert_resource(files).register_asset_source(
            AssetSourceId::Default,
            AssetSourceBuilder::new(move || Box::new(source.clone())),
        );
    }
}
