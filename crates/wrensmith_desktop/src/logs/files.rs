// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write as _};
use std::path::PathBuf;

use wrensmith_project::create_private_folder;

use super::LogOptions;
use crate::run::{RunId, files_of_runs, log_name};

/// The files of one run, of which only the last is written.
#[derive(Debug)]
pub(super) struct LogFiles {
    folder: PathBuf,
    run: RunId,
    /// The first line of each file.
    header: String,
    largest_file: u64,
    largest_total: u64,
    /// The number of the next file.
    next: u32,
    open: Option<Open>,
}

#[derive(Debug)]
struct Open {
    file: File,
    size: u64,
    /// The last line may be there in part, because the disk was full.
    torn: bool,
}

impl LogFiles {
    /// Names the files. Nothing is made before the first line.
    pub(super) fn new(folder: PathBuf, run: RunId, header: String, options: &LogOptions) -> Self {
        Self {
            folder,
            run,
            header,
            largest_file: options.largest_file,
            largest_total: options.largest_total,
            next: 1,
            open: None,
        }
    }

    /// Writes one line, in a new file when the current one is full.
    pub(super) fn write(&mut self, line: &str) -> io::Result<()> {
        let largest = self.largest_file;
        let has_room = |open: &Open| open.size.saturating_add(length(line)) <= largest;
        let mut open = match self.open.take().filter(has_room) {
            Some(open) => open,
            None => self.create()?,
        };
        let written = open.write(line);
        self.open = Some(open);
        written
    }

    fn create(&mut self) -> io::Result<Open> {
        create_private_folder(&self.folder)?;
        self.make_room()?;
        loop {
            let path = self.folder.join(log_name(&self.run, self.next));
            let mut options = OpenOptions::new();
            options.append(true).create_new(true);
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
            match options.open(path) {
                Ok(file) => {
                    self.next = self.next.saturating_add(1);
                    let mut open = Open {
                        file,
                        size: 0,
                        torn: false,
                    };
                    // On a full disk the line after this fails too and is reported. The file
                    // stays open, so a full disk does not get one more file for each line.
                    drop(open.write(&self.header));
                    return Ok(open);
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    self.next = self.next.checked_add(1).ok_or(error)?;
                }
                Err(error) => return Err(error),
            }
        }
    }

    /// Removes the oldest logs and reports until a full new file fits in the limit. Those of
    /// this run go last.
    fn make_room(&self) -> io::Result<()> {
        let mut files = files_of_runs(&self.folder)?;
        // The clock may have been wrong, so the names alone do not tell what is old.
        files.sort_by_key(|file| file.run == self.run);
        let mut total: u64 = files.iter().map(|file| file.size).sum();
        for file in files {
            if total.saturating_add(self.largest_file) <= self.largest_total {
                break;
            }
            // NOTE: our own design; another program may hold one old file on Windows, and the
            // next ones can still make room.
            if fs::remove_file(&file.path).is_ok() {
                total = total.saturating_sub(file.size);
            }
        }
        Ok(())
    }
}

impl Open {
    fn write(&mut self, line: &str) -> io::Result<()> {
        if self.torn {
            self.file.write_all(b"\n")?;
            self.size = self.size.saturating_add(1);
            self.torn = false;
        }
        let written = self.file.write_all(line.as_bytes());
        self.torn = written.is_err();
        self.size = self.size.saturating_add(length(line));
        written
    }
}

fn length(line: &str) -> u64 {
    u64::try_from(line.len()).unwrap_or(u64::MAX)
}
