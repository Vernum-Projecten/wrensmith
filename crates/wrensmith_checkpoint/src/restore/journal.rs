// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use wrensmith_project::trust::Marks;
use wrensmith_project::{Links, ProjectRoot, open_real_file};

use super::stage::same_disk;
use crate::contents::Hash;
use crate::listing::Entry;
use crate::scan::{RESTORING, has_real_parents, is_cache};
use crate::store::{read_json, write_json};
use crate::work::Step;
use crate::written::Written;
use crate::{CheckpointId, GivenBack, StoreError, Work};

/// The file with the restores that wait for a disk.
const WAITING: &str = "waiting.json";

/// The note about a restore that is going on. It stands in the store, so it survives a crash.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct Journal {
    /// The folder of the project in which it began. An older note does not say it.
    #[serde(default)]
    project: Option<Written>,
    /// The project as it was before the first try.
    pub(super) before: CheckpointId,
    /// Where it goes.
    pub(super) to: CheckpointId,
    /// Each time that somebody tried, because our folders of the earlier ones stay until the end.
    tries: Vec<Try>,
    /// Whether a file of the project can have changed already.
    pub(super) changes: bool,
    /// What got a place in the project again. The last try tells it all, because an earlier one can have
    /// stopped before anybody heard of it.
    #[serde(default)]
    given: Vec<Given>,
}

/// A text that stands in the project again.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct Given {
    file: Vec<Written>,
    now: Vec<Written>,
    /// Its content, to find it again when a folder above it gets another name.
    #[serde(default)]
    hash: Option<Hash>,
    /// The first checkpoint that has it under that name.
    checkpoint: Option<CheckpointId>,
}

impl Given {
    /// Says whether it stands at a path. For a link only the name counts.
    fn is_at(&self, full: &Path) -> bool {
        let Some(hash) = self.hash else {
            return full.symlink_metadata().is_ok();
        };
        let read =
            open_real_file(full, Links::Refuse).and_then(|file| Hash::reading(file, || true));
        matches!(read, Ok(Some((now, _))) if now == hash)
    }
}

/// What one try uses in the project.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct Try {
    /// Where this one goes.
    to: CheckpointId,
    /// Our folders in the project, one for each disk.
    folders: Vec<OurFolder>,
    /// Which file of the project the numbers in those folders stand for.
    places: Vec<Vec<Written>>,
}

/// A folder of ours in the project.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct OurFolder {
    path: Vec<Written>,
    /// The other disk that it lies on, which somebody can take away.
    disk: Option<Disk>,
    /// Whether this program saw everything in it. Only then it may go. A disk can come back at any
    /// moment, so a folder that is there now can be one that nobody looked into.
    #[serde(skip)]
    is_known: bool,
    /// Whether everything in it has a place again, and only its end is missing. The note says so before it
    /// goes, so that nobody waits for it after a crash.
    #[serde(default)]
    is_done: bool,
}

/// A disk that is connected at a folder of the project.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct Disk {
    at: Vec<Written>,
    /// What tells its top folder apart from any other one that stands there, when the disk keeps that.
    mark: Option<String>,
}

impl OurFolder {
    fn new(root: &Path, path: &Path, disk: Option<&Path>) -> Self {
        Self {
            path: written(path),
            disk: disk.map(|at| Disk {
                at: written(at),
                mark: mark(root, at),
            }),
            // It is new, so it holds only what this program puts there.
            is_known: true,
            is_done: false,
        }
    }

    /// Returns it at the place where it stands now, because a folder above it got another name.
    fn moved(&self, root: &Path, path: &Path) -> Self {
        let disk = self.disk.as_ref().and(path.parent());
        let disk = disk.map(|folder| same_disk(root, folder));
        // It can lie on the disk of the project by now.
        let disk = disk.filter(|at| !at.as_os_str().is_empty());
        Self {
            is_known: false,
            ..Self::new(root, path, disk.as_deref())
        }
    }

    /// Says whether it has to stay until somebody can look into it.
    ///
    /// One that is not in its place is never taken for deleted. It can be on a disk that is away, or in a
    /// folder that somebody moved out of the project for a time.
    fn has_to_wait(&self, root: &Path) -> bool {
        !self.is_known || self.disk(root) == DiskNow::Away
    }

