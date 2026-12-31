// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The net below all limits: the engine looks at its own memory and at files that never end.
//!
//! It runs on a thread of its own, because the main loop can be in a round that takes it all.

use std::env;
use std::process;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

#[cfg(target_os = "macos")]
use libproc::pid_rusage::{RUsageInfoV2, pidrusage};
use sysinfo::{MemoryRefreshKind, Pid, ProcessRefreshKind, ProcessesToUpdate, System};
use tracing::{info, warn};
use wrensmith_link::engine::Link;
use wrensmith_link::message::{PathInProject, ReasonCode};

use crate::scene::{Loading, SLOW, Signal, Stuck};
use crate::trouble::Trouble;

/// Lowers the limit for the memory of the engine, in MiB. It cannot raise it.
const LOWER: &str = "WRENSMITH_ENGINE_MEMORY";

const MEBIBYTE: u64 = 1024 * 1024;

/// How fast the engine can fill memory with all its threads, in one second. It decides how long
/// the watch may look away.
const FASTEST: u64 = 8 * 1024 * MEBIBYTE;

/// The shortest and the longest time between two looks. A look costs up to some milliseconds on
/// Windows, which lists every process for it. While files are read it is always the shortest.
const OFTEN: Duration = Duration::from_millis(50);
const SELDOM: Duration = Duration::from_secs(1);

/// The most names of files in one message.
const MOST_NAMES: usize = 5;

/// Looks until it hears [`Signal::Stop`], or until the engine has to end. Then it returns the
/// reason, and the scene that caused it.
pub(super) fn watch(
    link: &Link,
    loading: &Loading,
    signals: &Receiver<Signal>,
) -> Option<(Trouble, Option<PathInProject>)> {
    let mut memory = Memory::new();
    let mut pause = Duration::ZERO;
    loop {
        match signals.recv_timeout(pause) {
            Ok(Signal::Look) | Err(RecvTimeoutError::Timeout) => {}
            Ok(Signal::Stop) | Err(RecvTimeoutError::Disconnected) => return None,
        }
        pause = SELDOM;
        if let Some((use_, limits)) = look(memory.as_mut(), loading) {
            if let Some(limit) = limits.broken_by(use_) {
                let (scene, files) = loading.hungry();
                return Some((explain_memory(limit, &files), scene));
            }
            pause = limits.pause(use_);
        }
        if loading.is_reading() {
            pause = OFTEN;
        }
        let now = Instant::now();
        let scene = loading.shown();
        loading.tell_slow(now, |file| {
            let place = PathInProject::try_from(file.to_owned()).ok();
            link.tell(explain_slow().into_event(place, scene.clone()))
                .is_ok()
        });
        if let Some(Stuck { scene, files }) = loading.find_stuck(now) {
            return Some((explain_stuck(&files), scene));
        }
    }
}

/// Looks at the memory, and lets the files that wait for it ask again. They ask too when the
/// system does not tell, because they also wait for each other.
fn look(memory: Option<&mut Memory>, loading: &Loading) -> Option<(Use, Limits)> {
    loading.look_begins();
    let seen = memory.map(|memory| (memory.look(), memory.limits));
    loading.look_ends(seen.map_or(u64::MAX, |(use_, limits)| limits.room_for_files(use_)));
    seen
}

fn explain_memory(limit: u64, files: &[String]) -> Trouble {
    let limit = (limit >> 20_u32).to_string();
    let reads = match list(files) {
        names if names.is_empty() => String::new(),
        names => format!(" It was reading these files: {names}."),
    };
    let text = format!(
        "The engine took more than {limit} MiB of the memory of this computer, so it stopped \
         before the other programs suffer.{reads}"
    );
    let trouble = Trouble::new(ReasonCode::MemoryFull, text).with(&limit);
    add_names(trouble, files)
}

fn explain_slow() -> Trouble {
    let seconds = SLOW.as_secs().to_string();
    let text = format!(
        "The engine has read this file for {seconds} seconds and is not done. The rest of the \
         scene goes on without it."
    );
    Trouble::new(ReasonCode::FileTakesLong, text).with(&seconds)
}

fn explain_stuck(files: &[String]) -> Trouble {
    let text = format!(
        "The engine cannot stop reading files of an earlier scene, so it has to start again: {}.",
        list(files)
    );
    add_names(Trouble::new(ReasonCode::FileNeverEnds, text), files)
}

