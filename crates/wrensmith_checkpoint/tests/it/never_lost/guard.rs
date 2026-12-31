// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fs::{self, File};
use std::io::{Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;

use wrensmith_checkpoint::{Progress, RestoreError, Step, StoreError, Work};

use super::{Around, Do, step_number};
use crate::support::{Answer, World, later, link, quiet};

/// A second disk with the folder of a held file, which somebody took away.
pub(super) struct Disk {
    /// The folder of the project where it belongs.
    pub(super) at: &'static str,
    /// Where it stands when it is back.
    pub(super) comes_to: &'static str,
    /// When it comes back, or only after the restore.
    pub(super) back: Option<(Step, u64)>,
}

/// Keeps count of what must not get lost.
pub(super) struct Guard<'a> {
    pub(super) world: &'a World,
    pub(super) next: AtomicU64,
    pub(super) held: Mutex<Vec<File>>,
    /// Every path that ever had a content, to ask the checkpoints for it.
    pub(super) paths: Mutex<BTreeSet<PathBuf>>,
    /// Whether something changed without a sign, which Windows and FAT allow.
    pub(super) is_hidden: Mutex<bool>,
    /// Whether somebody took rights away, so that the system can refuse something.
    pub(super) is_closed: Mutex<bool>,
    /// Whether the disk did something to the store.
    pub(super) is_damaged: Mutex<bool>,
    /// The disk that is not connected now.
    pub(super) disk: Mutex<Option<Disk>>,
    /// What the test itself could not do in the middle of a restore. It is told with the steps.
    pub(super) failed: Mutex<Option<String>>,
    /// Where the test itself deleted or wrote over a content, before a checkpoint had it.
    pub(super) deleted: Mutex<BTreeSet<PathBuf>>,
    /// The contents that have to be somewhere.
    pub(super) needed: Mutex<BTreeSet<String>>,
}

pub(super) fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Every content begins with its own name of this length.
const LENGTH: usize = 12;

pub(super) fn name_of(bytes: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(bytes.get(..LENGTH)?).ok()?;
    let is_whole = bytes.get(LENGTH..)?.iter().all(|byte| *byte == b'.');
    (text.starts_with("content ") && is_whole).then(|| text.to_owned())
}

/// Reads a file also when its rights forbid that, and leaves them as they were.
pub(super) fn read(path: &Path) -> Option<Vec<u8>> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let rights = path.symlink_metadata().ok()?.permissions();
        if rights.mode() & 0o400 == 0 {
            fs::set_permissions(path, fs::Permissions::from_mode(0o600)).ok()?;
            let bytes = fs::read(path).ok();
            fs::set_permissions(path, rights).ok()?;
            return bytes;
        }
    }
    fs::read(path).ok()
}

/// Finds the contents below a path, also in our own folders and in closed ones.
pub(super) fn contents(game: &Path) -> BTreeSet<(String, PathBuf)> {
    let mut found = BTreeSet::new();
    #[cfg(unix)]
    let mut closed: Vec<(PathBuf, fs::Permissions)> = Vec::new();
    let mut waiting = vec![game.to_owned()];
    while let Some(path) = waiting.pop() {
        let Ok(metadata) = path.symlink_metadata() else {
            continue;
        };
        if metadata.is_symlink() {
            continue;
        }
        if !metadata.is_dir() {
            let name = read(&path).and_then(|bytes| name_of(&bytes));
            let path = path.strip_prefix(game).unwrap_or(&path).to_owned();
            found.extend(name.map(|name| (name, path)));
            continue;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            if metadata.permissions().mode() & 0o500 != 0o500 {
                let _opened = fs::set_permissions(&path, fs::Permissions::from_mode(0o700));
                closed.push((path.clone(), metadata.permissions()));
            }
        }
        let entries = path.read_dir().into_iter().flatten().flatten();
        waiting.extend(entries.map(|entry| entry.path()));
    }
    #[cfg(unix)]
    for (path, rights) in closed.into_iter().rev() {
        let _closed = fs::set_permissions(path, rights);
    }
    found
}

