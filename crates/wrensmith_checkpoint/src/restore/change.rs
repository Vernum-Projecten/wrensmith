// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime};

use wrensmith_project::{
    Links, create_private_folder, flush_folder, move_to_free_name, open_real_file, swap,
};

use super::journal::Found;
use super::plan::{Old, Plan, Put, WhyKept};
use super::stage::Stage;
use crate::Work;
use crate::contents::Hash;
use crate::listing::Entry;
use crate::rights::Rights;
use crate::scan::{Stamp, has_real_parents, is_repository};
use crate::work::Step;

/// Where the change of a project stopped.
#[derive(Debug)]
pub(super) struct Halt {
    pub(super) path: PathBuf,
    pub(super) source: io::Error,
}

/// Tells the time while a restore runs, from the moment that its caller gave.
#[derive(Clone, Copy, Debug)]
pub(super) struct Clock {
    now: SystemTime,
    since: Instant,
}

impl Clock {
    pub(super) fn starting(now: SystemTime) -> Self {
        Self {
            now,
            since: Instant::now(),
        }
    }

    pub(super) fn now(self) -> SystemTime {
        let now = self.now.checked_add(self.since.elapsed());
        now.unwrap_or(self.now)
    }
}

/// Changes the project by a plan, and nothing that is not recorded goes away.
///
/// A file that goes is not deleted. It moves to our folder, and we compare it there, where no program
/// finds it any more. When it is not what the checkpoint has, it moves back.
pub(super) struct Change<'a> {
    root: &'a Path,
    plan: &'a Plan,
    stage: &'a Stage,
    clock: Clock,
    kept: BTreeMap<PathBuf, WhyKept>,
    /// The files that moved to our folder.
    moved: Vec<Moved<'a>>,
    /// The folders in which a name changed.
    folders: BTreeSet<PathBuf>,
}

struct Moved<'a> {
    path: &'a Path,
    old: &'a Old,
    at: PathBuf,
}

/// What came of taking a file away.
enum Taken {
    Gone,
    Kept(WhyKept),
}

impl<'a> Change<'a> {
    pub(super) fn new(root: &'a Path, plan: &'a Plan, stage: &'a Stage, clock: Clock) -> Self {
        Self {
            root,
            plan,
            stage,
            clock,
            kept: BTreeMap::new(),
            moved: Vec::new(),
            folders: BTreeSet::new(),
        }
    }

    /// Does it, and returns the paths that stay as they are, beside those that the plan knows.
    pub(super) fn run(mut self, work: &Work<'_>) -> Result<BTreeMap<PathBuf, WhyKept>, Halt> {
        let plan = self.plan;
        let total = plan.remove.len().saturating_add(plan.put.len());
        let total = u64::try_from(total).ok();
        let mut done = 0_u64;
        let mut step = || {
            done = done.saturating_add(1);
            work.tell(Step::Changing, done, total);
        };
        self.open_folders()?;
        for (path, old) in &plan.remove {
            step();
            let taken = self.remove(path, old);
            self.note(path, taken)?;
        }
        for path in plan.remove_folders.iter().rev() {
            if has_real_parents(self.root, path) {
                // It stays when something is in it that no checkpoint has.
                drop(fs::remove_dir(self.root.join(path)));
                self.folders.extend(path.parent().map(PathBuf::from));
            }
        }
        for path in plan.make_folders.keys() {
            // A file that is in the way is reported with what belongs in the folder.
            make_folder(self.root, path).map_err(|source| halt(path, source))?;
            self.folders.extend(path.parent().map(PathBuf::from));
        }
        for (path, put) in &plan.put {
            step();
            if !self.stage.is_ready(path) || self.kept.contains_key(path) {
                continue;
            }
            let taken = self.put(path, put);
            self.note(path, taken)?;
        }
        self.look_again()?;
        self.close_folders()?;
        for folder in &self.folders {
            flush_folder(&self.root.join(folder));
        }
        Ok(self.kept)
    }

    fn note(&mut self, path: &Path, taken: io::Result<Taken>) -> Result<(), Halt> {
        match taken.map_err(|source| halt(path, source))? {
            Taken::Gone => self.folders.extend(path.parent().map(PathBuf::from)),
            Taken::Kept(why) => drop(self.kept.insert(path.to_owned(), why)),
        }
        Ok(())
    }

