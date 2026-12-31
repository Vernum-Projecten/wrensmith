// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Limits for files, before Bevy or the reader of scenes sees them.

use std::error::Error;
use std::fmt;
use std::fs::File;
use std::io::{self, Read};

use wrensmith_link::message::ReasonCode;

use crate::trouble::Trouble;

/// The largest scene, 16 MiB. That is more than fifty thousand things, and the reader needs many
/// times the memory of the file.
pub(super) const LARGEST_SCENE: u64 = 16 * MEBIBYTE;

/// The largest other file, 2 GiB, and the most that one picture unpacks to. The largest picture
/// that a graphics card takes, 16384 by 16384 with 8 bytes for a pixel, is as large.
pub(super) const LARGEST_FILE: u64 = 2048 * MEBIBYTE;

pub(super) const MEBIBYTE: u64 = 1024 * 1024;

/// A file goes beyond a limit. It stands inside an [`io::Error`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Beyond {
    Size { most: u64 },
    Depth { most: usize },
    Circle,
    Parts { parts: u64, most: u64 },
    Model { most: u64 },
    ModelMisfit { most: u64 },
    Picture { most: u64 },
    Side { longest: u32 },
    Memory { needs: u64 },
    NotWanted,
}

impl Beyond {
    pub(super) fn find(error: &io::Error) -> Option<Self> {
        error.get_ref()?.downcast_ref().copied()
    }

    pub(super) fn explain(self) -> Trouble {
        let (code, value) = match self {
            Self::Size { most } => (ReasonCode::FileTooLarge, mebibytes(most)),
            Self::Depth { most } => (ReasonCode::ModelTooDeep, most.to_string()),
            Self::Circle => return Trouble::new(ReasonCode::ModelNotATree, self.to_string()),
            Self::Parts { parts, most } => {
                let trouble = Trouble::new(ReasonCode::ModelTooManyParts, self.to_string());
                return trouble.with(&parts.to_string()).with(&most.to_string());
            }
            Self::Model { most } | Self::ModelMisfit { most } => {
                (ReasonCode::ModelTooLarge, mebibytes(most))
            }
            Self::Picture { most } => (ReasonCode::PictureTooLarge, mebibytes(most)),
            Self::Side { longest } => (ReasonCode::PictureTooLong, longest.to_string()),
            Self::Memory { needs } => (ReasonCode::NoMemoryForFile, mebibytes(needs)),
            Self::NotWanted => return Trouble::new(ReasonCode::FileRefused, self.to_string()),
        };
        Trouble::new(code, self.to_string()).with(&value)
    }
}

fn mebibytes(bytes: u64) -> String {
    (bytes >> 20_u32).to_string()
}

impl fmt::Display for Beyond {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Size { most } => write!(f, "The file is larger than {} MiB.", mebibytes(*most)),
            Self::Depth { most } => write!(
                f,
                "The parts of this model stand more than {most} deep inside each other."
            ),
            Self::Circle => f.write_str("A part of this model stands inside itself."),
            Self::Parts { parts, most } => write!(
                f,
                "This model makes {parts} parts, because some of them have many places. The \
                 engine takes {most} at most."
            ),
            Self::Model { most } => write!(
                f,
                "This model unpacks to more than {} MiB.",
                mebibytes(*most)
            ),
            Self::ModelMisfit { .. } => {
                f.write_str("This model counts more values than its data holds.")
            }
            Self::Picture { most } => write!(
                f,
                "This picture unpacks to more than {} MiB.",
                mebibytes(*most)
            ),
            Self::Side { longest } => write!(
                f,
                "A side of this picture is longer than {longest}, the most that this graphics \
                 card takes."
            ),
            Self::Memory { needs } => write!(
                f,
                "It needs about {} MiB of memory, and the engine may not take so much more.",
                mebibytes(*needs)
            ),
            Self::NotWanted => f.write_str("Its scene is closed."),
        }
    }
}

impl Error for Beyond {}

impl From<Beyond> for io::Error {
    fn from(beyond: Beyond) -> Self {
        let kind = match beyond {
            Beyond::Size { .. } => io::ErrorKind::FileTooLarge,
            Beyond::Memory { .. } => io::ErrorKind::OutOfMemory,
            _ => io::ErrorKind::InvalidData,
        };
        Self::new(kind, beyond)
    }
}

/// Reads a file, and stops when it is larger than the limit, also when it grows meanwhile. Calls
/// `moves` after each part of a mebibyte.
pub(super) fn read_at_most(
    mut file: File,
    most: u64,
    mut moves: impl FnMut(),
) -> io::Result<Vec<u8>> {
    let length = file.metadata()?.len();
    if length > most {
        return Err(Beyond::Size { most }.into());
    }
    let mut bytes = Vec::new();
    // All at once, because a list that grows is there twice for a moment.
    bytes.try_reserve_exact(usize::try_from(length).unwrap_or(usize::MAX))?;
    while Read::by_ref(&mut file)
        .take(MEBIBYTE)
        .read_to_end(&mut bytes)?
        > 0
    {
        moves();
        if u64::try_from(bytes.len()).is_ok_and(|length| length > most) {
            return Err(Beyond::Size { most }.into());
        }
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::{Beyond, read_at_most};

    #[test]
    fn a_file_is_read_up_to_its_limit() -> std::io::Result<()> {
        let folder = tempfile::tempdir()?;
        let file = folder.path().join("a");
        fs::write(&file, [7; 100])?;
        assert_eq!(read_at_most(fs::File::open(&file)?, 100, || {})?.len(), 100);
        let refused = read_at_most(fs::File::open(&file)?, 99, || {}).expect_err("it is too large");
        assert_eq!(Beyond::find(&refused), Some(Beyond::Size { most: 99 }));
        fs::write(&file, vec![7; 2_500_000])?;
        let mut parts = 0;
        assert_eq!(
            read_at_most(fs::File::open(&file)?, 3_000_000, || parts += 1)?.len(),
            2_500_000
        );
        assert_eq!(
            parts, 3,
            "the watch sees that a slow disk still gives something"
        );
        Ok(())
    }
}
