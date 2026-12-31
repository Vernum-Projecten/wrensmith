// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime};

use wrensmith_project::{
    Links, Stamp, Swapped, create_private_folder, flush_folder, move_to_free_place, open_real_file,
    swap,
};

use super::give_back::give_back;
use super::plan::{Old, Plan, Put, WhyKept};
use super::stage::Stage;
use crate::Work;
use crate::contents::Hash;
use crate::listing::Entry;
use crate::rights::Rights;
use crate::scan::has_real_parents;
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
    moves: Moves,
}

struct Moved<'a> {
    path: &'a Path,
    old: &'a Old,
    at: PathBuf,
}

/// How files move. A test has its own, because few disks let an editor save in the same moment.
#[derive(Clone, Copy)]
struct Moves {
    to_free_place: fn(&Path, &Path) -> io::Result<Option<PathBuf>>,
    swap: fn(&Path, &Path, &Path) -> Swapped,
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
            moves: Moves {
                to_free_place: move_to_free_place,
                swap,
            },
        }
    }

    /// Does it, and leaves the folders open for a last look into ours. [`Change::end`] closes them.
    pub(super) fn run(&mut self, work: &Work<'_>) -> Result<(), Halt> {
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
        self.look_again()
    }

    /// Gives every folder its rights, and returns the paths that stay as they are, beside those that the plan
    /// knows.
    pub(super) fn end(self) -> Result<BTreeMap<PathBuf, WhyKept>, Halt> {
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
        match self.move_noting(path, &full, &aside) {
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
        self.move_noting(path, &aside, &full)?;
        Ok(Taken::Kept(WhyKept::ChangedMeanwhile))
    }

    /// Moves a file, and tells what an editor saved in the same moment.
    fn move_noting(&mut self, path: &Path, from: &Path, to: &Path) -> io::Result<()> {
        let earlier = (self.moves.to_free_place)(from, to)?;
        self.note_beside(path, earlier)
    }

    fn swap_noting(
        &mut self,
        path: &Path,
        new: &Path,
        target: &Path,
        aside: &Path,
    ) -> io::Result<PathBuf> {
        let Swapped { old, beside } = (self.moves.swap)(new, target, aside);
        self.note_beside(path, beside)?;
        old
    }

    /// Tells about earlier versions that an editor saved while the file moved, beside the last one. One in
    /// our folder gets a place in the project first, because our folder goes in the end.
    fn note_beside(
        &mut self,
        path: &Path,
        earlier: impl IntoIterator<Item = PathBuf>,
    ) -> io::Result<()> {
        for at in earlier {
            let is_in_project = at.parent() == self.root.join(path).parent();
            let beside = if is_in_project && let Some(name) = at.file_name() {
                vec![path.with_file_name(name)]
            } else {
                let given = give_back(self.root, &at, path)?;
                given.beside.into_iter().chain([given.path]).collect()
            };
            let beside = beside.into_iter();
            self.kept
                .extend(beside.map(|path| (path, WhyKept::ChangedMeanwhile)));
        }
        Ok(())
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
            let aside = self.stage.at(path, "-old")?;
            match self.swap_noting(path, &ready, &full, &aside) {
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
        match self.move_noting(path, &ready, &full) {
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
    fn move_back(&mut self, path: &Path, put: &Put, at: &Path) -> io::Result<()> {
        let full = self.root.join(path);
        let aside = self.stage.at(path, "-new")?;
        let ours = match self.swap_noting(path, at, &full, &aside) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return self.move_noting(path, at, &full);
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
            let mut again = || -> io::Result<bool> {
                if is_recorded(&moved.at, &moved.old.entry)? {
                    return Ok(true);
                }
                match self.plan.put.get(moved.path) {
                    Some(put) if put.replaces.is_some() => {
                        self.move_back(moved.path, put, &moved.at)?;
                    }
                    _ => self.move_noting(moved.path, &moved.at, &self.root.join(moved.path))?,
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

/// Says whether a file is what was recorded, and reads it only when the system says that it changed.
fn is_same(found: &fs::Metadata, full: &Path, old: &Old) -> io::Result<bool> {
    let now = Stamp::at(full, found);
    let is_unchanged = old.stamp.is_some_and(|then| now.is_unchanged_since(&then));
    let is_untouched = !found.is_symlink() && is_unchanged;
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

pub(super) fn is_nothing(error: &io::Error) -> bool {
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

#[cfg(test)]
#[expect(
    clippy::panic_in_result_fn,
    reason = "a test may fail with an assertion or with an error"
)]
mod tests {
    use super::*;

    type Answer = Result<(), Box<dyn std::error::Error>>;

    const EARLIER: &str = "earlier";
    const RECORDED: &str = "recorded";

    fn entry(text: &str) -> Entry {
        Entry::File {
            hash: Hash::of(text.as_bytes()),
            size: u64::try_from(text.len()).unwrap_or(u64::MAX),
            rights: None,
        }
    }

    /// Two files that look untouched and hold another text of the same length. That stands for a write in
    /// the moment between the look and the move, which no test can meet for sure.
    fn plan(root: &Path) -> io::Result<Plan> {
        let mut plan = Plan::default();
        let old = |name: &str| -> io::Result<Old> {
            fs::write(root.join(name), "too late")?;
            Ok(Old {
                entry: entry(RECORDED),
                stamp: Some(stamp_at(&root.join(name))?),
            })
        };
        let put = Put {
            entry: entry(EARLIER),
            replaces: Some(old("replaced")?),
        };
        plan.put.insert("replaced".into(), put);
        plan.remove.insert("removed".into(), old("removed")?);
        Ok(plan)
    }

    /// Moves as the app does, and counts that.
    const COUNTED: Moves = Moves {
        to_free_place: |from, to| {
            SAVES.set(SAVES.get() + 1);
            move_to_free_place(from, to)
        },
        swap: |new, target, aside| {
            SAVES.set(SAVES.get() + 1);
            swap(new, target, aside)
        },
    };

    #[test]
    fn what_differs_after_it_moved_goes_back_at_once() -> Answer {
        let folder = tempfile::tempdir()?;
        let root = folder.path();
        let plan = plan(root)?;
        let stage = Stage::new(root, &plan)?;
        let (replaced, removed) = (Path::new("replaced"), Path::new("removed"));
        fs::write(stage.at(replaced, "")?, EARLIER)?;
        let mut change = Change::new(root, &plan, &stage, Clock::starting(SystemTime::now()));
        change.moves = COUNTED;
        SAVES.set(0);
        let put = plan.put.get(replaced).ok_or("no file to put")?;
        let old = plan.remove.get(removed).ok_or("no file to remove")?;
        let taken = [change.put(replaced, put)?, change.remove(removed, old)?];
        for (name, taken) in [replaced, removed].into_iter().zip(taken) {
            assert!(matches!(taken, Taken::Kept(WhyKept::ChangedMeanwhile)));
            assert_eq!(fs::read_to_string(root.join(name))?, "too late");
        }
        assert!(change.moved.is_empty());
        // Each one went to our folder and back.
        assert_eq!(SAVES.get(), 4);
        Ok(())
    }

    /// With the number of the file. Without it nothing counts as unchanged, and no file would move.
    fn stamp_at(path: &Path) -> io::Result<Stamp> {
        Ok(Stamp::at(path, &path.symlink_metadata()?))
    }

    thread_local! {
        static SAVES: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    }

    /// Moves a file while an editor saves under its old name, on a disk that needs two steps for a move.
    fn while_saving(from: &Path, to: &Path) -> io::Result<Option<PathBuf>> {
        drop(move_to_free_place(from, to)?);
        let number = SAVES.get() + 1;
        SAVES.set(number);
        let beside = from.with_file_name(format!("saved {number}"));
        fs::write(&beside, format!("text {number}"))?;
        Ok(Some(beside))
    }

    fn swap_while_saving(new: &Path, target: &Path, aside: &Path) -> Swapped {
        let mut beside = Vec::new();
        let mut step = |from: &Path, to: &Path| {
            beside.extend(while_saving(from, to)?);
            Ok(())
        };
        let old = step(target, aside).and_then(|()| step(new, target));
        let old = old.map(|()| aside.to_owned());
        Swapped { old, beside }
    }

    /// Our folder goes in the end, so each version has to stand in the project by then.
    #[test]
    fn every_version_beside_a_file_stays_and_is_told() -> Answer {
        for (now, is_late, saves) in [
            // Both are as recorded: two moves for the one, and one for the other.
            (RECORDED, false, 3),
            // Both go back at once, with as many moves.
            ("too late", false, 6),
            // Somebody writes to them in our folder, so they go back in the end.
            (RECORDED, true, 6),
        ] {
            SAVES.set(0);
            let folder = tempfile::tempdir()?;
            let root = folder.path();
            let mut plan = plan(root)?;
            for name in ["replaced", "removed"] {
                fs::write(root.join(name), now)?;
            }
            let stamp = |name: &str| stamp_at(&root.join(name)).map(Some);
            for put in plan.put.values_mut() {
                put.replaces.as_mut().ok_or("nothing to replace")?.stamp = stamp("replaced")?;
            }
            for old in plan.remove.values_mut() {
                old.stamp = stamp("removed")?;
            }
            let stage = Stage::new(root, &plan)?;
            let (replaced, removed) = (Path::new("replaced"), Path::new("removed"));
            fs::write(stage.at(replaced, "")?, EARLIER)?;
            let mut change = Change::new(root, &plan, &stage, Clock::starting(SystemTime::now()));
            change.moves = Moves {
                to_free_place: while_saving,
                swap: swap_while_saving,
            };
            let put = plan.put.get(replaced).ok_or("no file to put")?;
            let old = plan.remove.get(removed).ok_or("no file to remove")?;
            change.put(replaced, put)?;
            change.remove(removed, old)?;
            for moved in change.moved.iter().filter(|_| is_late) {
                fs::write(&moved.at, "too late")?;
            }
            change
                .look_again()
                .map_err(|halt| format!("{}: {}", halt.path.display(), halt.source))?;
            let told: BTreeSet<String> = change
                .kept
                .keys()
                .filter_map(|path| fs::read_to_string(root.join(path)).ok())
                .filter(|text| text.starts_with("text "))
                .collect();
            let expected = (1..=saves).map(|number| format!("text {number}"));
            assert_eq!(told, expected.collect(), "{now} {is_late}");
        }
        Ok(())
    }

    /// Somebody wrote to our file too, in the moment in which the one of the user goes back.
    #[test]
    fn going_back_loses_no_text_that_was_written_to_our_file() -> Answer {
        for is_late in [true, false] {
            let folder = tempfile::tempdir()?;
            let root = folder.path();
            let plan = plan(root)?;
            let stage = Stage::new(root, &plan)?;
            let path = Path::new("replaced");
            if !is_late {
                fs::write(root.join(path), EARLIER)?;
            }
            // A try goes back once for each path, so each case has a folder of its own.
            let aside = stage.at(path, "-old")?;
            fs::write(&aside, "of the user")?;
            let mut change = Change::new(root, &plan, &stage, Clock::starting(SystemTime::now()));
            let put = plan.put.get(path).ok_or("no file to put")?;
            assert_eq!(change.move_back(path, put, &aside).is_err(), is_late);
            assert_eq!(fs::read_to_string(root.join(path))?, "of the user");
            // The note finds it by its number, and the restore stays unfinished.
            let ours = aside.parent().ok_or("no folder")?;
            let mut texts = Vec::new();
            for one in ours.read_dir()? {
                texts.push(fs::read_to_string(one?.path())?);
            }
            assert_eq!(texts.iter().any(|text| text == "too late"), is_late);
        }
        Ok(())
    }
}
