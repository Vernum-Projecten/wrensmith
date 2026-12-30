// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs::{self, File};
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};

use tempfile::TempPath;

use super::{Place, Snapshot, Stamp, Why};
use crate::contents::{Adding, Hash, LARGE, copied};
use crate::listing::Entry;
use crate::work::{Step, in_threads};
use crate::{StoreError, Work};

/// A file that another program writes gets this many chances to stand still.
const TRIES: usize = 3;

/// A file to read, or one whose content is known already.
#[derive(Debug)]
pub(super) struct Wanted {
    pub(super) path: PathBuf,
    pub(super) stamp: Stamp,
    pub(super) executable: bool,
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
    Gone,
    Unreadable,
    Failed(StoreError),
}

impl From<io::Error> for NotRead {
    fn from(error: io::Error) -> Self {
        if error.kind() == io::ErrorKind::NotFound {
            Self::Gone
        } else {
            Self::Unreadable
        }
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
                        Got::Small(bytes) => adding.add(done.hash, &bytes)?,
                        Got::Copied(copy) => adding.add_file(done.hash, done.size, copy)?,
                        Got::OnlyHash => {}
                    }
                }
                put(snapshot, &file, done.hash, done.stamp);
            }
            Err(NotRead::Gone) => {}
            Err(NotRead::Unreadable) => {
                snapshot.left_out.insert(file.path, Why::Unreadable);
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
        executable: file.executable,
    };
    snapshot.entries.insert(file.path.clone(), entry);
    snapshot.stamps.insert(file.path.clone(), stamp);
}

/// Reads a file, and again when it changed in the meantime.
fn read_file(
    place: &Place<'_>,
    file: &Wanted,
    keeps: bool,
    work: &Work<'_>,
) -> Result<Done, NotRead> {
    let full = place.root.join(&file.path);
    let mut last = read_once(place, &full, keeps, work)?;
    for _ in 1..TRIES {
        let now = full.symlink_metadata()?;
        if Stamp::of(&now) == last.stamp && last.size == last.stamp.size {
            return Ok(last);
        }
        last = read_once(place, &full, keeps, work)?;
    }
    // It never stands still, such as a log. What we have is one moment of it, and its size is that of
    // what we have.
    last.stamp.size = last.size;
    Ok(last)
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
        return Err(NotRead::Unreadable);
    }
    let stamp = Stamp::of(&found);
    if stamp.size < LARGE {
        let mut bytes = Vec::new();
        File::open(full)?.take(LARGE).read_to_end(&mut bytes)?;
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
        let hash = Hash::reading(File::open(full)?, || work.goes_on())?;
        let (hash, size) = hash.ok_or_else(stopped)?;
        return Ok(Done {
            hash,
            size,
            stamp,
            got: Got::OnlyHash,
        });
    }
    // We read the copy, so it is the same content that the hash stands for.
    let copy = copied(place.store, full).map_err(NotRead::Failed)??;
    let failed = |source| NotRead::Failed(StoreError::at(&copy, source));
    let read = fs::File::open(&copy).map_err(failed)?;
    let hash = Hash::reading(read, || work.goes_on()).map_err(failed)?;
    let (hash, size) = hash.ok_or_else(stopped)?;
    Ok(Done {
        hash,
        size,
        stamp,
        got: Got::Copied(copy),
    })
}
