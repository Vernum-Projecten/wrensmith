// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! One rule, whatever people, tools and disks do: a content that was in the project is afterwards in
//! the project or in a checkpoint. Only what somebody deletes before it was recorded is gone.
//!
//! Every write has a text of its own, so each content can be found again.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fs::{self, File};
use std::io::{Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;

use proptest::prelude::*;
use proptest::sample::select;
use proptest::test_runner::{TestCaseError, TestRunner};
use wrensmith_checkpoint::{
    NewCheckpoint, Progress, RestoreError, Rule, Step, StoreError, Way, Work,
};

use crate::repair::damage;
use crate::stopped::restore_and_end;
use crate::support::{Answer, World, asked, later, link, quiet};

const NAMES: [&str; 12] = [
    "a",
    "A",
    "b",
    "b/a",
    "b/c",
    "B/a",
    "b/c/d",
    "e",
    "f/g",
    ".env",
    "f/x.log",
    ".gitignore",
];

/// What somebody does to the project.
#[derive(Clone, Copy, Debug)]
enum Do {
    /// Writes a new content. A hidden one leaves the time as it was.
    Write {
        name: &'static str,
        is_large: bool,
        is_hidden: bool,
    },
    /// Writes beside it and renames, as most editors do.
    Save(&'static str),
    Remove(&'static str),
    Rename(&'static str, &'static str),
    Link(&'static str, &'static str),
    /// Ignores all files of one kind, or takes the rule away.
    Ignore(bool),
    Repository(&'static str),
    Rights(&'static str, u32),
    /// Keeps a file open, as an editor does.
    Hold(&'static str),
    /// Writes to every file that is held.
    WriteHeld,
}

/// What happens to a file that somebody wrote after a crash, in the place of one that is held.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Since {
    Nothing,
    Closed,
    Repository,
    Removed,
    Damaged,
    /// It changes once more while the restore finishes.
    WhileItReads,
}

#[derive(Clone, Debug)]
enum Phase {
    Act(Vec<Do>),
    /// Says that all files are old, or tells the real time.
    Record {
        is_fresh: bool,
    },
    /// Goes to one of the checkpoints.
    Restore {
        to: usize,
        around: Around,
    },
    /// The app ends at a step. Another program can have a file open and write to it after that.
    Crash(&'static str, u64, Option<&'static str>),
    /// The same, in a project where a restore begins for sure, and somebody writes to the same name.
    CrashWithHeld {
        name: &'static str,
        at: u64,
        since: Since,
        way: Way,
        around: Around,
    },
    Finish {
        way: Way,
        around: Around,
    },
    /// Only the newest checkpoints stay.
    CleanUp(usize),
    /// The disk damages what the store has of the content at a name.
    Damage(&'static str),
    /// A whole file of the store goes.
    LosePack,
}

/// What happens while a restore runs. It can be told to stop.
#[derive(Clone, Debug)]
struct Around {
    during: Vec<(Step, u64, Do)>,
    stops_after: Option<u64>,
    is_fresh: bool,
}

fn action() -> impl Strategy<Value = Do> {
    let name = || select(&NAMES[..]);
    prop_oneof![
        8 => (name(), prop::bool::weighted(0.15), any::<bool>()).prop_map(
            |(name, is_large, is_hidden)| Do::Write { name, is_large, is_hidden }
        ),
        3 => name().prop_map(Do::Save),
        3 => name().prop_map(Do::Remove),
        3 => (name(), name()).prop_map(|(from, to)| Do::Rename(from, to)),
        1 => (name(), name()).prop_map(|(at, to)| Do::Link(at, to)),
        1 => any::<bool>().prop_map(Do::Ignore),
        1 => name().prop_map(Do::Repository),
        2 => (name(), select(&[0o000, 0o444, 0o555, 0o600, 0o700, 0o755][..]))
            .prop_map(|(name, mode)| Do::Rights(name, mode)),
        1 => name().prop_map(Do::Hold),
        2 => Just(Do::WriteHeld),
    ]
}

fn around() -> impl Strategy<Value = Around> {
    let step = select(
        &[
            Step::Looking,
            Step::Reading,
            Step::Checking,
            Step::Preparing,
            Step::Changing,
            Step::Changing,
        ][..],
    );
    let during = proptest::collection::vec((step, 0..6_u64, action()), 0..5);
    let stops_after = prop::option::weighted(0.15, 0..80_u64);
    (during, stops_after, any::<bool>()).prop_map(|(during, stops_after, is_fresh)| Around {
        during,
        stops_after,
        is_fresh,
    })
}

fn phase() -> impl Strategy<Value = Phase> {
    let way = || prop_oneof![Just(Way::On), Just(Way::Back)];
    let since = select(
        &[
            Since::Nothing,
            Since::Closed,
            Since::Repository,
            Since::Removed,
            Since::Damaged,
            Since::WhileItReads,
        ][..],
    );
    // The same name again and again, so that these meet.
    let held = (
        select(&["a", "b/c", "f/x.log"][..]),
        0..4_u64,
        since,
        way(),
        around(),
    );
    prop_oneof![
        4 => proptest::collection::vec(action(), 1..6).prop_map(Phase::Act),
        3 => any::<bool>().prop_map(|is_fresh| Phase::Record { is_fresh }),
        5 => (any::<prop::sample::Index>(), around())
            .prop_map(|(to, around)| Phase::Restore { to: to.index(1_000), around }),
        2 => (
            select(&["preparing", "changing", "changing"][..]),
            0..5_u64,
            prop::option::of(select(&NAMES[..])),
        )
            .prop_map(|(step, at, held)| Phase::Crash(step, at, held)),
        3 => held.prop_map(|(name, at, since, way, around)| Phase::CrashWithHeld {
            name,
            at,
            since,
            way,
            around,
        }),
        2 => (way(), around()).prop_map(|(way, around)| Phase::Finish { way, around }),
        1 => (1..4_usize).prop_map(Phase::CleanUp),
        2 => select(&NAMES[..]).prop_map(Phase::Damage),
        1 => Just(Phase::LosePack),
    ]
}

/// Keeps count of what must not get lost.
struct Guard<'a> {
    world: &'a World,
    next: AtomicU64,
    held: Mutex<Vec<File>>,
    /// Every path that ever had a content, to ask the checkpoints for it.
    paths: Mutex<BTreeSet<PathBuf>>,
    /// Whether something changed without a sign, which Windows allows.
    is_hidden: Mutex<bool>,
    /// Whether somebody took rights away, so that the system can refuse something.
    is_closed: Mutex<bool>,
    /// Whether the disk did something to the store.
    is_damaged: Mutex<bool>,
    /// The contents that have to be somewhere.
    needed: Mutex<BTreeSet<String>>,
}

fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Every content begins with its own name of this length.
const LENGTH: usize = 12;

fn name_of(bytes: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(bytes.get(..LENGTH)?).ok()?;
    let is_whole = bytes.get(LENGTH..)?.iter().all(|byte| *byte == b'.');
    (text.starts_with("content ") && is_whole).then(|| text.to_owned())
}

/// Reads a file also when its rights forbid that, and leaves them as they were.
fn read(path: &Path) -> Option<Vec<u8>> {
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
fn contents(game: &Path) -> BTreeSet<(String, PathBuf)> {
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

fn names(contents: BTreeSet<(String, PathBuf)>) -> BTreeSet<String> {
    contents.into_iter().map(|(name, _)| name).collect()
}

impl Guard<'_> {
    fn new_content(&self, is_large: bool) -> Vec<u8> {
        let number = self.next.fetch_add(1, Ordering::Relaxed);
        let mut bytes = format!("content {number:04}").into_bytes();
        bytes.resize(if is_large { 300_000 } else { 40 }, b'.');
        bytes
    }

    /// Lists what the checkpoints have, through the same door as the app.
    fn recorded(&self) -> Result<BTreeSet<String>, Box<dyn Error>> {
        self.recorded_in(usize::MAX)
    }

    fn recorded_in(&self, newest: usize) -> Result<BTreeSet<String>, Box<dyn Error>> {
        let mut found = BTreeSet::new();
        let checkpoints = self.world.open()?;
        for one in checkpoints.list()?.0.into_iter().take(newest) {
            for path in lock(&self.paths).iter() {
                match checkpoints.file(one.id, path, 1_000_000, &quiet()) {
                    Ok(file) => found.extend(file.and_then(|bytes| name_of(&bytes))),
                    Err(StoreError::Damaged(_)) => {}
                    Err(error) => return Err(error.into()),
                }
            }
        }
        Ok(found)
    }

    /// Does something as a person or a tool. What it destroys itself is only needed when a checkpoint
    /// had it.
    fn act(&self, what: Do, recorded: &BTreeSet<String>) {
        let game = self.world.game();
        let before = contents(&game);
        self.act_on(what, &game);
        let after = contents(&game);
        lock(&self.paths).extend(after.iter().map(|(_, path)| path.clone()));
        let (before, after) = (names(before), names(after));
        let mut needed = lock(&self.needed);
        needed.extend(after.iter().cloned());
        for gone in before.difference(&after) {
            if !recorded.contains(gone) {
                needed.remove(gone);
            }
        }
    }

    fn act_on(&self, what: Do, game: &Path) {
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
    fn while_acting<T>(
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

    /// Says whether there was a reason for an error.
    fn is_allowed(&self, error: Option<RestoreError>, around: &Around) -> Answer {
        let Some(error) = error else { return Ok(()) };
        let is_allowed = match &error {
            RestoreError::Before(StoreError::Stopped) => around.stops_after.is_some(),
            RestoreError::Before(StoreError::Damaged(_)) => *lock(&self.is_damaged),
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
    fn check(&self, after: &dyn std::fmt::Debug) -> Result<BTreeSet<String>, Box<dyn Error>> {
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
fn give(path: &Path, mode: u32) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    if path.is_symlink() {
        return Ok(());
    }
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
}

#[cfg(windows)]
fn give(path: &Path, mode: u32) -> std::io::Result<()> {
    if path.is_dir() || path.is_symlink() {
        return Ok(());
    }
    let mut permissions = path.metadata()?.permissions();
    permissions.set_readonly(mode & 0o200 == 0);
    fs::set_permissions(path, permissions)
}

fn run(phases: &[Phase]) -> Answer {
    let world = World::new()?;
    let guard = Guard {
        world: &world,
        next: AtomicU64::new(0),
        held: Mutex::default(),
        paths: Mutex::default(),
        is_hidden: Mutex::default(),
        is_closed: Mutex::default(),
        is_damaged: Mutex::default(),
        needed: Mutex::default(),
    };
    let mut recorded = BTreeSet::new();
    for name in ["a", "b/c"] {
        let what = Do::Write {
            name,
            is_large: false,
            is_hidden: false,
        };
        guard.act(what, &recorded);
    }
    world.record()?;
    for phase in phases {
        match phase {
            Phase::Act(all) => {
                for what in all {
                    guard.act(*what, &recorded);
                }
            }
            Phase::Record { is_fresh } => record(&guard, *is_fresh)?,
            Phase::Restore { to, around } => {
                let checkpoints = world.open()?;
                let list = checkpoints.list()?.0;
                let Some(to) = list.get(to % list.len().max(1)) else {
                    continue;
                };
                let is_unfinished = checkpoints.unfinished(&quiet())?.is_some();
                let done = guard.while_acting(around, &recorded, |now, work| {
                    checkpoints.restore(to.id, now, work)
                });
                match done {
                    Err(RestoreError::Unfinished) if is_unfinished => {}
                    done => guard.is_allowed(done.err(), around)?,
                }
            }
            Phase::CrashWithHeld {
                name,
                at,
                since,
                way,
                around,
            } => crash_with_held(&guard, name, *at, *since, *way, around)?,
            Phase::Crash(step, at, held) => {
                if let Some(held) = held {
                    guard.act(Do::Hold(held), &recorded);
                }
                // It can refuse to begin, for example while an earlier one is unfinished.
                let _answer = restore_and_end(world.around(), &format!("{step} {at}"));
                if held.is_some() {
                    guard.act(Do::WriteHeld, &recorded);
                }
            }
            Phase::Finish { way, around } => finish(&guard, *way, around, &recorded)?,
            Phase::CleanUp(newest) => clean_up(&guard, *newest)?,
            Phase::Damage(name) => damage_at(&guard, name)?,
            Phase::LosePack => {
                let packs = world.store()?.join("packs");
                let last = packs.read_dir()?.flatten().map(|entry| entry.path());
                let last = last.filter(|path| path.extension().is_some_and(|end| end == "pack"));
                if let Some(last) = last.max() {
                    fs::remove_file(last)?;
                }
                forgive(&guard)?;
            }
        }
        recorded = guard.check(phase)?;
    }
    finish_in_the_end(&guard)
}

/// However it went, a restore can be finished when nobody is in the way any more.
fn finish_in_the_end(guard: &Guard<'_>) -> Answer {
    let checkpoints = guard.world.open()?;
    if checkpoints.unfinished(&quiet())?.is_none() {
        return Ok(());
    }
    let mut waiting = vec![guard.world.game()];
    while let Some(path) = waiting.pop() {
        if path.is_symlink() {
            continue;
        }
        let _opened = give(&path, 0o700);
        let entries = path.read_dir().into_iter().flatten().flatten();
        waiting.extend(entries.map(|entry| entry.path()));
    }
    let quietly = Around {
        during: Vec::new(),
        stops_after: None,
        is_fresh: true,
    };
    *lock(&guard.is_closed) = false;
    let recorded = guard.recorded()?;
    finish(guard, Way::Back, &quietly, &recorded)?;
    if checkpoints.unfinished(&quiet())?.is_some() && !*lock(&guard.is_damaged) {
        return Err("it stays unfinished".into());
    }
    guard.check(&"the end").map(|_| ())
}

/// Lets the app end while somebody has a file open, who writes to it afterwards.
fn crash_with_held(
    guard: &Guard<'_>,
    name: &'static str,
    at: u64,
    since: Since,
    way: Way,
    around: &Around,
) -> Answer {
    if guard.world.open()?.unfinished(&quiet())?.is_some() {
        return Ok(());
    }
    let mut recorded = guard.recorded()?;
    let write = |name| Do::Write {
        name,
        is_large: false,
        is_hidden: false,
    };
    for _ in 0..2 {
        guard.act(write(name), &recorded);
        guard.act(write("e"), &recorded);
        record(guard, true)?;
        recorded = guard.check(&(name, at))?;
    }
    guard.act(Do::Hold(name), &recorded);
    let _answer = restore_and_end(guard.world.around(), &format!("changing {at}"));
    guard.act(Do::WriteHeld, &recorded);
    recorded = guard.check(&(name, at))?;
    guard.act(Do::Save(name), &recorded);
    let mut around = around.clone();
    let folder = name.rsplit_once('/').map(|(folder, _)| folder);
    match (since, folder) {
        (Since::Closed, _) => guard.act(Do::Rights(name, 0o000), &recorded),
        (Since::Repository, Some(folder)) => guard.act(Do::Repository(folder), &recorded),
        (Since::Removed, _) => guard.act(Do::Remove(name), &recorded),
        (Since::Damaged, _) => {
            record(guard, true)?;
            damage_at(guard, name)?;
        }
        (Since::WhileItReads, _) => {
            let writes = (0..4).map(|count| (Step::Reading, count, write(name)));
            around.during.extend(writes);
        }
        (Since::Nothing | Since::Repository, _) => {}
    }
    recorded = guard.check(&(name, at, since))?;
    guard.act(Do::Hold(name), &recorded);
    finish(guard, way, &around, &recorded)
}

/// Damages what the store has of the content at a name, or of another one when nothing stands there.
fn damage_at(guard: &Guard<'_>, name: &str) -> Answer {
    let game = guard.world.game();
    let content = read(&game.join(name)).and_then(|bytes| name_of(&bytes));
    if let Some(content) = content.or_else(|| names(contents(&game)).pop_first()) {
        damage(guard.world, content.as_bytes())?;
    }
    forgive(guard)
}

/// Cleans up. What only the older checkpoints had is gone then, and nothing else.
fn clean_up(guard: &Guard<'_>, newest: usize) -> Answer {
    let stays = guard.recorded_in(newest)?;
    let rule = Rule { days: 0, newest };
    match guard.world.open()?.clean_up(rule, later(), &quiet()) {
        Err(StoreError::Damaged(_)) if *lock(&guard.is_damaged) => {}
        cleaned => drop(cleaned?),
    }
    let left = guard.recorded()?;
    let gone: Vec<_> = stays.difference(&left).collect();
    if !gone.is_empty() {
        return Err(format!("cleaning up took {gone:?}").into());
    }
    let present = names(contents(&guard.world.game()));
    lock(&guard.needed).retain(|content| left.contains(content) || present.contains(content));
    Ok(())
}

fn finish(guard: &Guard<'_>, way: Way, around: &Around, recorded: &BTreeSet<String>) -> Answer {
    let checkpoints = guard.world.open()?;
    let done = guard.while_acting(around, recorded, |now, work| {
        checkpoints.finish(way, now, work)
    });
    guard.is_allowed(done.err(), around)
}

/// Records, and compares the checkpoint with what is there.
fn record(guard: &Guard<'_>, is_fresh: bool) -> Answer {
    let checkpoints = guard.world.open()?;
    let made = checkpoints.record(
        NewCheckpoint {
            now: if is_fresh { SystemTime::now() } else { later() },
            ..asked("one")
        },
        &quiet(),
    )?;
    let left_out = checkpoints.left_out(made.id, &quiet())?;
    for name in NAMES {
        let path = guard.world.game().join(name);
        let is_real = path.canonicalize().is_ok_and(|real| {
            guard
                .world
                .game()
                .canonicalize()
                .is_ok_and(|game| real == game.join(name))
        });
        let is_told = Path::new(name)
            .ancestors()
            .any(|above| left_out.iter().any(|one| one.path.raw() == above));
        if !is_real || is_told || !path.is_file() {
            continue;
        }
        let then = match checkpoints.file(made.id, name.as_ref(), 1_000_000, &quiet()) {
            // Nobody reads the whole store for a checkpoint, so this shows later, and says so.
            Err(StoreError::Damaged(_)) if *lock(&guard.is_damaged) => continue,
            then => then?,
        };
        let may_differ = cfg!(windows) && *lock(&guard.is_hidden);
        if !may_differ && then != read(&path) {
            return Err(format!("{name} is not in the checkpoint, and it does not say so").into());
        }
    }
    Ok(())
}

/// What the disk took, and what is not in the project, is nobody's fault.
fn forgive(guard: &Guard<'_>) -> Answer {
    *lock(&guard.is_damaged) = true;
    let recorded = guard.recorded()?;
    let present = names(contents(&guard.world.game()));
    let mut needed = lock(&guard.needed);
    needed.retain(|content| recorded.contains(content) || present.contains(content));
    Ok(())
}

fn step_number(step: Step) -> u8 {
    match step {
        Step::Looking => 1,
        Step::Reading => 2,
        Step::Checking => 3,
        Step::Preparing => 4,
        Step::Changing => 5,
        _ => 0,
    }
}

#[test]
fn no_content_gets_lost() -> Answer {
    let mut runner = TestRunner::new(ProptestConfig {
        cases: std::env::var("PROPTEST_CASES")
            .ok()
            .and_then(|cases| cases.parse().ok())
            .unwrap_or(24),
        failure_persistence: None,
        max_shrink_iters: 400,
        ..ProptestConfig::default()
    });
    let phases = proptest::collection::vec(phase(), 3..14);
    runner.run(&phases, |phases| {
        run(&phases).map_err(|error| TestCaseError::fail(error.to_string()))
    })?;
    Ok(())
}