    /// Takes a file or link away.
    fn remove(&mut self, path: &'a Path, old: &'a Old) -> io::Result<Taken> {
        let full = self.root.join(path);
        match present(self.root, path)? {
            Present::Nothing => return Ok(Taken::Gone),
            Present::BehindALink => return Ok(Taken::Kept(WhyKept::InTheWay)),
            Present::Something(found) if !is_same(&found, &full, old)? => {
                return Ok(Taken::Kept(WhyKept::ChangedMeanwhile));
            }
            Present::Something(_) => {}
        }
        let aside = self.stage.at(path, "-old")?;
        match move_to_free_name(&full, &aside) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Taken::Gone),
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
                return Ok(Taken::Kept(WhyKept::Locked));
            }
            moved => moved?,
        }
        if self.is_moved_whole(path, old, aside.clone())? {
            return Ok(Taken::Gone);
        }
        // Somebody wrote to it in the last moment.
        move_to_free_name(&aside, &full)?;
        Ok(Taken::Kept(WhyKept::ChangedMeanwhile))
    }

    /// Puts a file or link in its place.
    fn put(&mut self, path: &'a Path, put: &'a Put) -> io::Result<Taken> {
        let full = self.root.join(path);
        let ready = self.stage.at(path, "")?;
        let touch = Touch::new(&ready, &put.entry);
        let found = match present(self.root, path)? {
            Present::Nothing => None,
            Present::Something(found) if !found.is_symlink() && !found.is_dir() => Some(found),
            _ => return Ok(Taken::Kept(WhyKept::InTheWay)),
        };
        if let Some(found) = found {
            let Some(old) = &put.replaces else {
                return Ok(Taken::Kept(WhyKept::InTheWay));
            };
            if !is_same(&found, &full, old)? {
                return Ok(Taken::Kept(WhyKept::ChangedMeanwhile));
            }
            match swap(&ready, &full, &self.stage.at(path, "-old")?) {
                Ok(at) => {
                    if !self.is_moved_whole(path, old, at.clone())? {
                        self.move_back(path, put, &at)?;
                        return Ok(Taken::Kept(WhyKept::ChangedMeanwhile));
                    }
                    touch.at(&full, self.clock.now());
                    return Ok(Taken::Gone);
                }
                // Somebody deleted it since we looked, so the place is free.
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error)
                    if error.kind() == io::ErrorKind::PermissionDenied
                        && full.symlink_metadata().is_ok() =>
                {
                    return Ok(Taken::Kept(WhyKept::Locked));
                }
                Err(error) => return Err(error),
            }
        }
        match move_to_free_name(&ready, &full) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                return Ok(Taken::Kept(WhyKept::InTheWay));
            }
            moved => moved?,
        }
        touch.at(&full, self.clock.now());
        Ok(Taken::Gone)
    }

    /// Compares a file in our folder with what the checkpoint has, and remembers it for a last look.
    fn is_moved_whole(&mut self, path: &'a Path, old: &'a Old, at: PathBuf) -> io::Result<bool> {
        if !is_recorded(&at, &old.entry)? {
            return Ok(false);
        }
        self.moved.push(Moved { path, old, at });
        Ok(true)
    }

    /// Gives a file of the user its place back, where one of ours stands by now.
    fn move_back(&self, path: &Path, put: &Put, at: &Path) -> io::Result<()> {
        let full = self.root.join(path);
        let ours = match swap(at, &full, &self.stage.at(path, "-new")?) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return move_to_free_name(at, &full);
            }
            ours => ours?,
        };
        if is_recorded(&ours, &put.entry)? {
            Ok(())
        } else {
            // Somebody wrote to ours as well. The note says how to go on, and nothing is lost.
            Err(io::ErrorKind::AlreadyExists.into())
        }
    }

    /// A program can keep a file open and write to it after it moved. This finds that until the end.
    ///
    /// It reads each file again, because the time of a file that just moved is too fresh to say anything.
    fn look_again(&mut self) -> Result<(), Halt> {
        for moved in std::mem::take(&mut self.moved) {
            let again = || -> io::Result<bool> {
                if is_recorded(&moved.at, &moved.old.entry)? {
                    return Ok(true);
                }
                match self.plan.put.get(moved.path) {
                    Some(put) if put.replaces.is_some() => {
                        self.move_back(moved.path, put, &moved.at)?;
                    }
                    _ => move_to_free_name(&moved.at, &self.root.join(moved.path))?,
                }
                Ok(false)
            };
            if !again().map_err(|source| halt(moved.path, source))? {
                let path = moved.path.to_owned();
                self.kept.insert(path, WhyKept::ChangedMeanwhile);
            }
        }
        Ok(())
    }

    /// Lets us work in the folders whose rights change. Nobody else gets more than now or later.
    fn open_folders(&self) -> Result<(), Halt> {
        for (path, rights) in &self.plan.rights {
            let Some(now) = rights.now else { continue };
            let while_changing = now.while_changing(rights.then.unwrap_or(now));
            self.give(path, while_changing)?;
        }
        Ok(())
    }

    /// Gives every folder its rights, the deepest one first.
    fn close_folders(&self) -> Result<(), Halt> {
        let kept = self.plan.rights.iter();
        let kept = kept.map(|(path, rights)| (path, rights.then.or(rights.now)));
        let made = self.plan.make_folders.iter();
        let made = made.map(|(path, rights)| (path, *rights));
        let all: BTreeMap<_, _> = kept.chain(made).collect();
        for (path, rights) in all.into_iter().rev() {
            if let Some(rights) = rights {
                self.give(path, rights)?;
            }
        }
        Ok(())
    }

    /// Gives a folder its rights when it is one, and still there.
    fn give(&self, path: &Path, rights: Rights) -> Result<(), Halt> {
        let full = self.root.join(path);
        let is_folder = has_real_parents(self.root, path)
            && full.symlink_metadata().is_ok_and(|found| found.is_dir());
        if !is_folder {
            return Ok(());
        }
        rights
            .give_folder(&full)
            .map_err(|source| halt(path, source))
    }
}

