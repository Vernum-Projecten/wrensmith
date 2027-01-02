// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Asks whether the projects of the list are still there.
//!
//! A network drive that is away can hold a question for minutes, and nothing ends it earlier. So
//! these questions have a few threads of their own, and one disk never gets more than one. The
//! background threads of GPUI stay free, and the projects on other disks get their answer.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::thread;

#[cfg(target_os = "linux")]
use gpui_kit::AppContext;
use gpui_kit::{App, Context, Task};
#[cfg(target_os = "macos")]
use wrensmith_build::disks_of_macos;
use wrensmith_project::recent::{ProjectPlace, RecentProject};

use super::{Projects, Recent};
use crate::tasks;
#[cfg(target_os = "macos")]
use crate::tools;

/// So many disks are asked at once.
const THREADS: usize = 4;

type Ask = Arc<dyn Fn(&RecentProject) -> ProjectPlace + Send + Sync>;

/// The questions that are open, and those that wait. A disk is the folder where it appears.
pub(super) struct Places {
    waiting: BTreeMap<PathBuf, Vec<RecentProject>>,
    asked: BTreeSet<PathBuf>,
    ask: Ask,
}

impl Default for Places {
    fn default() -> Self {
        Self {
            waiting: BTreeMap::new(),
            asked: BTreeSet::new(),
            ask: Arc::new(RecentProject::place),
        }
    }
}

impl Projects {
    /// Asks again where each project of the list is.
    pub(super) fn ask_for_places(&mut self, cx: &mut Context<Self>) {
        let Recent::Known(entries) = &self.recent else {
            return;
        };
        let projects: Vec<_> = entries.iter().map(|entry| entry.project.clone()).collect();
        let disks = disks(cx);
        let task = cx.spawn(async move |this, cx| {
            let sorted = by_disk(projects, &disks.await);
            // Fails when the app ends.
            drop(this.update(cx, |this, cx| {
                // A disk that is asked now gets the new questions afterwards.
                this.places.waiting = sorted;
                this.ask_the_next_disks(cx);
            }));
        });
        tasks::keep(task, cx);
    }

    fn ask_the_next_disks(&mut self, cx: &Context<Self>) {
        while self.places.asked.len() < THREADS {
            let places = &mut self.places;
            let mut waiting = places.waiting.keys();
            let Some(disk) = waiting.find(|disk| !places.asked.contains(*disk)).cloned() else {
                return;
            };
            let Some(projects) = places.waiting.remove(&disk) else {
                return;
            };
            let ask = Arc::clone(&places.ask);
            let (answers, answered) = async_channel::bounded(projects.len().max(1));
            let thread = thread::Builder::new().name("places".into());
            let started = thread.spawn(move || {
                for project in projects {
                    let place = ask(&project);
                    if answers.send_blocking((project, place)).is_err() {
                        return;
                    }
                }
            });
            if let Err(error) = started {
                // The projects stay in the list without a word about their place.
                tracing::warn!(%error, "nobody can look where the projects are");
                return;
            }
            places.asked.insert(disk.clone());
            cx.spawn(async move |this, cx| {
                while let Ok((project, place)) = answered.recv().await {
                    let set = this.update(cx, |this, cx| {
                        this.set_place(project.folder.raw(), place, cx);
                    });
                    if set.is_err() {
                        return;
                    }
                }
                // Fails when the app ends.
                drop(this.update(cx, |this, cx| {
                    this.places.asked.remove(&disk);
                    this.ask_the_next_disks(cx);
                }));
            })
            .detach();
        }
    }
}

fn by_disk(
    projects: Vec<RecentProject>,
    disks: &[PathBuf],
) -> BTreeMap<PathBuf, Vec<RecentProject>> {
    let mut sorted: BTreeMap<PathBuf, Vec<RecentProject>> = BTreeMap::new();
    for project in projects {
        let disk = disk_of(project.folder.raw(), disks);
        sorted.entry(disk).or_default().push(project);
    }
    sorted
}

/// Returns the folder where the disk of a path appears, by the text of the path alone.
fn disk_of(path: &Path, disks: &[PathBuf]) -> PathBuf {
    if let Some(drive @ Component::Prefix(_)) = path.components().next() {
        return drive.as_os_str().into();
    }
    let above = disks.iter().filter(|disk| path.starts_with(disk));
    let deepest = above.max_by_key(|disk| disk.components().count());
    deepest.cloned().unwrap_or_default()
}

/// Returns the folders where disks appear. The system tells it without asking a disk.
///
/// <https://man7.org/linux/man-pages/man5/proc_pid_mounts.5.html>
#[cfg(target_os = "linux")]
fn disks(cx: &App) -> Task<Vec<PathBuf>> {
    cx.background_spawn(async {
        let mounts = std::fs::read_to_string("/proc/self/mounts").unwrap_or_default();
        in_mounts(&mounts)
    })
}

