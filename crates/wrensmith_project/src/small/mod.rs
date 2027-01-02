// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The small pictures of the files of a project, until one of these files changes.
//!
//! They stand in the folder for what can be made again at any time, and never in the project.

#[cfg(test)]
mod tests;

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use sha2::{Digest as _, Sha256};
use wrensmith_place::{ProjectRoot, readable};

use crate::folders::Folders;
use crate::save::{Access, SaveError, save};
use crate::stamp::Stamp;

/// The most bytes of all together. That is a few thousand pictures.
const MOST: u64 = 64 * 1024 * 1024;

/// The end of the names of our files.
const ENDING: &str = "small";

/// What is known about a file.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Small {
    /// The content of a PNG file.
    Picture(Vec<u8>),
    /// It ended the engine that drew it. The next try would do the same.
    EndedTheEngine,
}

/// The pictures that were made. Every call works with the disk, so make them in a background task.
#[derive(Clone, Debug)]
pub struct SmallPictures {
    folder: PathBuf,
    most: u64,
}

impl SmallPictures {
    /// Names the folder. This does not read it.
    #[must_use]
    pub fn new(folders: &Folders) -> Self {
        Self {
            folder: folders.cache().join("small-pictures"),
            most: MOST,
        }
    }

    /// Returns what is known about a file, or nothing when that is from before a change of it or of a file that belongs
    /// to it.
    #[must_use]
    pub fn find(&self, project: &ProjectRoot, file: &str, side: u32) -> Option<Small> {
        let place = self.place(project, file, side);
        let kept = fs::read(&place).ok()?;
        let (head, content) = split(&kept)?;
        let mut lines = head.lines();
        let (marks, kind) = (lines.next()?, lines.next()?);
        let files: Vec<&str> = lines.collect();
        if marks != marks_of(project, &files).digest {
            return None;
        }
        // The one that nobody needed for the longest time goes first. When this fails, it only goes earlier.
        let used = File::options().write(true).open(&place);
        drop(used.and_then(|used| used.set_modified(SystemTime::now())));
        match kind {
            "picture" => Some(Small::Picture(content.to_vec())),
            "ended" => Some(Small::EndedTheEngine),
            _ => None,
        }
    }

    /// Keeps what came of a file. `files` are all that belong to it, and `asked` is the moment before the first one was
    /// read. Returns false when one of them changed since or right before, because then nobody knows which content the
    /// picture shows.
    ///
    /// # Errors
    ///
    /// Returns an error when the picture cannot be saved.
    pub fn keep(
        &self,
        project: &ProjectRoot,
        (file, side): (&str, u32),
        files: &[&str],
        asked: SystemTime,
        what: &Small,
    ) -> Result<bool, SaveError> {
        let marks = marks_of(project, files);
        if !marks
            .stamps
            .iter()
            .flatten()
            .all(|stamp| stamp.is_settled(asked))
            || files.iter().any(|file| file.contains(['\n', '\r']))
        {
            return Ok(false);
        }
        let (kind, content) = match what {
            Small::Picture(png) => ("picture", png.as_slice()),
            Small::EndedTheEngine => ("ended", &[][..]),
        };
        let head = format!("{}\n{kind}\n{}\n\n", marks.digest, files.join("\n"));
        let place = self.place(project, file, side);
        save(
            &place,
            &[head.as_bytes(), content].concat(),
            Access::OnlyUser,
        )?;
        self.make_room();
        Ok(true)
    }

    fn place(&self, project: &ProjectRoot, file: &str, side: u32) -> PathBuf {
        let mut name = Sha256::new();
        // Another version of the app can draw in another way.
        name.update(env!("CARGO_PKG_VERSION"));
        name.update(project.folder().as_os_str().as_encoded_bytes());
        name.update([0]);
        name.update(file);
        name.update(side.to_le_bytes());
        self.folder.join(format!("{}.{ENDING}", hex(name)))
    }

    /// Throws the oldest away when all together are too large. What cannot be removed stays for the next time.
    fn make_room(&self) {
        let mut all = self.all().unwrap_or_default();
        let size = all
            .iter()
            .fold(0_u64, |size, one| size.saturating_add(one.1));
        if size <= self.most {
            return;
        }
        all.sort_unstable();
        // A quarter at once, so that this does not happen for each new one.
        let mut over = size.saturating_sub(self.most.saturating_sub(self.most >> 2_u32));
        for (_, size, place) in all {
            if over == 0 {
                return;
            }
            if fs::remove_file(place).is_ok() {
                over = over.saturating_sub(size);
            }
        }
    }

    fn all(&self) -> io::Result<Vec<(SystemTime, u64, PathBuf)>> {
        let mut all = Vec::new();
        for entry in fs::read_dir(&self.folder)? {
            let entry = entry?;
            let place = entry.path();
            if place.extension().is_some_and(|ending| ending == ENDING) {
                let about = entry.metadata()?;
                all.push((about.modified()?, about.len(), place));
            }
        }
        Ok(all)
    }
}

/// Divides a file of ours at its first empty line.
fn split(kept: &[u8]) -> Option<(&str, &[u8])> {
    let end = kept.windows(2).position(|two| two == b"\n\n")?;
    let (head, rest) = kept.split_at_checked(end)?;
    Some((str::from_utf8(head).ok()?, rest.get(2..)?))
}

/// What the system says about files without reading them.
struct Marks {
    stamps: Vec<Option<Stamp>>,
    digest: String,
}

/// A file that is missing counts too, because the picture changes when it comes.
fn marks_of(project: &ProjectRoot, files: &[&str]) -> Marks {
    let stamp = |file: &&str| {
        let place = project.resolve(Path::new(file)).ok()?;
        let place = readable(place.absolute());
        let found = fs::metadata(&place).ok()?;
        Some(Stamp::at(&place, &found))
    };
    let stamps: Vec<Option<Stamp>> = files.iter().map(stamp).collect();
    let digest = hex(Sha256::new().chain_update(format!("{stamps:?}")));
    Marks { stamps, digest }
}

fn hex(hash: Sha256) -> String {
    let hash = hash.finalize();
    // Half of it tells them apart too.
    let half = hash.first_chunk().copied().unwrap_or_default();
    format!("{:032x}", u128::from_be_bytes(half))
}