fn halt(path: &Path, source: io::Error) -> Halt {
    Halt {
        path: path.to_owned(),
        source,
    }
}

/// Gives a file of the user in our folder a place in the project again, and says which one.
///
/// It never replaces anything, because nobody knows whether what stands there is recorded. When its own
/// place is taken, it gets a free name in the same folder, or in one above when that folder is no
/// folder any more or belongs to another repository.
pub(super) fn give_back(root: &Path, found: &Found) -> io::Result<PathBuf> {
    let folder = found.path.parent().unwrap_or(Path::new(""));
    let mut failed = io::Error::from(io::ErrorKind::NotFound);
    if can_take(root, folder) {
        let made = create_private_folder(&root.join(folder));
        match made.and_then(|()| move_to_free_name(&found.at, &root.join(&found.path))) {
            Ok(()) => return Ok(found.path.clone()),
            Err(error) => failed = error,
        }
    }
    let there = folder.ancestors().filter(|above| can_take(root, above));
    for above in there.filter(|above| root.join(above).is_dir()) {
        for number in 1..=MOST_NAMES {
            let path = above.join(numbered(&found.path, number));
            match move_to_free_name(&found.at, &root.join(&path)) {
                Ok(()) => return Ok(path),
                Err(error) => failed = error,
            }
            if failed.kind() != io::ErrorKind::AlreadyExists {
                break;
            }
        }
    }
    Err(failed)
}

/// Says whether a file of ours may stand in a folder. One that does not exist yet can be made.
fn can_take(root: &Path, folder: &Path) -> bool {
    let within = folder.ancestors();
    let mut within = within.take_while(|above| !above.as_os_str().is_empty());
    within.all(|above| {
        let full = root.join(above);
        match full.symlink_metadata() {
            Ok(there) => there.is_dir() && !is_repository(&full),
            Err(error) => is_nothing(&error),
        }
    })
}

/// Puts a number before the end of a name, so that the file still opens in the same program.
fn numbered(path: &Path, number: u32) -> OsString {
    let mut name = path.file_stem().unwrap_or_default().to_owned();
    name.push(format!(" {number}"));
    if let Some(end) = path.extension() {
        name.push(".");
        name.push(end);
    }
    name
}

/// So many names are tried for a file whose place is taken.
const MOST_NAMES: u32 = 1_000;

/// Says whether a file is what was recorded, and reads it only when the system says that it changed.
fn is_same(found: &fs::Metadata, full: &Path, old: &Old) -> io::Result<bool> {
    let is_untouched = !found.is_symlink() && old.stamp == Some(Stamp::of(found));
    Ok(is_untouched || is_recorded(full, &old.entry)?)
}

/// Reads a file or link, and says whether it is what a checkpoint has.
pub(super) fn is_recorded(at: &Path, entry: &Entry) -> io::Result<bool> {
    let found = at.symlink_metadata()?;
    match entry {
        Entry::File { hash, size, .. } => {
            if found.is_symlink() || found.is_dir() || found.len() != *size {
                return Ok(false);
            }
            let Ok(file) = open_real_file(at, Links::Refuse) else {
                return Ok(false);
            };
            let read = Hash::reading(file, || true)?;
            Ok(read.is_some_and(|(read, _)| read == *hash))
        }
        Entry::Link { target, .. } => Ok(found.is_symlink()
            && at
                .read_link()
                .is_ok_and(|now| target.name().is_some_and(|then| now.as_os_str() == then))),
        Entry::Folder { .. } => Ok(false),
    }
}

