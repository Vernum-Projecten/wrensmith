// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Limits for files, before Bevy or the reader of scenes sees them.

use std::error::Error;
use std::fmt;
use std::io::{self, Read as _};
use std::path::Path;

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
    NoTree,
    Model { most: u64 },
    ModelMisfit { most: u64 },
    Picture { most: u64 },
    Side { longest: u32 },
}

impl Beyond {
    pub(super) fn find(error: &io::Error) -> Option<Self> {
        error.get_ref()?.downcast_ref().copied()
    }

    pub(super) fn explain(self) -> Trouble {
        let (code, value) = match self {
            Self::Size { most } => (ReasonCode::FileTooLarge, mebibytes(most)),
            Self::Depth { most } => (ReasonCode::ModelTooDeep, most.to_string()),
            Self::NoTree => return Trouble::new(ReasonCode::ModelNotATree, self.to_string()),
            Self::Model { most } | Self::ModelMisfit { most } => {
                (ReasonCode::ModelTooLarge, mebibytes(most))
            }
            Self::Picture { most } => (ReasonCode::PictureTooLarge, mebibytes(most)),
            Self::Side { longest } => (ReasonCode::PictureTooLong, longest.to_string()),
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
            Self::NoTree => f.write_str(
                "A part of this model stands in two places. In a glTF file each part has one.",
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
        }
    }
}

impl Error for Beyond {}

impl From<Beyond> for io::Error {
    fn from(beyond: Beyond) -> Self {
        let kind = match beyond {
            Beyond::Size { .. } => io::ErrorKind::FileTooLarge,
            _ => io::ErrorKind::InvalidData,
        };
        Self::new(kind, beyond)
    }
}

/// Reads a file, and stops when it is larger than the limit, also when it grows meanwhile.
pub(super) fn read_at_most(file: &Path, most: u64) -> io::Result<Vec<u8>> {
    let file = std::fs::File::open(file)?;
    if file.metadata()?.len() > most {
        return Err(Beyond::Size { most }.into());
    }
    let mut bytes = Vec::new();
    file.take(most.saturating_add(1)).read_to_end(&mut bytes)?;
    if u64::try_from(bytes.len()).is_ok_and(|length| length > most) {
        return Err(Beyond::Size { most }.into());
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
        assert_eq!(read_at_most(&file, 100)?.len(), 100);
        let refused = read_at_most(&file, 99).expect_err("it is too large");
        assert_eq!(Beyond::find(&refused), Some(Beyond::Size { most: 99 }));
        Ok(())
    }
}