fn list(files: &[String]) -> String {
    let names: Vec<&str> = files.iter().map(String::as_str).take(MOST_NAMES).collect();
    names.join(", ")
}

fn add_names(trouble: Trouble, files: &[String]) -> Trouble {
    let names = files.iter().take(MOST_NAMES);
    names.fold(trouble, |trouble, name| trouble.with(name))
}

/// What the system says about memory.
struct Memory {
    system: System,
    engine: Pid,
    limits: Limits,
}

impl Memory {
    /// Returns nothing where the system does not tell. The engine then works without this net.
    fn new() -> Option<Self> {
        let mut system = System::new()
            .inspect_err(|error| warn!(%error, "the memory cannot be watched"))
            .ok()?;
        system.refresh_memory_specifics(MemoryRefreshKind::nothing().with_ram());
        let engine = Pid::from_u32(process::id());
        system.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[engine]),
            false,
            ProcessRefreshKind::nothing(),
        );
        // A container can have less than its computer. So can a part of the desktop, or a service,
        // which systemd limits by the group of the process.
        let container = system.cgroup_limits();
        let group = system
            .process(engine)
            .and_then(sysinfo::Process::cgroup_limits);
        let groups = [container, group].into_iter().flatten();
        let total = smallest(
            system.total_memory(),
            groups.map(|group| group.total_memory),
        );
        if total == 0 {
            warn!("the system does not say how much memory it has");
            return None;
        }
        let lower = env::var(LOWER).ok().and_then(|lower| lower.parse().ok());
        let limits = Limits::of(total, lower);
        info!(mebibytes = limits.most >> 20_u32, "the most memory");
        Some(Self {
            system,
            engine,
            limits,
        })
    }

    fn look(&mut self) -> Use {
        let engine = [self.engine];
        self.system
            .refresh_memory_specifics(MemoryRefreshKind::nothing().with_ram());
        self.system.refresh_processes_specifics(
            ProcessesToUpdate::Some(&engine),
            false,
            ProcessRefreshKind::nothing().with_memory(),
        );
        let process = self.system.process(self.engine);
        let total = self.system.total_memory();
        Use {
            engine: process.map_or(0, |process| process.memory().max(with_moved(process))),
            left: total.saturating_sub(self.system.used_memory()),
        }
    }
}

/// Returns the smallest memory of these. A system that does not know one says 0.
fn smallest(computer: u64, groups: impl Iterator<Item = u64>) -> u64 {
    groups.filter(|group| *group > 0).fold(computer, u64::min)
}

/// Returns the memory of this process with the part that is packed or on the disk.
///
/// A system that gets full moves memory away, and what is left in place then gets smaller while the
/// engine takes more and more. `sysinfo` has one number for this, on Windows only.
#[cfg(windows)]
fn with_moved(process: &sysinfo::Process) -> u64 {
    process.virtual_memory()
}

/// The same. The activity monitor of macOS shows this number.
#[cfg(target_os = "macos")]
fn with_moved(process: &sysinfo::Process) -> u64 {
    let engine = i32::try_from(process.pid().as_u32()).ok();
    let usage = engine.and_then(|engine| pidrusage::<RUsageInfoV2>(engine).ok());
    usage.map_or(0, |usage| usage.ri_phys_footprint)
}

/// The same.
#[cfg(not(any(windows, target_os = "macos")))]
fn with_moved(process: &sysinfo::Process) -> u64 {
    let file = format!("/proc/{}/status", process.pid());
    std::fs::read_to_string(file).map_or(0, |status| resident_and_swapped(&status))
}

/// Adds up the two numbers of Linux, which counts in KiB.
#[cfg(any(test, not(any(windows, target_os = "macos"))))]
fn resident_and_swapped(status: &str) -> u64 {
    let number = |name: &str| {
        let line = status.lines().find_map(|line| line.strip_prefix(name));
        let number = line.and_then(|line| line.split_whitespace().next());
        number.and_then(|number| number.parse::<u64>().ok())
    };
    let parts = ["VmRSS:", "VmSwap:"].into_iter().filter_map(number);
    parts.fold(0, u64::saturating_add).saturating_mul(1024)
}