    /// Looks for the disk that it lies on.
    fn disk(&self, root: &Path) -> DiskNow {
        let Some(disk) = &self.disk else {
            return DiskNow::There;
        };
        match (&disk.mark, read(&disk.at)) {
            (None, _) => DiskNow::Unknown,
            (mark, Some(at)) if self::mark(root, &at) == *mark => DiskNow::There,
            _ => DiskNow::Away,
        }
    }
}

/// Whether a disk is connected now.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum DiskNow {
    There,
    Away,
    /// Its mark says too little, so another disk can stand in its place.
    Unknown,
}

/// Returns what tells the disk at a folder apart from any other one.
fn mark(root: &Path, folder: &Path) -> Option<String> {
    let folder = ProjectRoot::open(root.join(folder)).ok()?;
    let marks = Marks::of(&folder);
    marks.folder.filter(|_| marks.is_sure)
}

/// Something in one of our folders after a crash.
#[derive(Debug)]
pub(super) struct Found {
    /// Where it stands now.
    pub(super) at: PathBuf,
    /// Its place in the project.
    pub(super) path: PathBuf,
    /// Where the restore went that left it.
    pub(super) to: CheckpointId,
}

impl Journal {
    pub(super) fn new(root: &Path, before: CheckpointId, to: CheckpointId) -> Self {
        Self {
            project: Some(root.as_os_str().into()),
            before,
            to,
            tries: Vec::new(),
            changes: false,
            given: Vec::new(),
        }
    }

    /// Returns the folder in which it began, when that is not the one of the project now.
    pub(super) fn began_in(&self, root: &Path) -> Option<PathBuf> {
        let folder = self.project.as_ref()?.name().map(PathBuf::from)?;
        (folder != root).then_some(folder)
    }

    /// Notes where a text stands again.
    pub(super) fn give(&mut self, root: &Path, file: &Path, now: &Path) {
        // NOTE: our own design; without the content only the name finds it again.
        let read = open_real_file(&root.join(now), Links::Refuse).ok();
        let read = read.and_then(|file| Hash::reading(file, || true).ok()?);
        self.given.push(Given {
            file: written(file),
            now: written(now),
            hash: read.map(|(hash, _)| hash),
            checkpoint: None,
        });
    }

    /// Notes which checkpoint has the texts that stand again. Says whether that is news.
    pub(super) fn has_given(&mut self, id: CheckpointId, has: &BTreeMap<PathBuf, Entry>) -> bool {
        self.has_given_whole(id, has, |_| true)
    }

    /// Does [`Self::has_given`] with the contents that the store still has.
    fn has_given_whole(
        &mut self,
        id: CheckpointId,
        has: &BTreeMap<PathBuf, Entry>,
        is_whole: impl Fn(Hash) -> bool,
    ) -> bool {
        let mut is_news = false;
        // Somebody can change a file later, so the first checkpoint that has it counts.
        for one in self.given.iter_mut().filter(|one| one.checkpoint.is_none()) {
            let is_it = |entry: &Entry| match (entry, one.hash) {
                (Entry::File { hash, .. }, Some(given)) => given == *hash && is_whole(given),
                // Without the content only the name tells it.
                (Entry::File { .. } | Entry::Link { .. }, None) => true,
                (Entry::Link { .. } | Entry::Folder { .. }, _) => false,
            };
            let now = read(&one.now);
            let is_there = now.is_some_and(|now| has.get(&now).is_some_and(is_it));
            let is_moved = !is_there && one.hash.is_some();
            let moved = has.iter().find(|(_, entry)| is_moved && is_it(entry));
            if let Some((now, _)) = moved {
                one.now = written(now);
            }
            if is_there || moved.is_some() {
                one.checkpoint = Some(id);
                is_news = true;
            }
        }
        is_news
    }

    /// Asks the store again which checkpoint has each text. Somebody can have made one since the crash, and
    /// the disk can have damaged another one.
    pub(super) fn ask_again(
        &mut self,
        checkpoints: impl Iterator<Item = (CheckpointId, BTreeMap<PathBuf, Entry>)>,
        is_whole: impl Fn(Hash) -> bool,
    ) {
        for one in &mut self.given {
            one.checkpoint = None;
        }
        for (id, has) in checkpoints {
            self.has_given_whole(id, &has, &is_whole);
            if self.given.iter().all(|one| one.checkpoint.is_some()) {
                return;
            }
        }
    }

    /// Says whether a text stands in the project again, so that somebody has to hear of it.
    pub(super) const fn gave_back(&self) -> bool {
        !self.given.is_empty()
    }

