// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs::File;
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, SystemTime};

use tempfile::TempPath;
use wrensmith_project::{Links, Stamp, open_real_file};

use super::walk::why_not;
use super::{Place, Snapshot, Why};
use crate::contents::{Adding, Hash, LARGE, copied};
use crate::listing::Entry;
use crate::rights::Rights;
use crate::work::{Step, in_threads};
use crate::{StoreError, Work};

/// A file that another program writes gets this many chances to stand still, with these pauses in
/// milliseconds. A text that first shows after the longest one needs two more looks.
const PAUSES: [u64; 8] = [5, 20, 80, 160, 320, 640, 40, 40];

/// A file to read, or one whose content is known already.
#[derive(Debug)]
pub(super) struct Wanted {
    pub(super) path: PathBuf,
    pub(super) stamp: Stamp,
    pub(super) rights: Option<Rights>,
    pub(super) known: Option<Hash>,
}

/// What came of reading a file.
enum Got {
    Small(Vec<u8>),
    /// A copy in the store that has no name yet.
    Copied(TempPath),
    /// Nobody wants to keep it.
    OnlyHash,
}

struct Done {
    hash: Hash,
    size: u64,
    stamp: Stamp,
    got: Got,
}

/// Why a file was not read.
enum NotRead {
    LeftOut(Why),
    Failed(StoreError),
}

impl From<io::Error> for NotRead {
    fn from(error: io::Error) -> Self {
        Self::LeftOut(why_not(&error))
    }
}

/// Reads files in several threads, and puts what they hold in the snapshot.
pub(super) fn read(
    place: &Place<'_>,
    files: Vec<Wanted>,
    mut adding: Option<&mut Adding<'_>>,
    snapshot: &mut Snapshot,
    work: &Work<'_>,
) -> Result<(), StoreError> {
    let mut unread = Vec::new();
    for file in files {
        // The store can have lost a content since then, for example when somebody deleted a checkpoint.
        let known = file.known.filter(|hash| {
            adding
                .as_ref()
                .is_none_or(|adding| adding.has(*hash, file.stamp.size))
        });
        match known {
            Some(hash) => put(snapshot, &file, hash, file.stamp),
            None => unread.push(file),
        }
    }
    let total = u64::try_from(unread.len()).ok();
    let keeps = adding.is_some();
    let mut count = 0_u64;
    let read = |file: Wanted| {
        let done = read_file(place, &file, keeps, work);
        (file, done)
    };
    in_threads(unread.into_iter(), work, read, |(file, done)| {
        count = count.saturating_add(1);
        work.tell(Step::Reading, count, total);
        match done {
            Ok(done) => {
                if let Some(adding) = adding.as_deref_mut() {
                    match done.got {
                        Got::Small(bytes) => adding.add(done.hash, &bytes, work)?,
                        Got::Copied(copy) => adding.add_file(done.hash, done.size, copy, work)?,
                        Got::OnlyHash => {}
                    }
                }
                put(snapshot, &file, done.hash, done.stamp);
            }
            Err(NotRead::LeftOut(why)) => {
                snapshot.left_out.insert(file.path, why);
            }
            Err(NotRead::Failed(error)) => return Err(error),
        }
        Ok(())
    })?;
    work.check()
}

fn put(snapshot: &mut Snapshot, file: &Wanted, hash: Hash, stamp: Stamp) {
    let entry = Entry::File {
        hash,
        size: stamp.size,
        rights: file.rights,
    };
    snapshot.entries.insert(file.path.clone(), entry);
    snapshot.stamps.insert(file.path.clone(), stamp);
}

/// Reads a file, and again when it changed in the meantime.
///
/// A mix of two states would look like a whole file, so one that never stands still is left out.
fn read_file(
    place: &Place<'_>,
    file: &Wanted,
    keeps: bool,
    work: &Work<'_>,
) -> Result<Done, NotRead> {
    let full = place.root().join(&file.path);
    let mut before = None;
    for pause in PAUSES {
        let read = read_once(place, &full, keeps, work)?;
        let now = Stamp::at(&full, &full.symlink_metadata()?);
        if now == read.stamp && read.size == read.stamp.size {
            // Two changes in one moment have the same stamp, so a fresh file is read twice. Both can fall
            // into the moment in which a program emptied the file to save it, so that has to be over.
            let is_sure = place.now.is_none_or(|now| read.stamp.is_settled(now));
            let is_calm = !read.stamp.is_just_written(SystemTime::now());
            if is_sure || is_calm && before == Some(read.hash) {
                return Ok(read);
            }
            before = Some(read.hash);
            if !is_calm {
                thread::sleep(Duration::from_millis(pause));
            }
        } else {
            before = None;
            thread::sleep(Duration::from_millis(pause));
        }
        if !work.goes_on() {
            return Err(NotRead::Failed(StoreError::Stopped));
        }
    }
    Err(NotRead::LeftOut(Why::KeepsChanging))
}