/// How much memory the engine has, and how much the whole computer has left.
#[derive(Clone, Copy)]
struct Use {
    engine: u64,
    left: u64,
}

/// How much the engine may take.
#[derive(Clone, Copy)]
struct Limits {
    /// Half of the computer. The other half is for the system, the app, the tools of the user
    /// and the compiler, and a scene of a hundred thousand things takes less than 500 MiB.
    most: u64,
    /// A quarter of the computer, which counts when there is nearly none left for all.
    most_when_full: u64,
    /// A sixteenth of the computer. With less left, systems start to move memory to the disk.
    full: u64,
}

impl Limits {
    fn of(total: u64, lower: Option<u64>) -> Self {
        let lower = lower.map_or(u64::MAX, |lower| lower.saturating_mul(MEBIBYTE));
        Self {
            most: (total >> 1_u32).min(lower),
            most_when_full: (total >> 2_u32).min(lower),
            full: total >> 4_u32,
        }
    }

    /// Returns the limit that the engine is beyond.
    fn broken_by(self, now: Use) -> Option<u64> {
        if now.engine > self.most {
            return Some(self.most);
        }
        let is_full = now.left < self.full;
        (is_full && now.engine > self.most_when_full).then_some(self.most_when_full)
    }

    /// Returns how much more the engine may take before it reaches a limit.
    fn room(self, now: Use) -> u64 {
        let own = self.most.saturating_sub(now.engine);
        let until_full = now.left.saturating_sub(self.full);
        let until_quarter = self.most_when_full.saturating_sub(now.engine);
        own.min(until_full.max(until_quarter))
    }

    /// Returns how much more the files of a scene may take. An eighth of the limit stays free for
    /// what the engine needs meanwhile, such as for the graphics card.
    fn room_for_files(self, now: Use) -> u64 {
        self.room(now).saturating_sub(self.most >> 3_u32)
    }