    /// Lists what stands in the project again since the first try.
    pub(super) fn given(&self, root: &Path) -> Vec<GivenBack> {
        let given = self.given.iter().filter_map(|one| {
            let now = read(&one.now)?;
            Some(GivenBack {
                is_there: one.is_at(&root.join(&now)),
                file: read(&one.file)?.into(),
                now: now.into(),
                checkpoint: one.checkpoint,
            })
        });
        given.collect()
    }

    /// Writes down what the next try uses.
    ///
    /// A folder comes with the place of its disk when that is another one.
    pub(super) fn begin<'a>(
        &mut self,
        root: &Path,
        to: CheckpointId,
        folders: impl Iterator<Item = (&'a Path, Option<&'a Path>)>,
        places: &[PathBuf],
    ) {
        let folders = folders.map(|(path, disk)| OurFolder::new(root, path, disk));
        self.tries.push(Try {
            to,
            folders: folders.collect(),
            places: places.iter().map(|path| written(path)).collect(),
        });
    }

    /// Forgets the last try, whose folders have nothing of the user.
    pub(super) fn forget_last(&mut self) {
        self.tries.pop();
    }

    /// Takes out the folders that have to wait, with what stands for them.
    fn take_out_waiting(&mut self, root: &Path) -> Self {
        let mut taken = self.clone();
        for (one, left) in taken.tries.iter_mut().zip(&mut self.tries) {
            // A disk can come back in between, so each folder is asked once.
            let folders = std::mem::take(&mut left.folders).into_iter();
            (one.folders, left.folders) = folders.partition(|folder| folder.has_to_wait(root));
        }
        taken.tries.retain(|one| !one.folders.is_empty());
        // This restore tells what it gave back itself.
        taken.given.clear();
        taken
    }

    /// Says what somebody has to bring back before we can look into our folders.
    fn missing(&self, root: &Path) -> Missing {
        let mut missing = Missing::default();
        for folder in self.tries.iter().flat_map(|one| &one.folders) {
            // A disk can be back by now, and was away when we looked.
            let was_away =
                folder.disk(root) != DiskNow::There || ours(root, &folder.path).is_some();
            match folder.disk.as_ref().filter(|_| was_away) {
                Some(disk) => missing.disks.extend(read(&disk.at)),
                None => missing.folders.extend(read(&folder.path)),
            }
        }
        missing
    }

    /// Lists the folders of ours that a restore still looks for.
    pub(super) fn waits_for(&self) -> impl Iterator<Item = PathBuf> {
        let folders = self.tries.iter().flat_map(|one| &one.folders);
        let waits = folders.filter(|folder| !folder.is_done);
        waits.filter_map(|folder| read(&folder.path))
    }

    /// Says whether a file of the project can have changed already.
    pub(crate) const fn has_changes(&self) -> bool {
        self.changes
    }

    pub(crate) fn open(store: &Path) -> Result<Option<Self>, StoreError> {
        read_json(&place(store)).map_err(note)
    }

    pub(super) fn save(&self, store: &Path) -> Result<(), StoreError> {
        write_json(&place(store), self)
    }

    /// Lists the checkpoints that an unfinished restore needs, or one that waits for a disk.
    pub(crate) fn needed(store: &Path) -> Result<Vec<CheckpointId>, StoreError> {
        let journals = Self::open(store)?.into_iter().chain(Self::waiting(store)?);
        Ok(journals
            .flat_map(|journal| {
                let given = journal.given.into_iter();
                let given = given.filter_map(|one| one.checkpoint);
                [journal.before, journal.to].into_iter().chain(given)
            })
            .collect())
    }

    /// Lists the restores that ended before we could look into one of our folders on another disk.
    pub(super) fn waiting(store: &Path) -> Result<Vec<Self>, StoreError> {
        let waiting = read_json(&store.join(WAITING)).map_err(note)?;
        Ok(waiting.unwrap_or_default())
    }

    /// Forgets the folders that the user gives up. Those that nobody asked about go on waiting.
    pub(super) fn stop_waiting(store: &Path, given_up: &BTreeSet<&Path>) -> Result<(), StoreError> {
        let mut waiting = Self::waiting(store)?;
        for one in waiting.iter_mut().flat_map(|journal| &mut journal.tries) {
            one.folders.retain(|folder| {
                !read(&folder.path).is_some_and(|path| given_up.contains(path.as_path()))
            });
        }
        Self::keep_rest(waiting, store)
    }

    /// Writes down what still waits, without the folders that nobody waits for.
    fn keep_rest(mut waiting: Vec<Self>, store: &Path) -> Result<(), StoreError> {
        for journal in &mut waiting {
            for one in &mut journal.tries {
                one.folders.retain(|folder| !folder.is_done);
            }
            journal.tries.retain(|one| !one.folders.is_empty());
        }
        waiting.retain(|journal| !journal.tries.is_empty());
        if waiting.is_empty() {
            return remove(&store.join(WAITING));
        }
        write_json(&store.join(WAITING), &waiting)
    }

    /// Writes them down again as they are, with what they gave back.
    pub(super) fn keep_waiting(waiting: &[Self], store: &Path) -> Result<(), StoreError> {
        write_json(&store.join(WAITING), &waiting)
    }

    /// Cleans up the folders that we looked into, and keeps the rest waiting.
    ///
    /// The note says first which ones only have to go. After a crash nobody waits for those any more, and
    /// this removes what is left of them.
    pub(super) fn wait_on(
        mut waiting: Vec<Self>,
        store: &Path,
        root: &Path,
    ) -> Result<(), StoreError> {
        for journal in &mut waiting {
            for folder in journal.tries.iter_mut().flat_map(|one| &mut one.folders) {
                folder.is_done |= !folder.has_to_wait(root);
            }
        }
        Self::keep_waiting(&waiting, store)?;
        for journal in &mut waiting {
            journal.remove_folders(root, |folder| folder.is_done);
            // This time tells it.
            journal.given.clear();
        }
        Self::keep_rest(waiting, store)
    }

    /// Lists the notes of a store that are damaged.
    pub(super) fn damaged(store: &Path) -> Result<Vec<PathBuf>, StoreError> {
        let answers = [Self::open(store).err(), Self::waiting(store).err()];
        let mut damaged = Vec::new();
        for error in answers.into_iter().flatten() {
            match error {
                StoreError::DamagedNote(path) => damaged.push(path),
                error => return Err(error),
            }
        }
        Ok(damaged)
    }

    /// Lists the names of our folders that the notes of a store know, as far as they can be read.
    pub(super) fn known_folders(store: &Path) -> BTreeSet<OsString> {
        let open = Self::open(store).ok().flatten().into_iter();
        let waiting = Self::waiting(store).unwrap_or_default();
        let tries = open.chain(waiting).flat_map(|journal| journal.tries);
        let folders = tries.flat_map(|one| one.folders);
        folders
            .filter_map(|folder| Some(read(&folder.path)?.file_name()?.to_owned()))
            .collect()
    }

    /// Lists the paths of the project that the restore was about.
    pub(super) fn places(&self) -> Vec<PathBuf> {
        let places = self.tries.iter().flat_map(|one| &one.places);
        places.filter_map(|path| read(path)).collect()
    }

    /// Lists the names of our folders that are not in their place any more.
    pub(super) fn lost(&self, root: &Path) -> BTreeSet<OsString> {
        let folders = self.tries.iter().flat_map(|one| &one.folders);
        let missing =
            folders.filter(|folder| !folder.is_done && ours(root, &folder.path).is_none());
        missing
            .filter_map(|folder| Some(read(&folder.path)?.file_name()?.to_owned()))
            .collect()
    }

    /// Takes over where our folders stand now.
    ///
    /// Somebody can give a folder above it another name, or connect its disk elsewhere. The name of each
    /// one is its own, so nothing else has it.
    pub(super) fn take_moved(&mut self, root: &Path, found: &Places) {
        let missing = self.lost(root);
        for one in &mut self.tries {
            for folder in std::mem::take(&mut one.folders) {
                let name = read(&folder.path).and_then(|path| Some(path.file_name()?.to_owned()));
                let Some(name) = name.filter(|name| missing.contains(name)) else {
                    one.folders.push(folder);
                    continue;
                };
                if let Some(places) = found.get(&name) {
                    // Somebody can have copied it too, and then each one counts.
                    let moved = places.iter().map(|path| folder.moved(root, path));
                    one.folders.extend(moved);
                } else {
                    one.folders.push(folder);
                }
            }
        }
    }

    /// Lists what stands in our folders. That can be a file of the user that just made room.
    pub(super) fn left_behind(&mut self, root: &Path) -> Vec<Found> {
        let mut all = Vec::new();
        for one in &mut self.tries {
            for folder in &mut one.folders {
                if folder.is_done {
                    continue;
                }
                let names = ours(root, &folder.path).map(|full| names_in(&full));
                // One that we cannot read as a whole stays.
                let Some(Ok(names)) = names else { continue };
                folder.is_known = true;
                all.extend(names.into_iter().filter_map(|at| {
                    let name = at.file_name()?.to_str()?;
                    let place = one.places.get(number_of(name)?)?;
                    Some(Found {
                        path: read(place)?,
                        at,
                        to: one.to,
                    })
                }));
            }
        }
        all
    }

    /// Removes our folders in the project, and in them only what we put there.
    ///
    /// Somebody can have put a file of their own in one, and then it stays with its folder.
    fn remove_folders(&self, root: &Path, is_over: impl Fn(&OurFolder) -> bool) {
        for one in &self.tries {
            for folder in one.folders.iter().filter(|folder| is_over(folder)) {
                let Some(full) = ours(root, &folder.path) else {
                    continue;
                };
                for at in names_in(&full).into_iter().flatten() {
                    let name = at.file_name().and_then(OsStr::to_str);
                    if name.is_some_and(|name| is_ours(name, one.places.len())) {
                        // Windows removes a link to a folder only as a folder.
                        drop(fs::remove_file(&at).or_else(|_| fs::remove_dir(&at)));
                    }
                }
                // NOTE: our own design; what stays takes room, is never recorded and does no harm.
                if fs::remove_dir(&full).is_err() {
                    tracing::warn!("the folder of a restore stays in the project");
                }
            }
        }
    }

    /// Ends a restore that is whole, and says what it could not look into.
    ///
    /// A folder that we did not look into can hold a file of the user, so it stays and waits, whether its
    /// disk is there or not. That is written down first, so a crash forgets no folder.
    pub(super) fn close(&mut self, store: &Path, root: &Path) -> Result<Missing, StoreError> {
        let unknown = self.take_out_waiting(root);
        if !unknown.tries.is_empty() {
            let mut waiting = Self::waiting(store)?;
            // It is there already when the last time stopped just after this.
            if !waiting.contains(&unknown) {
                waiting.push(unknown.clone());
                write_json(&store.join(WAITING), &waiting)?;
            }
        }
        if self.changes {
            self.changes = false;
            self.save(store)?;
        }
        self.clean_up(store, root)?;
        Ok(unknown.missing(root))
    }

    /// Takes away what a restore left that changed nothing, or that is whole.
    ///
    /// The note goes last, so a crash leaves no folder that nobody knows. Nothing of the user is in them.
    pub(super) fn clean_up(&mut self, store: &Path, root: &Path) -> Result<(), StoreError> {
        for folder in self.tries.iter_mut().flat_map(|one| &mut one.folders) {
            folder.is_known = true;
        }
        self.remove_folders(root, |folder| folder.is_known);
        remove(&place(store))
    }
}

