// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Limits for files, before Bevy or the reader of scenes sees them.

use std::error::Error;
use std::fmt;
use std::io::{self, Read as _};
use std::path::Path;

use serde::Deserialize;
use wrensmith_link::message::ReasonCode;

use crate::trouble::Trouble;

/// The largest scene, 16 MiB. That is more than fifty thousand things, and the reader needs many
/// times the memory of the file.
pub(super) const LARGEST_SCENE: u64 = 16 * 1024 * 1024;

/// The largest other file, 2 GiB. The largest picture that a graphics card takes, 16384 by 16384
/// with 8 bytes for a pixel, is as large.
pub(super) const LARGEST_FILE: u64 = 2 * 1024 * 1024 * 1024;

/// The deepest that the parts of a model stand inside each other. Bevy calls itself for each one.
const DEEPEST: usize = 256;

/// A file goes beyond a limit. It stands inside an [`io::Error`].
#[derive(Clone, Copy, Debug)]
pub(super) enum Beyond {
    Size { mebibytes: u64 },
    Depth,
}

impl Beyond {
    pub(super) fn find(error: &io::Error) -> Option<Self> {
        error.get_ref()?.downcast_ref().copied()
    }

    pub(super) fn explain(self) -> Trouble {
        match self {
            Self::Size { mebibytes } => Trouble::new(ReasonCode::FileTooLarge, self.to_string())
                .with(&mebibytes.to_string()),
            Self::Depth => {
                Trouble::new(ReasonCode::ModelTooDeep, self.to_string()).with(&DEEPEST.to_string())
            }
        }
    }
}

impl fmt::Display for Beyond {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Size { mebibytes } => write!(f, "The file is larger than {mebibytes} MiB."),
            Self::Depth => write!(
                f,
                "The parts of this model stand more than {DEEPEST} deep inside each other."
            ),
        }
    }
}

impl Error for Beyond {}

/// Reads a file, and stops when it is larger than the limit, also when it grows meanwhile.
pub(super) fn read_at_most(file: &Path, limit: u64) -> io::Result<Vec<u8>> {
    let file = std::fs::File::open(file)?;
    let too_large = || {
        let mebibytes = limit >> 20_u32;
        io::Error::new(io::ErrorKind::FileTooLarge, Beyond::Size { mebibytes })
    };
    if file.metadata()?.len() > limit {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    file.take(limit.saturating_add(1)).read_to_end(&mut bytes)?;
    if u64::try_from(bytes.len()).is_ok_and(|length| length > limit) {
        return Err(too_large());
    }
    Ok(bytes)
}

/// What a model says about its parts. It leaves out everything else.
#[derive(Deserialize)]
struct Model {
    #[serde(default)]
    nodes: Vec<Node>,
}

#[derive(Deserialize)]
struct Node {
    #[serde(default)]
    children: Vec<usize>,
}

/// Refuses a model whose parts stand too deep inside each other.
///
/// Every file comes here, because the settings beside it can call any file a model. What is no
/// model, or a broken one, is for its reader to judge.
pub(super) fn check_model(bytes: &[u8]) -> io::Result<()> {
    let Some(text) = text_of_model(bytes) else {
        return Ok(());
    };
    let Ok(model) = serde_json::from_slice::<Model>(text) else {
        return Ok(());
    };
    // Each step goes one level down from all of them, so what is left has as many above it.
    let mut level: Vec<bool> = vec![true; model.nodes.len()];
    for _ in 0..DEEPEST {
        let mut below = vec![false; model.nodes.len()];
        let mut is_empty = true;
        for (node, _) in model.nodes.iter().zip(&level).filter(|(_, here)| **here) {
            for child in &node.children {
                if let Some(child) = below.get_mut(*child) {
                    *child = true;
                    is_empty = false;
                }
            }
        }
        if is_empty {
            return Ok(());
        }
        level = below;
    }
    Err(io::Error::new(io::ErrorKind::InvalidData, Beyond::Depth))
}

/// Returns the text of a glTF file, which is the first part of a `.glb` file.
fn text_of_model(bytes: &[u8]) -> Option<&[u8]> {
    const HEADER: usize = 12;
    if let Some(rest) = bytes.strip_prefix(b"glTF") {
        let part = rest.get(HEADER - 4..)?;
        let (length, part) = part.split_first_chunk::<4>()?;
        let length = usize::try_from(u32::from_le_bytes(*length)).ok()?;
        return part.strip_prefix(b"JSON")?.get(..length);
    }
    let text = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    (text.trim_ascii_start().first() == Some(&b'{')).then_some(text)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::ErrorKind;

    use super::{DEEPEST, check_model, read_at_most};

    fn chain(length: usize) -> String {
        let nodes: Vec<String> = (1..length)
            .map(|node| format!("{{\"children\":[{node}]}}"))
            .chain(["{}".to_owned()])
            .collect();
        format!("{{\"nodes\":[{}]}}", nodes.join(","))
    }

    #[test]
    fn a_model_may_go_deep_but_not_for_ever() {
        assert!(check_model(chain(DEEPEST).as_bytes()).is_ok());
        assert!(check_model(chain(DEEPEST + 1).as_bytes()).is_err());
        assert!(
            check_model(b"{\"nodes\":[{\"children\":[0]}]}").is_err(),
            "a circle"
        );
        let text = chain(DEEPEST + 1);
        let mut binary = b"glTF\x02\0\0\0\0\0\0\0".to_vec();
        binary.extend(u32::try_from(text.len()).expect("short").to_le_bytes());
        binary.extend(b"JSON");
        binary.extend(text.as_bytes());
        assert!(check_model(&binary).is_err());
        assert!(
            check_model(b"glTF\x02").is_ok(),
            "its reader says what is wrong"
        );
        assert!(check_model(b"\x89PNG").is_ok());
        assert!(check_model(b"{\"nodes\": 3}").is_ok());
    }

    #[test]
    fn a_file_is_read_up_to_its_limit() -> std::io::Result<()> {
        let folder = tempfile::tempdir()?;
        let file = folder.path().join("a");
        fs::write(&file, [7; 100])?;
        assert_eq!(read_at_most(&file, 100)?.len(), 100);
        let refused = read_at_most(&file, 99).map_err(|error| error.kind());
        assert_eq!(refused, Err(ErrorKind::FileTooLarge));
        Ok(())
    }
}
