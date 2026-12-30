// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock, PoisonError, RwLock};

use bevy::app::{App, Plugin};
use bevy::asset::io::{
    AssetReader, AssetReaderError, AssetSourceBuilder, AssetSourceId, PathStream, Reader, VecReader,
};
use bevy::asset::{AssetApp as _, AssetPath};
use bevy::ecs::resource::Resource;
use bevy::tasks::futures_lite::stream;
use wrensmith_link::engine::Handle;
use wrensmith_project::{PathError, ProjectRoot};

use super::limits::{Beyond, LARGEST_FILE, LARGEST_SCENE, read_at_most};
use super::loading::{Content, Loading, Underway};
use super::model::{Beside, check_model};
use super::picture::check_picture;
use super::shown::files_in;

/// How much larger a scene is in memory than its text. Four times that counts, as for each file.
const SIZE_OF_SCENE: u64 = 8;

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
    loading: Loading,
}

/// The files that a model names, which stand beside it.
struct Neighbours<'a> {
    files: &'a Files,
    path: &'a Path,
    /// The names of the ones that its reader reads too.
    data: RefCell<BTreeSet<String>>,
    /// The names of the pictures, which Bevy reads later.
    pictures: RefCell<BTreeSet<String>>,
}

impl Neighbours<'_> {
    /// Follows a name as the reader of models does.
    fn follow(&self, name: &str) -> Option<AssetPath<'_>> {
        AssetPath::from_path(self.path).resolve_embed_str(name).ok()
    }

    fn find(&self, name: &str) -> Option<PathBuf> {
        let path = self.follow(name)?;
        let place = self.files.find(path.path()).ok()?;
        if !place.is_file() {
            return None;
        }
        self.data.borrow_mut().insert(name_of(path.path()));
        Some(place)
    }
}