/// What a restore could not look into.
#[derive(Debug, Default)]
pub(super) struct Missing {
    /// Where the disks belong that are not connected.
    pub(super) disks: BTreeSet<PathBuf>,
    /// Folders of ours that are nowhere in the project.
    pub(super) folders: BTreeSet<PathBuf>,
}

/// Where folders of ours stand now. Somebody can have copied one, and then it has two places.
pub(super) type Places = BTreeMap<OsString, BTreeSet<PathBuf>>;

/// Finds the folders with these names in a project, and follows no link.
///
/// It looks into no cache, such as the `target` of Cargo, because nothing there is ever recorded.
pub(super) fn search(
    root: &Path,
    wanted: &BTreeSet<OsString>,
    work: &Work<'_>,
) -> Result<Places, StoreError> {
    if wanted.is_empty() {
        return Ok(Places::new());
    }
    // One that is closed is no reason to stop. What is in it waits for the next time.
    Ok(search_by(root, &|name| wanted.contains(name), work)?.0)
}

/// Finds every folder of ours in a project, also those that no note knows. The second list has the folders
/// that nobody could look into.
pub(super) fn search_all(
    root: &Path,
    work: &Work<'_>,
) -> Result<(Places, Vec<PathBuf>), StoreError> {
    let is_ours = |name: &OsStr| {
        name.to_str()
            .is_some_and(|name| name.starts_with(RESTORING))
    };
    search_by(root, &is_ours, work)
}