    /// Returns how long the engine needs at least to reach a limit.
    fn pause(self, now: Use) -> Duration {
        let milliseconds = self.room(now).saturating_mul(1000).checked_div(FASTEST);
        Duration::from_millis(milliseconds.unwrap_or(0)).clamp(OFTEN, SELDOM)
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error;
    use std::fs;
    use std::hint::black_box;
    use std::path::Path;
    use std::pin::pin;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::task::{Context, Poll, Wake, Waker};
    use std::time::Instant;

    use bevy::asset::io::AssetReader as _;
    use wrensmith_project::ProjectRoot;

    use crate::scene::Files;

    use super::{
        Limits, MEBIBYTE, Memory, OFTEN, SELDOM, Use, look, resident_and_swapped, smallest,
    };

    const GIBIBYTE: u64 = 1024 * MEBIBYTE;

    fn uses(engine: u64, left: u64) -> Use {
        Use { engine, left }
    }

    #[test]
    fn the_engine_takes_half_of_the_computer_at_most() {
        let limits = Limits::of(16 * GIBIBYTE, None);
        let most = 8 * GIBIBYTE;
        assert_eq!(limits.broken_by(uses(most, 7 * GIBIBYTE)), None);
        let broken = limits.broken_by(uses(most + 1, 7 * GIBIBYTE));
        assert_eq!(broken, Some(most));
        // Other programs can fill the computer too, and that is no fault of a small engine.
        assert_eq!(limits.broken_by(uses(GIBIBYTE, 0)), None);
        let broken = limits.broken_by(uses(5 * GIBIBYTE, 0));
        assert_eq!(broken, Some(4 * GIBIBYTE));
        let lower = Limits::of(16 * GIBIBYTE, Some(100));
        assert!(lower.broken_by(uses(101 * MEBIBYTE, most)).is_some());
        let higher = Limits::of(16 * GIBIBYTE, Some(1_000_000));
        assert!(higher.broken_by(uses(most + 1, most)).is_some());
    }

    #[test]
    fn the_watch_looks_more_often_near_a_limit() {
        let limits = Limits::of(32 * GIBIBYTE, None);
        let free = 20 * GIBIBYTE;
        assert_eq!(limits.pause(uses(GIBIBYTE, free)), SELDOM);
        assert_eq!(limits.pause(uses(16 * GIBIBYTE, free)), OFTEN);
        assert_eq!(limits.pause(uses(9 * GIBIBYTE, GIBIBYTE)), OFTEN);
        let between = limits.pause(uses(12 * GIBIBYTE, free));
        assert!(between > OFTEN && between < SELDOM, "{between:?}");
    }

    #[test]
    fn files_get_what_is_left_but_for_an_eighth() {
        let limits = Limits::of(32 * GIBIBYTE, None);
        let room = |engine, left| limits.room_for_files(uses(engine * GIBIBYTE, left * GIBIBYTE));
        assert_eq!(room(1, 20), 13 * GIBIBYTE);
        assert_eq!(room(9, 5), GIBIBYTE, "the others leave little");
        assert_eq!(room(15, 20), 0);
    }

    #[test]
    fn files_do_not_wait_for_a_system_that_does_not_tell_its_memory() -> Result<(), Box<dyn Error>>
    {
        struct Woken(AtomicBool);
        impl Wake for Woken {
            fn wake(self: Arc<Self>) {
                self.0.store(true, Ordering::Relaxed);
            }
        }
        let folder = tempfile::tempdir()?;
        fs::create_dir_all(folder.path().join("assets"))?;
        fs::write(folder.path().join("assets/a.txt"), "text")?;
        let files = Files::default();
        files.open(ProjectRoot::open(folder.path())?);
        files.loading().look_ends(0);
        let woken = Arc::new(Woken(AtomicBool::new(false)));
        let waker = Waker::from(Arc::clone(&woken));
        let mut context = Context::from_waker(&waker);
        let mut reading = pin!(files.read(Path::new("a.txt")));
        assert!(reading.as_mut().poll(&mut context).is_pending());
        assert!(look(None, files.loading()).is_none());
        assert!(woken.0.load(Ordering::Relaxed), "nobody wakes it");
        let read = reading.as_mut().poll(&mut context);
        assert!(matches!(read, Poll::Ready(Ok(_))), "it still waits");
        Ok(())
    }

    #[test]
    fn the_smallest_group_around_the_engine_counts() {
        assert_eq!(smallest(16, [].into_iter()), 16);
        assert_eq!(smallest(16, [0, 32].into_iter()), 16);
        assert_eq!(smallest(16, [8, 4].into_iter()), 4);
    }

    #[test]
    fn what_linux_moved_to_the_disk_counts() {
        let status = "Name:\tengine\nVmRSS:\t    2048 kB\nVmSwap:\t    1024 kB\n";
        assert_eq!(resident_and_swapped(status), 3 * MEBIBYTE);
        assert_eq!(resident_and_swapped(""), 0);
    }

    /// The test starts itself once more, because other tests in this process take and give memory too.
    #[expect(clippy::disallowed_types, reason = "a test starts itself once more")]
    #[test]
    fn the_system_tells_about_this_process() {
        const INSIDE: &str = "WRENSMITH_TEST_MEMORY";
        if std::env::var_os(INSIDE).is_some() {
            return look_at_this_process();
        }
        let name = std::thread::current().name().expect("a test").to_owned();
        let program = std::env::current_exe().expect("this program");
        let ended = std::process::Command::new(program)
            .args([name.as_str(), "--exact"])
            .env(INSIDE, "")
            .output()
            .expect("a second process");
        let said = String::from_utf8_lossy(&ended.stdout);
        assert!(
            ended.status.success() && said.contains("1 passed"),
            "{said}{}",
            String::from_utf8_lossy(&ended.stderr)
        );
    }

    fn look_at_this_process() {
        let mut memory = Memory::new().expect("a system that tells");
        let own = memory.look();
        assert!(own.engine > MEBIBYTE, "{} bytes", own.engine);
        assert!(own.left > 0);
        let start = Instant::now();
        for _ in 0..100 {
            memory.look();
        }
        println!("100 looks took {:?}", start.elapsed());
        let before = memory.look().engine;
        // The compiler would leave out what nobody reads.
        let more = black_box(vec![1_u8; 100 * 1024 * 1024]);
        let grown = memory.look().engine.saturating_sub(before);
        drop(more);
        assert!(
            (80 * MEBIBYTE..120 * MEBIBYTE).contains(&grown),
            "{grown} bytes"
        );
    }
}
