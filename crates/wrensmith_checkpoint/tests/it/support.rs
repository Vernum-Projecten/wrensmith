// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Once;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant, SystemTime};

use sha2::{Digest as _, Sha256};
use wrensmith_checkpoint::{
    Cause, Checkpoint, CheckpointId, Checkpoints, Choice, Found, NewCheckpoint, Opened, Restored,
    StoreError, Stores, Work,
};
use wrensmith_project::trust::OwnFolders;
use wrensmith_project::{Build, Folders, ProjectRoot};

pub(crate) type Answer = Result<(), Box<dyn Error>>;

/// What stands at a path: the bytes with the right to run it, the target of a link, or a folder.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum There {
    File(Vec<u8>, bool),
    Link(PathBuf),
    Folder,
}

pub(crate) struct World {
    around: PathBuf,
    /// Removes the folder, unless another program made it.
    #[cfg_attr(windows, expect(dead_code, reason = "it only has to live"))]
    own: Option<tempfile::TempDir>,
}

/// Goes on to the end, and tells nobody.
pub(crate) fn quiet() -> Work<'static> {
    Work::new(&|_| {}, &|| true)
}

/// Whether a test works on a disk that keeps the time in steps of seconds.
static ARE_TIMES_COARSE: AtomicBool = AtomicBool::new(false);

pub(crate) fn times_are_coarse() {
    ARE_TIMES_COARSE.store(true, Ordering::Relaxed);
}

/// `WRENSMITH_TEST_DISKS` says so when somebody runs the random tests with `TMPDIR` on such a disk.
pub(crate) fn are_times_coarse() -> bool {
    ARE_TIMES_COARSE.load(Ordering::Relaxed) || std::env::var_os("WRENSMITH_TEST_DISKS").is_some()
}

/// Far enough from the files that a test has just written, so the next look believes their stamps.
///
/// On a disk that keeps the time in steps of seconds that would be a lie.
pub(crate) fn later() -> SystemTime {
    SystemTime::now() + Duration::from_secs(if are_times_coarse() { 0 } else { 10 })
}

pub(crate) fn asked(label: &str) -> NewCheckpoint {
    NewCheckpoint {
        now: later(),
        cause: Cause::Asked,
        label: Some(label.into()),
        needed_by: None,
    }
}

/// Says whether a random test may take another case.
///
/// The run at night asks for thousands, and a case that restores several times takes about a second. A
/// test may take five minutes, so two leave room for the last case and for making one that found
/// something smaller. `WRENSMITH_TEST_MINUTES` gives a search by hand more time.
///
/// When the time is over, the test says how many cases it did.
#[expect(clippy::print_stdout, reason = "somebody looks at it after a night")]
pub(crate) fn has_time(start: Instant) -> bool {
    /// How many cases began. `cargo nextest` gives each test its own process.
    static CASES: AtomicUsize = AtomicUsize::new(0);
    static IS_TOLD: Once = Once::new();
    let minutes = std::env::var("WRENSMITH_TEST_MINUTES").ok();
    let minutes = minutes
        .and_then(|minutes| minutes.parse().ok())
        .unwrap_or(2);
    let has_time = start.elapsed() < Duration::from_mins(minutes);
    if has_time {
        CASES.fetch_add(1, Ordering::Relaxed);
    } else {
        IS_TOLD.call_once(|| {
            let cases = CASES.load(Ordering::Relaxed);
            println!("the time was over after {cases} random cases");
        });
    }
    has_time
}

/// Some tests close a folder, and nobody can remove what is in a closed one.
#[cfg(unix)]
impl Drop for World {
    fn drop(&mut self) {
        if self.own.is_some() {
            open_all(&self.around);
        }
    }
}

#[cfg(unix)]
fn open_all(folder: &Path) {
    use std::os::unix::fs::PermissionsExt as _;
    let _opened = fs::set_permissions(folder, fs::Permissions::from_mode(0o700));
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            open_all(&entry.path());
        }
    }
}

impl World {
    pub(crate) fn new() -> Result<Self, Box<dyn Error>> {
        let folder = tempfile::tempdir()?;
        fs::create_dir_all(folder.path().join("game"))?;
        Ok(Self {
            around: folder.path().to_owned(),
            own: Some(folder),
        })
    }

    /// Uses the folder of a world that another program made.
    pub(crate) fn of(around: PathBuf) -> Self {
        Self { around, own: None }
    }

    pub(crate) fn around(&self) -> &Path {
        &self.around
    }

    pub(crate) fn path(&self, name: &str) -> PathBuf {
        self.around.join(name)
    }

    pub(crate) fn game(&self) -> PathBuf {
        self.path("game")
    }

    /// Writes a file of the project.
    pub(crate) fn write(&self, name: &str, bytes: impl AsRef<[u8]>) -> std::io::Result<()> {
        let path = self.game().join(name);
        fs::create_dir_all(path.parent().unwrap_or(&path))?;
        fs::write(path, bytes)
    }

    pub(crate) fn folders(&self) -> Folders {
        Folders::inside(&self.path("app"), Build::Release)
    }

    /// The folder with the checkpoints of all projects.
    pub(crate) fn stores_folder(&self) -> std::io::Result<PathBuf> {
        self.folders().data().join("checkpoints").canonicalize()
    }

    pub(crate) fn stores(&self) -> Stores {
        Stores::new(&self.folders())
    }