fn search_by(
    root: &Path,
    is_wanted: &dyn Fn(&OsStr) -> bool,
    work: &Work<'_>,
) -> Result<(Places, Vec<PathBuf>), StoreError> {
    let (mut found, mut closed) = (Places::new(), Vec::new());
    let mut looked = 0_u64;
    let mut waiting = vec![PathBuf::new()];
    while let Some(folder) = waiting.pop() {
        work.check()?;
        work.tell(Step::Looking, looked, None);
        looked = looked.saturating_add(1);
        if is_cache(&root.join(&folder)) {
            continue;
        }
        let entries = match root.join(&folder).read_dir() {
            Ok(entries) => entries,
            // Somebody deleted it since we saw its name.
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(_) => {
                closed.push(folder);
                continue;
            }
        };
        for entry in entries.flatten() {
            if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                continue;
            }
            let name = entry.file_name();
            let path = folder.join(&name);
            if is_wanted(&name) {
                found.entry(name).or_default().insert(path);
            } else {
                waiting.push(path);
            }
        }
    }
    Ok((found, closed))
}

/// Reads the number of a path of the project from a name in one of our folders, such as `7-old`.
///
/// A disk that moves nothing in one step leaves names such as `7 1` in a crash.
pub(super) fn number_of(name: &str) -> Option<usize> {
    let name = match name.split_once(' ') {
        Some((name, more)) if is_number(more) => name,
        Some(_) => return None,
        None => name,
    };
    let mut ends = ["-old", "-new"].iter();
    let number = ends.find_map(|end| name.strip_suffix(end)).unwrap_or(name);
    is_number(number).then(|| number.parse().ok()).flatten()
}