impl Beside for Neighbours<'_> {
    fn size(&self, name: &str) -> Option<u64> {
        Some(self.find(name)?.metadata().ok()?.len())
    }

    fn note_picture(&self, name: &str) {
        let name = self.follow(name).map(|path| name_of(path.path()));
        self.pictures.borrow_mut().extend(name);
    }

    fn read(&self, name: &str) -> Option<Vec<u8>> {
        read_at_most(&self.find(name)?, LARGEST_FILE, || {}).ok()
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
        self.loading().forget_models();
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

    /// What is being loaded, for every thread.
    pub(crate) fn loading(&self) -> &Loading {
        &self.0.loading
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

    /// Finds a file as [`Self::find`] does, and returns its size too.
    fn measure(&self, path: &Path) -> Result<(PathBuf, u64), AssetReaderError> {
        let place = self.find(path)?;
        let about = place.metadata().map_err(|error| not_there(error, path))?;
        // A pipe or a device would let the reader wait for ever.
        if about.is_file() {
            Ok((place, about.len()))
        } else {
            Err(AssetReaderError::NotFound(path.to_owned()))
        }
    }

    /// Reads a file as a whole, which every loader of Bevy does too.
    fn read_all(&self, path: &Path, moves: impl FnMut()) -> Result<Checked, AssetReaderError> {
        let (place, _) = self.measure(path)?;
        let is_scene = path.extension().is_some_and(|kind| kind == "bsn");
        let largest = if is_scene {
            LARGEST_SCENE
        } else {
            LARGEST_FILE
        };
        let bytes = read_at_most(&place, largest, moves);
        let bytes = bytes.map_err(|error| not_there(error, path))?;
        let longest = self.longest_side();
        let beside = Neighbours {
            files: self,
            path,
            data: RefCell::default(),
            pictures: RefCell::default(),
        };
        let picture = check_picture(&bytes, longest).map_err(io::Error::from)?;
        let model = check_model(&bytes, longest, &beside).map_err(io::Error::from)?;
        let own = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        let mut made = picture.saturating_add(model.made);
        let mut pictures = beside.pictures.into_inner();
        if is_scene {
            made = own.saturating_mul(SIZE_OF_SCENE);
            pictures = files_in_scene(&bytes);
        }
        // The reader of models holds the data of a `.glb` file three times, and a system can keep
        // that for a while after it is done.
        let held = own.saturating_add(model.data.saturating_mul(2));
        // Then the rest is there four times for a moment: for Bevy, for the part that draws, on
        // its way to the graphics card, and on a card that shares the memory of the computer.
        let size = held.saturating_add(made.saturating_mul(4));
        Ok(Checked {
            bytes,
            size,
            beside: beside.data.into_inner(),
            pictures,
        })
    }

    /// Reads a file when there is memory for it and for what its reader makes of it.
    async fn read_with_room(
        &self,
        path: &Path,
        underway: &Underway,
    ) -> Result<VecReader, AssetReaderError> {
        let (_, mut size) = self.measure(path)?;
        if size > LARGEST_FILE {
            // No computer reads this one, so it does not count as too little memory.
            let most = LARGEST_FILE;
            return Err(io::Error::from(Beyond::Size { most }).into());
        }
        loop {
            let has_room = underway.wait_for_room(size).await;
            has_room.map_err(io::Error::from)?;
            let read = self.read_all(path, || underway.moves())?;
            if !read.pictures.is_empty() {
                underway.names(read.pictures);
            }
            if underway.unpacks(read.size, read.beside) {
                return Ok(VecReader::new(read.bytes));
            }
            // It gives the memory back and waits. Many files that wait would fill it otherwise.
            size = read.size;
        }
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

/// A file that no limit refuses.
struct Checked {
    bytes: Vec<u8>,
    /// The memory that it takes until it is done, with all that its reader makes of it.
    size: u64,
    /// The names of the files that its reader reads itself.
    beside: BTreeSet<String>,
    /// The names of the pictures and other files that Bevy reads after it.
    pictures: BTreeSet<String>,
}

/// Returns the names of the files that another scene names.
fn files_in_scene(bytes: &[u8]) -> BTreeSet<String> {
    let scene = str::from_utf8(bytes).ok();
    // The loader says what is wrong with it.
    let scene = scene.and_then(|text| wrensmith_bsn::read(text).ok());
    let mut names = BTreeSet::new();
    let mut waiting = scene.map_or_else(Vec::new, |scene| scene.things);
    while let Some(thing) = waiting.pop() {
        let parts = thing.parts.iter();
        names.extend(parts.flat_map(|part| files_in(&part.kind)));
        waiting.extend(thing.lists.into_iter().flat_map(|(_, things)| things));
    }
    names
}

/// Returns the name of a file below `assets` in the project.
pub(super) fn name_of(path: &Path) -> String {
    let path = path.to_string_lossy().replace('\\', "/");
    format!("{ASSETS}/{path}")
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
        let underway = self.loading().begins(name_of(path));
        let read = self.read_with_room(path, &underway).await;
        self.have_news();
        read.map(|bytes| Content::new(bytes, underway))
    }

    async fn read_meta<'a>(&'a self, path: &'a Path) -> Result<impl Reader + 'a, AssetReaderError> {
        let read = self.read_all(&meta_of(path), || {});
        read.map(|read| VecReader::new(read.bytes))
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
pub(super) struct SourcePlugin(pub(super) Files);

impl Plugin for SourcePlugin {
    fn build(&self, app: &mut App) {
        let files = self.0.clone();
        let source = files.clone();
        app.insert_resource(files).register_asset_source(
            AssetSourceId::Default,
            AssetSourceBuilder::new(move || Box::new(source.clone())),
        );
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::error::Error;
    use std::fs;
    use std::path::Path;

    use wrensmith_project::ProjectRoot;

    use super::Files;

    #[test]
    fn it_knows_the_files_that_a_model_names() -> Result<(), Box<dyn Error>> {
        let folder = tempfile::tempdir()?;
        let models = folder.path().join("assets/models");
        fs::create_dir_all(&models)?;
        fs::write(models.join("a.bin"), [0; 1000])?;
        let model = r#"{"asset": {"version": "2.0"},
            "buffers": [{"uri": "a.bin", "byteLength": 1000}],
            "images": [{"uri": "../my%20wall.png"}], "textures": [{"source": 0}]}"#;
        fs::write(models.join("a.gltf"), model)?;
        let files = Files::default();
        files.open(ProjectRoot::open(folder.path())?);
        let read = files.read_all(Path::new("models/a.gltf"), || {})?;
        let names = |name: &str| BTreeSet::from([name.to_owned()]);
        assert_eq!(read.pictures, names("assets/my wall.png"));
        assert_eq!(read.beside, names("assets/models/a.bin"));
        let own = u64::try_from(read.bytes.len())?;
        assert_eq!(read.size, own + 2 * 1000);
        Ok(())
    }
}