fn read_once(
    place: &Place<'_>,
    full: &Path,
    keeps: bool,
    work: &Work<'_>,
) -> Result<Done, NotRead> {
    let stopped = || NotRead::Failed(StoreError::Stopped);
    let found = full.symlink_metadata()?;
    // Something else took its place. A link could lead out of the project.
    if found.is_symlink() || found.is_dir() {
        return Err(NotRead::LeftOut(Why::Unreadable));
    }
    let stamp = Stamp::at(full, &found);
    if stamp.size < LARGE {
        let mut bytes = Vec::new();
        open_real_file(full, Links::Refuse)?
            .take(LARGE)
            .read_to_end(&mut bytes)?;
        let size = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        // It can have grown past the limit since we looked.
        if size < LARGE {
            return Ok(Done {
                hash: Hash::of(&bytes),
                size,
                stamp,
                got: Got::Small(bytes),
            });
        }
    }
    if !keeps {
        let hash = Hash::reading(open_real_file(full, Links::Refuse)?, || work.goes_on())?;
        let (hash, size) = hash.ok_or_else(stopped)?;
        return Ok(Done {
            hash,
            size,
            stamp,
            got: Got::OnlyHash,
        });
    }
    // We read the copy, so it is the same content that the hash stands for.
    let copy = copied(place.store, full, || work.goes_on()).map_err(NotRead::Failed)??;
    let copy = copy.ok_or_else(stopped)?;
    let failed = |source| NotRead::Failed(StoreError::at(&copy, source));
    let read = File::open(&copy).map_err(failed)?;
    let hash = Hash::reading(read, || work.goes_on()).map_err(failed)?;
    let (hash, size) = hash.ok_or_else(stopped)?;
    Ok(Done {
        hash,
        size,
        stamp,
        got: Got::Copied(copy),
    })
}

#[cfg(test)]
#[expect(
    clippy::panic_in_result_fn,
    reason = "a test may fail with an assertion or with an error"
)]
mod tests {
    use std::fs;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::Instant;

    use wrensmith_project::ProjectRoot;
    use wrensmith_project::trust::OwnFolders;

    use super::*;

    /// Many programs empty a file before they write it, and several looks can fall in between.
    #[test]
    fn a_file_that_is_empty_while_it_is_saved_is_read_again()
    -> Result<(), Box<dyn std::error::Error>> {
        // The first is a usual save, and the next ones take about a tenth and half a second.
        fills_between(0, 1)?;
        fills_between(0, 3)?;
        fills_between(0, 4)?;
        // The text comes in the longest pause.
        fills_between(3, 5)
    }

    /// Lets a program save after each look, then empty the file after one, and fill it after another one.
    fn fills_between(empties: u32, fills: u32) -> Result<(), Box<dyn std::error::Error>> {
        const TEXT: &[u8] = b"the whole text";
        let around = tempfile::tempdir()?;
        let project = ProjectRoot::open(around.path())?;
        let rules = OwnFolders::default().ignore_rules(&project);
        let full = project.folder().join("scene");
        // A busy computer can need longer than the moment that a save may take, and then it says nothing.
        for _ in 0..100 {
            let moment = Mutex::new(Instant::now());
            fs::write(&full, "before")?;
            let looks = AtomicU32::new(0);
            let goes_on = || match looks.fetch_add(1, Ordering::Relaxed) {
                now if now == empties => {
                    let _empty = File::create(&full);
                    moment.lock().is_ok_and(|mut at| {
                        *at = Instant::now();
                        true
                    })
                }
                // Windows takes no notice when an empty file is emptied, so it has a text until then.
                now if now < empties => fs::write(&full, format!("before {now}")).is_ok(),
                now if now == fills => fs::write(&full, TEXT).is_ok(),
                _ => true,
            };
            let place = Place {
                project: &project,
                all: around.path(),
                store: around.path(),
                rules: &rules,
                now: Some(SystemTime::now()),
            };
            let file = Wanted {
                path: "scene".into(),
                stamp: Stamp::of(&full.metadata()?),
                rights: None,
                known: None,
            };
            let done = read_file(&place, &file, false, &Work::new(&|_| {}, &goes_on));
            let took = moment.lock().map_err(|_poisoned| "poisoned")?.elapsed();
            match done {
                Ok(done) if done.hash == Hash::of(TEXT) => return Ok(()),
                Ok(_) => assert!(took > Duration::from_millis(450), "empty after {took:?}"),
                Err(_) => return Err("it was not read".into()),
            }
        }
        Err("the computer is too slow for this".into())
    }
}