/// Gives back all rights that somebody took away from a folder and what is in it.
pub(super) fn open_below(folder: PathBuf) {
    let mut waiting = vec![folder];
    while let Some(path) = waiting.pop() {
        if path.is_symlink() {
            continue;
        }
        let _opened = give(&path, 0o700);
        let entries = path.read_dir().into_iter().flatten().flatten();
        waiting.extend(entries.map(|entry| entry.path()));
    }
}

/// Does something with a folder whatever its rights are, and gives them back at the place where it is then.
/// The test plays the system here, which asks for no rights.
pub(super) fn in_open_folder<E: From<std::io::Error>>(
    folder: &Path,
    afterwards: &Path,
    what: impl FnOnce(&Path) -> Result<(), E>,
) -> Result<(), E> {
    let rights = folder.metadata()?.permissions();
    give(folder, 0o700)?;
    what(afterwards)?;
    Ok(fs::set_permissions(afterwards, rights)?)
}

pub(super) fn names(contents: BTreeSet<(String, PathBuf)>) -> BTreeSet<String> {
    contents.into_iter().map(|(name, _)| name).collect()
}

impl Guard<'_> {
    pub(super) fn new_content(&self, is_large: bool) -> Vec<u8> {
        let number = self.next.fetch_add(1, Ordering::Relaxed);
        let mut bytes = format!("content {number:04}").into_bytes();
        bytes.resize(if is_large { 300_000 } else { 40 }, b'.');
        bytes
    }

    /// Lists what the checkpoints have, through the same door as the app.
    pub(super) fn recorded(&self) -> Result<BTreeSet<String>, Box<dyn Error>> {
        self.recorded_in(usize::MAX)
    }

    pub(super) fn recorded_in(&self, newest: usize) -> Result<BTreeSet<String>, Box<dyn Error>> {
        let mut found = BTreeSet::new();
        let checkpoints = self.world.open()?;
        for one in checkpoints.list()?.0.into_iter().take(newest) {
            for path in lock(&self.paths).iter() {
                match checkpoints.file(one.id, path, 1_000_000, &quiet()) {
                    Ok(file) => found.extend(file.and_then(|bytes| name_of(&bytes))),
                    Err(StoreError::Damaged(_) | StoreError::NoList(_)) => {}
                    Err(error) => return Err(error.into()),
                }
            }
        }
        Ok(found)
    }

    /// Does something as a person or a tool. What it destroys itself is only needed when a checkpoint
    /// had it.
    pub(super) fn act(&self, what: Do, recorded: &BTreeSet<String>) {
        let game = self.world.game();
        let away = self.world.path("disk");
        let (before, on_disk) = (contents(&game), names(contents(&away)));
        self.act_on(what, &game);
        let after = contents(&game);
        lock(&self.paths).extend(after.iter().map(|(_, path)| path.clone()));
        // A program can write to a file that it holds, also when we do not see the disk.
        let stood = before.clone();
        let (before, after) = (names(before), names(after));
        let (before, after) = (&before | &on_disk, &after | &names(contents(&away)));
        let mut needed = lock(&self.needed);
        needed.extend(after.iter().cloned());
        for gone in before.difference(&after) {
            if !recorded.contains(gone) {
                needed.remove(gone);
                let places = stood.iter().filter(|(content, _)| content == gone);
                lock(&self.deleted).extend(places.map(|(_, path)| path.clone()));
            }
        }
    }

    /// Takes a disk away. An empty folder stands in its place, as on macOS and Linux.
    pub(super) fn take_away(&self, disk: Disk) -> Answer {
        let at = self.world.game().join(disk.at);
        self.let_go_on_windows();
        in_open_folder(&at, &self.world.path("disk"), |away| fs::rename(&at, away))?;
        fs::create_dir_all(at)?;
        *lock(&self.disk) = Some(disk);
        Ok(())
    }

    /// Windows moves no folder with an open file in it.
    fn let_go_on_windows(&self) {
        if cfg!(windows) {
            lock(&self.held).clear();
        }
    }

    /// Connects the disk again. What somebody wrote below its place is hidden from then on.
    pub(super) fn connect(&self, recorded: &BTreeSet<String>) {
        let Some(disk) = lock(&self.disk).take() else {
            return;
        };
        let game = self.world.game();
        // The empty folder in its place goes in any case.
        let _empty = fs::remove_dir(game.join(disk.at));
        let at = game.join(disk.comes_to);
        let below = names(contents(&at));
        // Whoever connects a disk does not ask for the rights of the folder in its place.
        open_below(at.clone());
        let _hidden = fs::remove_dir_all(&at).or_else(|_| fs::remove_file(&at));
        self.let_go_on_windows();
        let away = self.world.path("disk");
        if let Err(error) = in_open_folder(&away, &at, |at| fs::rename(&away, at)) {
            *lock(&self.failed) = Some(format!("the test could not connect the disk: {error:?}"));
        }
        let present = contents(&game);
        lock(&self.paths).extend(present.iter().map(|(_, path)| path.clone()));
        let present = names(present);
        lock(&self.needed).retain(|content| {
            !below.contains(content) || recorded.contains(content) || present.contains(content)
        });
    }

    pub(super) fn act_on(&self, what: Do, game: &Path) {
        let _done = match what {
            Do::Write {
                name,
                is_large,
                is_hidden,
            } => {
                let bytes = self.new_content(is_large);
                let path = game.join(name);
                let is_link = path.is_symlink();
                let time = path.metadata().and_then(|found| found.modified());
                if is_link {
                    // It would write to another file, or make one outside.
                    return;
                }
                self.world.write(name, bytes).and_then(|()| match time {
                    Ok(time) if is_hidden => {
                        *lock(&self.is_hidden) = true;
                        let file = File::options().write(true).open(&path)?;
                        file.set_modified(time)
                    }
                    _ => Ok(()),
                })
            }
            Do::Save(name) => {
                let beside = game.join("saved");
                let saved = fs::write(&beside, self.new_content(false));
                let saved = saved.and_then(|()| fs::rename(&beside, game.join(name)));
                if saved.is_err() {
                    let _removed = fs::remove_file(beside);
                }
                Ok(())
            }
            Do::Remove(name) => {
                let path = game.join(name);
                fs::remove_file(&path).or_else(|_| fs::remove_dir_all(&path))
            }
            Do::Rename(from, to) => fs::rename(game.join(from), game.join(to)),
            Do::Link(at, to) => link(to.as_ref(), &game.join(at)),
            Do::Ignore(true) => self.world.write(".gitignore", "*.log\nb/\n"),
            Do::Ignore(false) => fs::remove_file(game.join(".gitignore")),
            Do::Repository(name) => fs::create_dir_all(game.join(name).join(".git")),
            Do::Rights(name, mode) => {
                *lock(&self.is_closed) = true;
                give(&game.join(name), mode)
            }
            Do::Hold(name) => {
                let path = game.join(name);
                let is_file = path.symlink_metadata().is_ok_and(|found| found.is_file());
                if is_file && let Ok(file) = File::options().write(true).open(path) {
                    lock(&self.held).push(file);
                }
                Ok(())
            }
            Do::WriteHeld => {
                for mut file in lock(&self.held).drain(..) {
                    let bytes = self.new_content(false);
                    let _written = file
                        .set_len(0)
                        .and_then(|()| file.seek(SeekFrom::Start(0)))
                        .and_then(|_| file.write_all(&bytes));
                }
                Ok(())
            }
        };
    }

    /// Does something with the checkpoints, while others do something with the project.
    pub(super) fn while_acting<T>(
        &self,
        around: &Around,
        recorded: &BTreeSet<String>,
        what: impl FnOnce(SystemTime, &Work<'_>) -> T,
    ) -> T {
        let counts = Mutex::new(BTreeMap::<u8, u64>::new());
        let progress = |progress: Progress| {
            let count = {
                let mut counts = lock(&counts);
                let count = counts.entry(step_number(progress.step)).or_insert(0);
                *count += 1;
                *count - 1
            };
            // A held text can have a free name for the time of the restore only.
            if progress.step == Step::Changing && count == 0 {
                let there = contents(&self.world.game());
                lock(&self.paths).extend(there.into_iter().map(|(_, path)| path));
            }
            let comes_back = lock(&self.disk).as_ref().and_then(|disk| disk.back);
            if comes_back == Some((progress.step, count)) {
                self.connect(recorded);
            }
            for (step, at, what) in &around.during {
                if *step == progress.step && *at == count {
                    self.act(*what, recorded);
                }
            }
        };
        let asked_for = AtomicU64::new(0);
        let goes_on = || {
            let count = asked_for.fetch_add(1, Ordering::Relaxed);
            around.stops_after.is_none_or(|most| count < most)
        };
        let now = if around.is_fresh {
            SystemTime::now()
        } else {
            later()
        };
        what(now, &Work::new(&progress, &goes_on))
    }

    fn has_not_failed(&self) -> Answer {
        lock(&self.failed)
            .take()
            .map_or(Ok(()), |failed| Err(failed.into()))
    }

    /// Says whether there was a reason for an error.
    pub(super) fn is_allowed(&self, error: Option<RestoreError>, around: &Around) -> Answer {
        self.has_not_failed()?;
        let Some(error) = error else { return Ok(()) };
        let is_allowed = match &error {
            RestoreError::Before(StoreError::Stopped) => around.stops_after.is_some(),
            RestoreError::Before(StoreError::Damaged(_) | StoreError::NoList(_))
            | RestoreError::Damaged(_) => *lock(&self.is_damaged),
            RestoreError::NoRights(_) => *lock(&self.is_closed),
            RestoreError::InUse(_) => cfg!(windows),
            // Somebody else changed something in the same moment.
            RestoreError::Halted { .. } => !around.during.is_empty() || *lock(&self.is_closed),
            _ => false,
        };
        if is_allowed {
            Ok(())
        } else {
            Err(format!("{error:?}").into())
        }
    }

    /// Asks whether everything is still somewhere.
    pub(super) fn check(
        &self,
        after: &dyn std::fmt::Debug,
    ) -> Result<BTreeSet<String>, Box<dyn Error>> {
        self.has_not_failed()?;
        let mut present = contents(&self.world.game());
        // Our own folder is a place for something only as long as somebody will finish.
        if self.world.open()?.unfinished(&quiet())?.is_none() {
            present.retain(|(_, path)| {
                let mut names = path.iter().map(|name| name.to_string_lossy());
                !names.any(|name| name.starts_with(".wrensmith-restoring-"))
            });
        }
        lock(&self.paths).extend(present.iter().map(|(_, path)| path.clone()));
        let present = names(present);
        let recorded = self.recorded()?;
        let needed = lock(&self.needed);
        let lost: Vec<&String> = needed
            .iter()
            .filter(|content| !recorded.contains(*content) && !present.contains(*content))
            .collect();
        if lost.is_empty() {
            Ok(recorded)
        } else {
            Err(format!("lost {lost:?} after {after:?}").into())
        }
    }
}

#[cfg(unix)]
pub(super) fn give(path: &Path, mode: u32) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    if path.is_symlink() {
        return Ok(());
    }
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
}

#[cfg(windows)]
pub(super) fn give(path: &Path, mode: u32) -> std::io::Result<()> {
    if path.is_dir() || path.is_symlink() {
        return Ok(());
    }
    let mut permissions = path.metadata()?.permissions();
    permissions.set_readonly(mode & 0o200 == 0);
    fs::set_permissions(path, permissions)
}
