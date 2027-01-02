// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock, PoisonError, RwLock, Weak};

use bevy::asset::AssetPath;
use bevy::asset::io::{AssetReader, AssetReaderError, PathStream, Reader, VecReader};
use bevy::ecs::resource::Resource;
use bevy::tasks::futures_lite::stream;
use wrensmith_link::engine::Handle;
use wrensmith_project::{Kind, PathError, ProjectPath, ProjectRoot};

use super::changed::Read;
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
pub(super) struct Shared {
    project: RwLock<Option<ProjectRoot>>,
    /// How many projects were opened.
    turn: AtomicUsize,
    /// Lets the main loop come round when something was read.
    main_loop: OnceLock<Handle>,
    longest_side: OnceLock<u32>,
    loading: Loading,
    /// The scenes in scenes that were read.
    pub(super) read: Read,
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

    fn find(&self, name: &str) -> Option<(ProjectPath, u64)> {
        let path = self.follow(name)?;
        let found = self.files.measure(path.path()).ok()?;
        self.data.borrow_mut().insert(name_of(path.path()));
        Some(found)
    }
}

impl Beside for Neighbours<'_> {
    fn size(&self, name: &str) -> Option<u64> {
        Some(self.find(name)?.1)
    }

    fn note_picture(&self, name: &str) {
        let name = self.follow(name).map(|path| name_of(path.path()));
        self.pictures.borrow_mut().extend(name);
    }

    fn read(&self, name: &str) -> Option<Vec<u8>> {
        read_at_most(self.find(name)?.0.open().ok()?, LARGEST_FILE, || {}).ok()
    }
}

impl Files {
    pub(crate) fn open(&self, project: ProjectRoot) {
        // Before the project, so that nothing of it is read for the one before.
        self.0.turn.fetch_add(1, Ordering::SeqCst);
        self.set(Some(project));
    }

    pub(super) fn shared(&self) -> &Shared {
        &self.0
    }

    pub(super) fn downgrade(&self) -> Weak<Shared> {
        Arc::downgrade(&self.0)
    }

    pub(super) fn upgrade(files: &Weak<Shared>) -> Option<Self> {
        files.upgrade().map(Self)
    }

    pub(crate) fn close(&self) {
        self.set(None);
    }