    pub(crate) fn open(&self) -> Result<Checkpoints, Box<dyn Error>> {
        self.open_at(&self.game())
    }

    pub(crate) fn open_at(&self, game: &Path) -> Result<Checkpoints, Box<dyn Error>> {
        match self.look_for(game)?.found {
            Found::Ready(checkpoints) => Ok(*checkpoints),
            Found::Choose(candidates) => Err(format!("it asks: {candidates:?}").into()),
        }
    }

    pub(crate) fn look_for(&self, game: &Path) -> Result<Opened, Box<dyn Error>> {
        let root = ProjectRoot::open(game)?;
        Ok(self.stores().open(&root, &self.own(), &quiet())?)
    }

    pub(crate) fn choose(
        &self,
        game: &Path,
        choice: Choice<'_>,
    ) -> Result<Checkpoints, StoreError> {
        let root = ProjectRoot::open(game).map_err(|_error| StoreError::ProjectMoved)?;
        self.stores().choose(&root, &self.own(), choice, &quiet())
    }

    pub(crate) fn own(&self) -> OwnFolders {
        OwnFolders::default().with_settings_of_git(vec![self.path("git settings")])
    }

    /// The folder with the checkpoints of the only project.
    pub(crate) fn store(&self) -> Result<PathBuf, Box<dyn Error>> {
        let entries = self.stores_folder()?.read_dir()?.flatten();
        let store = entries.map(|entry| entry.path()).find(|path| path.is_dir());
        Ok(store.ok_or("no store")?)
    }

    pub(crate) fn record(&self) -> Result<Checkpoint, Box<dyn Error>> {
        Ok(self.open()?.record(asked("a test"), &quiet())?.checkpoint)
    }

    pub(crate) fn restore(&self, id: CheckpointId) -> Result<Restored, Box<dyn Error>> {
        Ok(self.open()?.restore(id, SystemTime::now(), &quiet())?)
    }

    pub(crate) fn there(&self) -> Result<BTreeMap<String, There>, Box<dyn Error>> {
        there(&self.game())
    }
}

/// Reads the content of a small file of a store. A test can change it and [`seal`] it again.
pub(crate) fn content(file: &Path) -> Result<serde_json::Value, Box<dyn Error>> {
    let mut text: serde_json::Value = serde_json::from_slice(&fs::read(file)?)?;
    let content = text.get_mut("content").map(serde_json::Value::take);
    content.ok_or_else(|| "no content".into())
}

/// Writes a small file of a store with the hash of its content, as the app does.
pub(crate) fn seal(file: &Path, content: &serde_json::Value) -> Result<(), Box<dyn Error>> {
    let content = content.to_string();
    let mut hash = String::new();
    for byte in Sha256::digest(&content) {
        write!(hash, "{byte:02x}")?;
    }
    let text = format!("{{\"sha256\":\"{hash}\",\"content\":{content}}}");
    Ok(fs::write(file, text)?)
}

/// Reads everything in a folder. The names have `/` on every system.
pub(crate) fn there(folder: &Path) -> Result<BTreeMap<String, There>, Box<dyn Error>> {
    let mut found = BTreeMap::new();
    let mut waiting = vec![folder.to_owned()];
    while let Some(now) = waiting.pop() {
        for entry in now.read_dir()? {
            let path = entry?.path();
            let metadata = path.symlink_metadata()?;
            let name = path
                .strip_prefix(folder)?
                .to_string_lossy()
                .replace('\\', "/");
            let what = if metadata.is_symlink() {
                There::Link(path.read_link()?)
            } else if metadata.is_dir() {
                waiting.push(path);
                There::Folder
            } else {
                There::File(fs::read(&path)?, runs(&metadata))
            };
            found.insert(name, what);
        }
    }
    Ok(found)
}

#[cfg(unix)]
fn runs(metadata: &fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    metadata.permissions().mode() & 0o111 != 0
}

#[cfg(windows)]
fn runs(_metadata: &fs::Metadata) -> bool {
    false
}

#[cfg(unix)]
pub(crate) fn link(to: &Path, at: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(to, at)
}

#[cfg(windows)]
pub(crate) fn link(to: &Path, at: &Path) -> std::io::Result<()> {
    let seen = at.parent().unwrap_or(at).join(to);
    if seen.is_dir() {
        std::os::windows::fs::symlink_dir(to, at)
    } else {
        std::os::windows::fs::symlink_file(to, at)
    }
}

/// Says in one line for each name how two folders differ.
pub(crate) fn differences(
    one: &BTreeMap<String, There>,
    other: &BTreeMap<String, There>,
) -> Vec<String> {
    let short = |there: Option<&There>| match there {
        Some(There::File(bytes, runs)) => {
            let start = bytes.get(..20).unwrap_or(bytes);
            format!(
                "{} bytes {:?} runs: {runs}",
                bytes.len(),
                String::from_utf8_lossy(start)
            )
        }
        other => format!("{other:?}"),
    };
    let names: std::collections::BTreeSet<&String> = one.keys().chain(other.keys()).collect();
    let differ = names
        .into_iter()
        .filter(|name| one.get(*name) != other.get(*name));
    differ
        .map(|name| {
            format!(
                "{name}: {} and {}",
                short(one.get(name)),
                short(other.get(name))
            )
        })
        .collect()
}