/// Returns the folders where disks appear. Without an answer of macOS, those in its usual place
/// count.
#[cfg(target_os = "macos")]
fn disks(cx: &App) -> Task<Vec<PathBuf>> {
    let (programs, places) = (tools::programs(cx), tools::places(cx));
    cx.spawn(async move |cx| {
        let known = programs.await.zip(places);
        let ask = move || {
            let listed = known.and_then(|(programs, places)| disks_of_macos(&programs, &places));
            listed.unwrap_or_else(|| {
                let volumes = Path::new("/Volumes").read_dir();
                let names = volumes.into_iter().flatten().flatten();
                names.map(|volume| volume.path()).collect()
            })
        };
        cx.update(|cx| tasks::on_own_thread("disks", ask, cx)).await
    })
}

/// Windows says the disk in the path itself.
#[cfg(windows)]
fn disks(_: &App) -> Task<Vec<PathBuf>> {
    Task::ready(Vec::new())
}

#[cfg(any(target_os = "linux", test))]
fn in_mounts(mounts: &str) -> Vec<PathBuf> {
    let folders = mounts.lines().filter_map(|line| line.split(' ').nth(1));
    // The system writes these four signs as numbers.
    let plain = folders.map(|folder| {
        folder
            .replace("\\040", " ")
            .replace("\\011", "\t")
            .replace("\\012", "\n")
            .replace("\\134", "\\")
    });
    plain.map(PathBuf::from).collect()
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex, mpsc};
    use std::time::{Duration, Instant};

    use gpui_kit::TestAppContext;
    use wrensmith_project::Foreign;
    use wrensmith_project::recent::{ProjectPlace, RecentProject};

    use super::{THREADS, by_disk, disk_of, in_mounts};
    use crate::projects::{self, Recent};

    fn project(folder: &str) -> RecentProject {
        RecentProject {
            folder: Foreign::from(PathBuf::from(folder)),
            name: Foreign::default(),
            package: Foreign::default(),
            opened: None,
            is_made_here: false,
        }
    }

    #[test]
    fn the_deepest_disk_above_a_folder_counts() {
        let mounts = "/dev/sda1 / ext4 rw 0 0\nnas:/x /home/ann/my\\040server nfs4 rw 0 0\n";
        let disks = in_mounts(mounts);
        for (folder, disk) in [
            ("/home/ann/my server/game", "/home/ann/my server"),
            ("/home/ann/my servers/game", "/"),
            ("/srv/game", "/"),
        ] {
            assert_eq!(disk_of(Path::new(folder), &disks), Path::new(disk));
        }
    }

    /// Twenty projects on a drive that never answers, and one on each of two others.
    #[gpui_kit::test]
    fn a_disk_that_does_not_answer_holds_up_no_other(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let (let_go, waits) = mpsc::channel::<()>();
        let waits = Mutex::new(waits);
        let asked = Arc::new(Mutex::new(Vec::new()));
        let told = Arc::clone(&asked);
        cx.update(crate::start);
        let projects = cx.update(|cx| {
            let projects = projects::the(cx);
            projects.update(cx, |projects, cx| {
                projects.places.ask = Arc::new(move |project| {
                    let folder = project.folder.raw().clone();
                    told.lock().unwrap().push(folder.clone());
                    if folder.starts_with("/dead") {
                        // It ends when the test lets go.
                        assert!(waits.lock().unwrap().recv().is_err());
                    }
                    ProjectPlace::Present
                });
                let dead = (0..20).map(|number| project(&format!("/dead/{number}")));
                let all: Vec<_> = dead.chain([project("/a/x"), project("/b/y")]).collect();
                let disks = ["/dead", "/a", "/b"].map(PathBuf::from);
                projects.places.waiting = by_disk(all.clone(), &disks);
                projects.show(all, cx);
                projects.ask_the_next_disks(cx);
            });
            projects
        });
        let end = Instant::now() + Duration::from_secs(30);
        loop {
            cx.run_until_parked();
            let known = projects.read_with(cx, |projects, _| match projects.recent() {
                Recent::Known(entries) => entries
                    .iter()
                    .filter(|entry| entry.place.is_some())
                    .map(|entry| entry.project.folder.raw().clone())
                    .collect(),
                _ => Vec::new(),
            });
            // The thread for the dead disk can begin later than the others end.
            let is_stuck = asked
                .lock()
                .unwrap()
                .iter()
                .any(|it| it.starts_with("/dead"));
            if is_stuck && known == ["/a/x", "/b/y"].map(PathBuf::from) {
                break;
            }
            assert!(Instant::now() < end, "only {known:?}");
            std::thread::yield_now();
        }
        let asked = asked.lock().unwrap().clone();
        let dead = asked.iter().filter(|folder| folder.starts_with("/dead"));
        assert_eq!(dead.count(), 1, "one question at a time for a disk");
        assert!(asked.len() <= THREADS);
        drop(let_go);
    }
}