    fn set(&self, project: Option<ProjectRoot>) {
        self.loading().forget_models();
        self.0.read.forget();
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

    /// Returns the number of the project that was opened last.
    pub(super) fn turn(&self) -> usize {
        self.0.turn.load(Ordering::SeqCst)
    }

    pub(crate) fn project(&self) -> Option<ProjectRoot> {
        let project = self.0.project.read();
        let project = project.unwrap_or_else(PoisonError::into_inner);
        project.clone()
    }

    /// Finds a file below `assets`, after every link in its path is followed.
    ///
    /// A path that leads out of the project is refused.
    pub(super) fn find(&self, path: &Path) -> Result<ProjectPath, AssetReaderError> {
        let missing = || AssetReaderError::NotFound(path.to_owned());
        let project = self.project().ok_or_else(missing)?;
        let place = project.resolve(Path::new(ASSETS).join(path));
        match place {
            Ok(place) => Ok(place),
            Err(PathError::Lookup { source, .. }) => Err(source.into()),
            Err(error) => {
                let refused = io::Error::new(io::ErrorKind::PermissionDenied, error);
                Err(refused.into())
            }
        }
    }

    /// Finds a file as [`Self::find`] does, and returns its size too.
    fn measure(&self, path: &Path) -> Result<(ProjectPath, u64), AssetReaderError> {
        let place = self.find(path)?;
        let about = place.about().map_err(|error| not_there(error, path))?;
        // A pipe or a device would let the reader wait for ever.
        if about.kind == Kind::File {
            Ok((place, about.length))
        } else {
            Err(AssetReaderError::NotFound(path.to_owned()))
        }
    }

    /// Reads a file as a whole, which every loader of Bevy does too.
    fn read_all(&self, path: &Path, moves: impl FnMut()) -> Result<Checked, AssetReaderError> {
        let (place, _) = self.measure(path)?;
        let is_scene = is_scene(path);
        let largest = if is_scene {
            LARGEST_SCENE
        } else {
            LARGEST_FILE
        };
        let file = place.open();
        let bytes = file.and_then(|file| read_at_most(file, largest, moves));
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

fn is_scene(path: &Path) -> bool {
    path.extension().is_some_and(|kind| kind == "bsn")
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
        if is_scene(path) {
            // Before the content, so that a change while it is read counts too.
            self.watch(path, self.state_of(path));
        }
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
        let names = folder.names().map_err(|error| not_there(error, path))?;
        let names: Vec<PathBuf> = names
            .into_iter()
            .map(|name| path.join(name))
            .filter(|path| !is_hidden_or_settings(path))
            .collect();
        Ok(Box::new(stream::iter(names)))
    }

    async fn is_directory<'a>(&'a self, path: &'a Path) -> Result<bool, AssetReaderError> {
        let about = self.find(path)?.about();
        Ok(about.is_ok_and(|about| about.kind == Kind::Folder))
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

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::error::Error;
    use std::path::Path;
    use std::{fs, io};

    use bevy::asset::io::{AssetReader, AssetReaderError, Reader as _};
    use bevy::tasks::block_on;
    use wrensmith_link::message::ProjectFolder;
    use wrensmith_project::trust::FolderMark;
    use wrensmith_project::{ProjectRoot, WrongFolder, move_folder};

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

    /// A scene is open, and its folder is moved away. What stands in its place then has the same names, and nobody
    /// trusted it.
    #[test]
    fn nothing_is_read_from_a_folder_in_the_place_of_the_trusted_one() -> Result<(), Box<dyn Error>>
    {
        const MODEL: &str = r#"{"asset": {"version": "2.0"},
            "buffers": [{"uri": "a.bin", "byteLength": 4}]}"#;
        const NAMES: [&str; 5] = ["a.png", "a.png.meta", "a.gltf", "a.bin", "b.bsn"];
        let around = tempfile::tempdir()?;
        let game = around.path().join("game");
        let fill = |content: &str| -> io::Result<()> {
            fs::create_dir_all(game.join("assets"))?;
            for name in NAMES {
                let content = if name == "a.gltf" { MODEL } else { content };
                fs::write(game.join("assets").join(name), content)?;
            }
            Ok(())
        };
        fill("ours")?;
        let root = ProjectRoot::open(&game)?;
        let mark = FolderMark::of(root.folder(), false).ok_or("a folder without a mark")?;
        let files = Files::default();
        files.open(ProjectFolder::new(root.folder(), mark)?.open()?);
        let read = |name: &str| -> Result<Vec<u8>, AssetReaderError> {
            block_on(async {
                let mut bytes = Vec::new();
                let mut reader = AssetReader::read(&files, Path::new(name)).await?;
                reader.read_to_end(&mut bytes).await?;
                Ok(bytes)
            })
        };
        let meta = || block_on(files.read_meta_bytes(Path::new("a.png")));
        let names = || block_on(files.read_directory(Path::new(""))).is_ok();
        let found = || files.project().map(|project| project.take_seen());
        assert_eq!(read("a.png")?, b"ours");
        assert_eq!(meta()?, b"ours");
        assert!(names() && found() == Some(Vec::new()));

        let ours = around.path().join("ours");
        for (wrong, fills) in [(WrongFolder::Away, false), (WrongFolder::Another, true)] {
            if fills {
                fill("theirs")?;
            } else {
                move_folder(&game, &ours)?;
            }
            for name in NAMES {
                let answer = read(name);
                assert!(answer.is_err(), "{wrong:?}: {name} is read: {answer:?}");
            }
            assert!(meta().is_err() && !names(), "{wrong:?}");
            let is_folder = block_on(AssetReader::is_directory(&files, Path::new("")));
            assert!(!is_folder.unwrap_or(false), "{wrong:?}");
            // The app hears once what stands there, and not only that files are missing.
            assert_eq!(found(), Some(vec![wrong]));
        }
        move_folder(&game, &around.path().join("theirs"))?;
        move_folder(&ours, &game)?;
        assert_eq!(read("a.png")?, b"ours", "the trusted folder is back");
        Ok(())
    }
}
