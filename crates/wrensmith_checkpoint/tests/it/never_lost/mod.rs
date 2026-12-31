// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! One rule, whatever people, tools and disks do: a content that was in the project is afterwards in
//! the project or in a checkpoint. Only what somebody deletes before it was recorded is gone.
//!
//! Every write has a text of its own, so each content can be found again.

mod answers;
mod guard;

use std::cell::Cell;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::AtomicU64;
use std::time::{Instant, SystemTime};

use proptest::prelude::*;
use proptest::sample::select;
use proptest::test_runner::{TestCaseError, TestRunner};
use wrensmith_checkpoint::{NewCheckpoint, RestoreError, Rule, Step, StoreError, Way};

use guard::{Disk, Guard, contents, give, lock, name_of, names, open_below, read};

use crate::repair::damage;
use crate::stopped::{lies_on_a_disk, restore_and_end};
use crate::support::{Answer, World, asked, has_time, later, quiet, without_hash};

const NAMES: [&str; 13] = [
    "a",
    "A",
    "b",
    "b/a",
    "b/c",
    "B/a",
    "b/c/d",
    "e",
    "f/g",
    "g",
    ".env",
    "f/x.log",
    ".gitignore",
];

/// A file whose turn comes after each one that is held, so that a crash can come in between.
const AFTER_HELD: &str = "f/g";

/// The other name of a folder that our folder lies in.
const RENAMED: &str = "g";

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
        /// Its folder lies on another disk, which is away when the restore goes on.
        disk: Option<Back>,
        /// What of the project our folder lies in, and whether that has another name afterwards.
        place: (Lies, bool),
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
    /// The disk damages the note about a restore, when there is one, and the user asks to go on without it.
    LoseNote,
    /// Another project gets these checkpoints by mistake, and cleans up everything but its own work.
    Mistake,
    /// The user says by mistake that this is another project, works on, and finds the checkpoints again.
    StartNew,
}

/// Where our folder lies.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Lies {
    /// In the first folder of the project, or on a disk whose mark no other one has.
    Usual,
    /// On a disk with FAT, whose mark says nothing.
    OnAnUnsureDisk,
    /// Further down, because nobody may change the first folder of the project.
    BelowAClosedFolder,
}

/// When a disk is connected again: at a step of the restore, or after it.
type Back = Option<(Step, u64)>;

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

fn step() -> impl Strategy<Value = Step> {
    select(
        &[
            Step::Looking,
            Step::Reading,
            Step::Checking,
            Step::Preparing,
            Step::Changing,
            Step::Changing,
        ][..],
    )
}

fn around() -> impl Strategy<Value = Around> {
    let during = proptest::collection::vec((step(), 0..6_u64, action()), 0..5);
    let stops_after = prop::option::weighted(0.15, 0..80_u64);
    (during, stops_after, any::<bool>()).prop_map(|(during, stops_after, is_fresh)| Around {
        during,
        stops_after,
        is_fresh,
    })
}

fn way() -> impl Strategy<Value = Way> {
    prop_oneof![Just(Way::On), Just(Way::Back)]
}

/// A crash with a held file, and somebody who works on.
fn crash_with_held_file() -> impl Strategy<Value = Phase> {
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
        // `e` goes first, then the held one, and then the one after it.
        prop_oneof![1 => 0..5_u64, 2 => Just(2)],
        since,
        prop::option::of(prop::option::weighted(0.8, (step(), 0..3_u64))),
        select(
            &[
                Lies::Usual,
                Lies::Usual,
                Lies::OnAnUnsureDisk,
                Lies::BelowAClosedFolder,
            ][..],
        )
        .prop_flat_map(|place| (Just(place), prop::bool::weighted(0.4))),
        way(),
        around(),
    );
    held.prop_map(
        |(name, at, since, disk, place, way, around)| Phase::CrashWithHeld {
            name,
            at,
            since,
            disk,
            place,
            way,
            around,
        },
    )
}

fn phase() -> impl Strategy<Value = Phase> {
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
        3 => crash_with_held_file(),
        2 => (way(), around()).prop_map(|(way, around)| Phase::Finish { way, around }),
        1 => (1..4_usize).prop_map(Phase::CleanUp),
        2 => select(&NAMES[..]).prop_map(Phase::Damage),
        1 => Just(Phase::LosePack),
        2 => Just(Phase::LoseNote),
        2 => Just(Phase::Mistake),
        1 => Just(Phase::StartNew),
    ]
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
        disk: Mutex::default(),
        failed: Mutex::default(),
        needed: Mutex::default(),
    };
    let mut recorded = BTreeSet::new();
    for name in ["a", "b/c", AFTER_HELD] {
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
                disk,
                place,
                way,
                around,
            } => crash_with_held(&guard, (name, *at), *since, (*disk, *place), *way, around)?,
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
            Phase::LoseNote => answers::lose_note(&guard)?,
            Phase::Mistake => answers::by_mistake(&guard)?,
            Phase::StartNew => answers::start_new(&guard)?,
        }
        recorded = guard.check(phase)?;
    }
    finish_in_the_end(&guard)
}

