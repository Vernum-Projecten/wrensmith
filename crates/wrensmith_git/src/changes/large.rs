// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{Content, LineOf, Part};

/// What Git has of a file that Git LFS keeps.
///
/// <https://github.com/git-lfs/git-lfs/blob/main/docs/spec.md#the-pointer>
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Pointer {
    /// The number of the content, with SHA-256.
    pub content: String,
    /// The size of the file, in bytes.
    pub bytes: u64,
}

impl Pointer {
    fn read(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        let version = lines.next()?.strip_prefix("version ")?;
        if !version.starts_with("https://git-lfs.github.com/spec/")
            && !version.starts_with("https://hawser.github.com/spec/")
        {
            return None;
        }
        let (mut content, mut bytes) = (None, None);
        for line in lines {
            match line.split_once(' ')? {
                ("oid", value) => content = value.strip_prefix("sha256:"),
                ("size", value) => bytes = value.parse().ok(),
                _ => {}
            }
        }
        let content = content.filter(|content| {
            content.len() == 64 && content.bytes().all(|byte| byte.is_ascii_hexdigit())
        })?;
        Some(Self {
            content: content.to_owned(),
            bytes: bytes?,
        })
    }
}

/// Finds out whether a change is one of a file in Git LFS, from the lines that Git shows for it.
///
/// A note of Git LFS is so short that all of it stands in one part.
pub(super) fn pointers(parts: &[Part], has_old: bool, has_new: bool) -> Option<Content> {
    let [part] = parts else {
        return None;
    };
    let version = |not: LineOf| {
        let lines = part.lines.iter().filter(|line| line.of != not);
        let bytes: Vec<u8> = lines.flat_map(|line| line.bytes.iter().copied()).collect();
        Pointer::read(&String::from_utf8_lossy(&bytes))
    };
    let old = has_old.then(|| version(LineOf::New)).flatten();
    let new = has_new.then(|| version(LineOf::Old)).flatten();
    let is_all = part.before == 0 && part.before_new == 0;
    (is_all && (new.is_some() || old.is_some() && !has_new)).then_some(Content::Lfs { old, new })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_of_git_lfs_is_read() {
        let content = "4d7a214614ab2935c943f9e0ff69d22eadbb8f32b1258daaa5e2ca24d17e2393";
        let note = format!(
            "version https://git-lfs.github.com/spec/v1\noid sha256:{content}\nsize 12345\n"
        );
        let expected = Pointer {
            content: content.to_owned(),
            bytes: 12_345,
        };
        assert_eq!(Pointer::read(&note), Some(expected));
        for text in [
            "",
            "version 1\n",
            "version https://git-lfs.github.com/spec/v1\nsize 1\n",
            "version https://git-lfs.github.com/spec/v1\noid sha256:12\nsize 1\n",
        ] {
            assert_eq!(Pointer::read(text), None, "{text}");
        }
    }
}