fn is_number(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|sign| sign.is_ascii_digit())
}

/// Says whether we gave something in our folder its name, when the folder is for so many paths.
pub(super) fn is_ours(name: &str, places: usize) -> bool {
    // macOS keeps attributes in a file beside the first one, on a disk that has no place for them.
    let name = name.strip_prefix("._").unwrap_or(name);
    let probe = name.strip_prefix("probe").map(str::trim_start);
    name == ".gitignore"
        || probe.is_some_and(|more| more.is_empty() || is_number(more))
        || number_of(name).is_some_and(|number| number < places)
}

pub(super) fn names_in(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let names = folder.read_dir()?;
    names.map(|entry| entry.map(|entry| entry.path())).collect()
}

fn remove(path: &Path) -> Result<(), StoreError> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(StoreError::at(path, error)),
        _ => Ok(()),
    }
}

/// Returns a folder of ours that is there, and nothing else.
fn ours(root: &Path, path: &[Written]) -> Option<PathBuf> {
    let path = read(path)?;
    let has_our_name = path.file_name()?.to_str()?.starts_with(RESTORING);
    let full = root.join(&path);
    let is_real =
        has_real_parents(root, &path) && full.symlink_metadata().is_ok_and(|found| found.is_dir());
    (has_our_name && is_real).then_some(full)
}

fn written(path: &Path) -> Vec<Written> {
    path.iter().map(Written::from).collect()
}

/// Reads a path back, and refuses one that leaves the project.
fn read(path: &[Written]) -> Option<PathBuf> {
    let path: PathBuf = path.iter().map(Written::name).collect::<Option<_>>()?;
    let is_inside = path
        .components()
        .all(|part| matches!(part, Component::Normal(_)));
    is_inside.then_some(path)
}

/// Says that it is a note that is damaged, because there is a way out of that.
fn note(error: StoreError) -> StoreError {
    match error {
        StoreError::Damaged(path) => StoreError::DamagedNote(path),
        error => error,
    }
}

fn place(store: &Path) -> PathBuf {
    store.join("restoring.json")
}

#[cfg(test)]
mod tests {
    use super::{is_ours, number_of};

    #[test]
    fn only_a_name_that_we_gave_is_ours() {
        for (name, number, expected) in [
            ("0", Some(0), true),
            ("1-old", Some(1), true),
            ("1-new", Some(1), true),
            // A disk that moves nothing in one step leaves these.
            ("0 1", Some(0), true),
            ("1-old 12", Some(1), true),
            ("probe", None, true),
            ("probe 1", None, true),
            (".gitignore", None, true),
            ("._0", None, true),
            // There are two paths, and no third one.
            ("2", Some(2), false),
            ("notes.txt", None, false),
            ("0.txt", None, false),
            ("0-copy", None, false),
            ("0 copy", None, false),
            ("1 ", None, false),
            ("-old", None, false),
            ("probes", None, false),
            ("", None, false),
        ] {
            assert_eq!(number_of(name), number, "{name}");
            assert_eq!(is_ours(name, 2), expected, "{name}");
        }
    }
}