/// Gives back all rights that somebody took away.
fn open_everything(guard: &Guard<'_>) {
    open_below(guard.world.game());
    *lock(&guard.is_closed) = false;
}

/// However it went, a restore can be finished when nobody is in the way any more.
fn finish_in_the_end(guard: &Guard<'_>) -> Answer {
    let checkpoints = guard.world.open()?;
    if checkpoints.unfinished(&quiet())?.is_none() {
        return Ok(());
    }
    open_everything(guard);
    let quietly = Around {
        during: Vec::new(),
        stops_after: None,
        is_fresh: true,
    };
    let recorded = guard.recorded()?;
    finish(guard, Way::Back, &quietly, &recorded)?;
    if checkpoints.unfinished(&quiet())?.is_some() {
        let is_damaged = *lock(&guard.is_damaged);
        // The first try can have given a text back under a name that only a checkpoint has in the end.
        guard.check(&"an end that was refused")?;
        match checkpoints.finish_without_damaged(Way::Back, SystemTime::now(), &quiet()) {
            Ok(Some(restored)) if is_damaged => {
                for one in restored.given_back {
                    let id = one.checkpoint.ok_or("no checkpoint for a text")?;
                    let there = checkpoints.file(id, one.now.raw(), 1_000_000, &quiet())?;
                    there.ok_or("the named checkpoint does not have the text")?;
                }
            }
            answer => return Err(format!("it stays unfinished: {answer:?}").into()),
        }
    }
    guard.check(&"the end").map(|_| ())
}