/// Sets the time of a file when it has its place. Cargo compares it with the moment of its last build,
/// so a build in the seconds before must not look newer than the file.
struct Touch {
    /// The file itself, so that nobody can put another one in its place.
    #[cfg(unix)]
    file: Option<File>,
    #[cfg(windows)]
    rights: Option<Rights>,
}

impl Touch {
    #[cfg(unix)]
    fn new(ready: &Path, _entry: &Entry) -> Self {
        Self {
            file: open_real_file(ready, Links::Refuse).ok(),
        }
    }

    /// Windows replaces no file that is open, so it is opened again at its place.
    #[cfg(windows)]
    fn new(_ready: &Path, entry: &Entry) -> Self {
        Self {
            rights: match entry {
                Entry::File { rights, .. } => *rights,
                _ => None,
            },
        }
    }

    // NOTE: our own design; a wrong time costs a build at most, so it stops no restore.
    #[cfg(unix)]
    fn at(self, _full: &Path, now: SystemTime) {
        if self
            .file
            .is_some_and(|file| file.set_modified(now).is_err())
        {
            tracing::warn!("a restored file keeps an older time");
        }
    }

    #[cfg(windows)]
    fn at(self, full: &Path, now: SystemTime) {
        let Some(rights) = self.rights else { return };
        let set = fs::OpenOptions::new()
            .write(true)
            .open(full)
            .and_then(|file: File| file.set_modified(now))
            .and_then(|()| rights.give(full));
        if set.is_err() {
            tracing::warn!("a restored file keeps an older time");
        }
    }
}

enum Present {
    Nothing,
    Something(fs::Metadata),
    /// A folder above it is a link now, or a file, so this would change something elsewhere.
    BehindALink,
}

fn present(root: &Path, path: &Path) -> io::Result<Present> {
    for above in path.ancestors().skip(1) {
        if above.as_os_str().is_empty() {
            break;
        }
        match root.join(above).symlink_metadata() {
            Ok(found) if !found.is_dir() => return Ok(Present::BehindALink),
            Ok(_) => {}
            Err(error) if is_nothing(&error) => {}
            Err(error) => return Err(error),
        }
    }
    match root.join(path).symlink_metadata() {
        Ok(found) => Ok(Present::Something(found)),
        Err(error) if is_nothing(&error) => Ok(Present::Nothing),
        Err(error) => Err(error),
    }
}

fn is_nothing(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
    )
}

/// Makes a folder, also when the disk has one whose name differs in upper and lower case.
fn make_folder(root: &Path, path: &Path) -> io::Result<()> {
    let full = root.join(path);
    match present(root, path)? {
        Present::BehindALink => Ok(()),
        Present::Nothing => create_private_folder(&full),
        Present::Something(found) if !found.is_dir() => Ok(()),
        Present::Something(_) => {
            let (Some(folder), Some(name)) = (full.parent(), full.file_name()) else {
                return Ok(());
            };
            let mut names = Vec::new();
            for entry in folder.read_dir()? {
                names.push(entry?.file_name());
            }
            if names.iter().any(|found| found == name) {
                return Ok(());
            }
            // The disk takes both names for one folder, so only one other name can be it.
            let wanted = name.to_string_lossy().to_lowercase();
            let other = names
                .iter()
                .find(|found| found.to_string_lossy().to_lowercase() == wanted);
            other.map_or(Ok(()), |other| fs::rename(folder.join(other), &full))
        }
    }
}

/// Finds the files that another program holds open, so that Windows would refuse to replace them.
#[cfg(windows)]
pub(super) fn in_use(root: &Path, plan: &Plan) -> Vec<PathBuf> {
    use std::os::windows::fs::OpenOptionsExt as _;
    // NOTE: Microsoft, File Access Rights Constants; the right to delete, which renaming asks for.
    const DELETE: u32 = 0x0001_0000;
    // NOTE: Microsoft, System Error Codes; a sharing violation and a lock violation.
    const HELD: [i32; 2] = [32, 33];
    let replaced = plan.put.iter().filter(|(_, put)| put.replaces.is_some());
    let files = replaced.map(|(path, _)| path);
    let removed = plan.remove.iter().filter(|(_, old)| old.stamp.is_some());
    let files = files.chain(removed.map(|(path, _)| path));
    let is_held = |path: &&PathBuf| {
        let opened = fs::OpenOptions::new()
            .access_mode(DELETE)
            .open(root.join(path));
        opened.is_err_and(|error| {
            error
                .raw_os_error()
                .is_some_and(|code| HELD.contains(&code))
        })
    };
    files.filter(is_held).cloned().collect()
}

/// The other systems replace a file that is open, and the program keeps the old one.
#[cfg(unix)]
pub(super) fn in_use(_root: &Path, _plan: &Plan) -> Vec<PathBuf> {
    Vec::new()
}