/// Lets the app end while somebody has a file open, who writes to it afterwards.
fn crash_with_held(
    guard: &Guard<'_>,
    (name, at): (&'static str, u64),
    since: Since,
    (disk, (place, is_renamed)): (Option<Back>, (Lies, bool)),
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
    let is_closed = cfg!(unix) && place == Lies::BelowAClosedFolder && name.contains('/');
    for _ in 0..2 {
        guard.act(write(name), &recorded);
        if !is_closed {
            guard.act(write("e"), &recorded);
        }
        guard.act(write(AFTER_HELD), &recorded);
        record(guard, true)?;
        recorded = guard.check(&(name, at))?;
    }
    guard.act(Do::Hold(name), &recorded);
    if is_closed {
        give(&guard.world.game(), 0o555)?;
    }
    let _answer = restore_and_end(guard.world.around(), &format!("changing {at}"));
    if is_closed {
        give(&guard.world.game(), 0o755)?;
    }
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
    let is_unfinished = guard.world.open()?.unfinished(&quiet())?.is_some();
    // Somebody can have put a file or a link in the place of the folder, and no disk begins there.
    let is_real_folder = |at: &str| {
        let there = guard.world.game().join(at).symlink_metadata();
        there.is_ok_and(|there| there.is_dir())
    };
    match (disk, folder) {
        (Some(back), Some(at)) if is_unfinished && !is_closed && is_real_folder(at) => {
            lies_on_a_disk(guard.world, at)?;
            if place == Lies::OnAnUnsureDisk {
                forget_mark(guard.world)?;
            }
            let comes_to = if is_renamed { RENAMED } else { at };
            guard.take_away(Disk { at, comes_to, back })?;
            finish_without_disk(guard, way, &around, &recorded)
        }
        (_, Some(folder)) if is_renamed => {
            guard.act(Do::Rename(folder, RENAMED), &recorded);
            finish(guard, way, &around, &recorded)
        }
        _ => finish(guard, way, &around, &recorded),
    }
}

/// Leaves the note without the mark of its disk, as with FAT.
pub(crate) fn forget_mark(world: &World) -> Answer {
    let note = world.store()?.join("restoring.json");
    let mut text: serde_json::Value = without_hash(&note)?;
    let mark = text.pointer_mut("/tries/0/folders/0/disk/mark");
    *mark.ok_or("no disk")? = serde_json::Value::Null;
    Ok(fs::write(note, serde_json::to_vec(&text)?)?)
}

/// Finishes while a disk is away. It comes back in the meantime or afterwards, and the app looks there.
fn finish_without_disk(
    guard: &Guard<'_>,
    way: Way,
    around: &Around,
    recorded: &BTreeSet<String>,
) -> Answer {
    let checkpoints = guard.world.open()?;
    let done = guard.while_acting(around, recorded, |now, work| {
        checkpoints.finish(way, now, work)
    });
    // A folder that becomes another one all at once can stop it, and the restore stays unfinished.
    if !matches!(done, Err(RestoreError::Halted { .. })) {
        guard.is_allowed(done.err(), around)?;
    }
    guard.connect(recorded);
    fetch(guard)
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
    guard.is_allowed(done.err(), around)?;
    fetch(guard)
}

/// Looks for what waits, as the app does when it opens a project.
fn fetch(guard: &Guard<'_>) -> Answer {
    let checkpoints = guard.world.open()?;
    let fetched = checkpoints.fetch_from_disks(&quiet());
    let still_waits = guard.world.store()?.join("waiting.json").exists();
    if *lock(&guard.is_closed) && (still_waits || fetched.is_err()) {
        open_everything(guard);
        checkpoints.fetch_from_disks(&quiet())?;
        return Ok(());
    }
    fetched?;
    Ok(())
}

/// The folder of a disk got another name after the app stopped, and nobody finished in between. Our folder
/// with the held text lies in it.
#[test]
fn a_folder_with_another_name_after_a_crash_loses_nothing() -> Answer {
    // `e` is a file. Only Windows lets a folder take its place.
    for name in ["e", "g", "A"] {
        for way in [Way::On, Way::Back] {
            let stopped = Around {
                during: Vec::new(),
                stops_after: Some(0),
                is_fresh: false,
            };
            let crash = Phase::CrashWithHeld {
                name: "b/c",
                at: 2,
                since: Since::Nothing,
                disk: Some(None),
                place: (Lies::Usual, false),
                way,
                around: stopped,
            };
            // Only a disk that keeps upper and lower case apart has a place for `A` beside `a`.
            run(&[crash, Phase::Act(vec![Do::Rename("b", name)])])?;
        }
    }
    Ok(())
}

/// The first try to go back is refused, because the store is damaged. It gives a text back before that, and
/// the second one takes the text away again, because the state before the restore had none there.
#[test]
fn a_text_from_an_end_that_was_refused_is_in_a_checkpoint() -> Answer {
    let crash = Phase::CrashWithHeld {
        name: "a",
        at: 2,
        since: Since::Nothing,
        disk: None,
        place: (Lies::Usual, false),
        way: Way::On,
        around: Around {
            during: Vec::new(),
            stops_after: Some(0),
            is_fresh: true,
        },
    };
    let write = Do::Write {
        name: "b/c",
        is_large: false,
        is_hidden: false,
    };
    run(&[crash, Phase::Damage("b/c"), Phase::Act(vec![write])])
}

/// Somebody put a file in the place of the folder, so no disk can begin there.
#[test]
fn a_file_in_the_place_of_a_folder_is_no_disk() -> Answer {
    for way in [Way::On, Way::Back] {
        let crash = Phase::CrashWithHeld {
            name: "b/c",
            at: 0,
            since: Since::Nothing,
            disk: Some(None),
            place: (Lies::Usual, false),
            way,
            around: Around {
                during: Vec::new(),
                stops_after: None,
                is_fresh: false,
            },
        };
        let file = Do::Write {
            name: "b",
            is_large: false,
            is_hidden: false,
        };
        run(&[Phase::Act(vec![Do::Remove("b"), file]), crash])?;
    }
    Ok(())
}

/// The system connects a disk whatever the rights of the folder in its place are.
#[test]
fn a_disk_comes_back_to_a_closed_folder() -> Answer {
    for mode in [0o000, 0o444, 0o555] {
        for back in [None, Some((Step::Changing, 0))] {
            let during = vec![
                (Step::Looking, 0, Do::Save("b/a")),
                (Step::Looking, 1, Do::Rights("b", mode)),
            ];
            let crash = Phase::CrashWithHeld {
                name: "b/c",
                at: 2,
                since: Since::Nothing,
                disk: Some(back),
                place: (Lies::Usual, false),
                way: Way::On,
                around: Around {
                    during,
                    stops_after: None,
                    is_fresh: true,
                },
            };
            run(&[crash]).map_err(|error| format!("{mode:o} {back:?}: {error}"))?;
        }
    }
    Ok(())
}

/// Records, and compares the checkpoint with what is there.
fn record(guard: &Guard<'_>, is_fresh: bool) -> Answer {
    let checkpoints = guard.world.open()?;
    let made = checkpoints
        .record(
            NewCheckpoint {
                now: if is_fresh { SystemTime::now() } else { later() },
                ..asked("one")
            },
            &quiet(),
        )?
        .checkpoint;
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
            Err(StoreError::Damaged(_) | StoreError::NoList(_)) if *lock(&guard.is_damaged) => {
                continue;
            }
            then => then?,
        };
        // Neither Windows nor FAT tells about such a change.
        let is_blind = cfg!(windows) || crate::support::are_times_coarse();
        let may_differ = is_blind && *lock(&guard.is_hidden);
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
    // Each case has that crash, because it takes the most steps to get there by chance.
    let phases = (
        proptest::collection::vec(phase(), 0..5),
        crash_with_held_file(),
        proptest::collection::vec(phase(), 1..7),
    );
    let phases = phases.prop_map(|(mut before, crash, after)| {
        before.push(crash);
        before.extend(after);
        before
    });
    let (start, done) = (Instant::now(), Cell::new(0_u32));
    runner.run(&phases, |phases| {
        if !has_time(start) {
            return Ok(());
        }
        done.set(done.get() + 1);
        run(&phases).map_err(|error| TestCaseError::fail(error.to_string()))
    })?;
    println!("{} cases in {:?}", done.get(), start.elapsed());
    Ok(())
}
