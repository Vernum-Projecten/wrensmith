// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Keeps us away from other computers that a project names.
//!
//! On Windows a link can lead to `\\\\server\\share`. Only looking whether that exists already
//! contacts the server, and Windows can sign the user in there.
//!
//! The other systems reach another computer through a folder that the user connected before.

use std::path::Path;

/// Says whether a link on the way to `path` leads to another computer. It touches none of them.
///
/// `known` is a folder that was opened already, and `path` starts with it.
#[cfg(not(windows))]
#[must_use]
pub const fn leads_to_another_computer(_known: &Path, _path: &Path) -> bool {
    false
}

/// Says whether a link on the way to `path` leads to another computer. It touches none of them.
///
/// `known` is a folder that was opened already, and `path` starts with it.
#[cfg(windows)]
#[must_use]
pub fn leads_to_another_computer(known: &Path, path: &Path) -> bool {
    use std::ffi::OsString;
    use std::path::{Component, PathBuf, Prefix};

    /// Windows itself gives up after 63 links.
    const MOST_LINKS: usize = 63;

    let own = known.components().next();
    let is_far = |prefix: Component<'_>| {
        let far = matches!(
            prefix,
            Component::Prefix(prefix)
                if matches!(
                    prefix.kind(),
                    Prefix::UNC(..) | Prefix::VerbatimUNC(..) | Prefix::DeviceNS(..)
                )
        );
        // A project on a share may use that share.
        far && Some(prefix) != own
    };
    if path.components().next().is_some_and(is_far) {
        return true;
    }
    let (mut place, rest) = match path.strip_prefix(known) {
        Ok(rest) => (known.to_owned(), rest),
        Err(_elsewhere) => (PathBuf::new(), path),
    };
    let names = |path: &Path| -> Vec<OsString> {
        let parts = path.components().rev();
        parts.map(|part| part.as_os_str().to_owned()).collect()
    };
    let mut waiting = names(rest);
    let mut links = 0_usize;
    while let Some(name) = waiting.pop() {
        if name == ".." {
            place.pop();
            continue;
        }
        place.push(name);
        let Ok(target) = place.read_link() else {
            continue;
        };
        links = links.saturating_add(1);
        if links > MOST_LINKS || target.components().next().is_some_and(is_far) {
            return true;
        }
        // A full target takes the place of everything, and a relative one starts beside the link.
        place.pop();
        waiting.extend(names(&target));
    }
    false
}

#[cfg(all(test, windows))]
#[expect(
    clippy::panic_in_result_fn,
    reason = "a test uses `?` for its setup and an assertion for its answer"
)]
mod tests {
    use super::*;

    #[test]
    fn a_link_to_a_server_is_noticed_without_going_there() -> std::io::Result<()> {
        use std::os::windows::fs::{symlink_dir, symlink_file};
        let around = tempfile::tempdir()?;
        let known = around.path().canonicalize()?;
        std::fs::create_dir_all(known.join("inside"))?;
        symlink_file(r"\\nobody.invalid\share\config", known.join("file"))?;
        symlink_dir(r"\\nobody.invalid\share", known.join("inside/folder"))?;
        symlink_dir("inside", known.join("way"))?;
        for far in ["file", "inside/folder/config", "way/folder/config"] {
            assert!(leads_to_another_computer(&known, &known.join(far)), "{far}");
        }
        for near in ["inside", "way", "way/missing", "missing"] {
            assert!(
                !leads_to_another_computer(&known, &known.join(near)),
                "{near}"
            );
        }
        let server = Path::new(r"\\nobody.invalid\share\config");
        assert!(leads_to_another_computer(&known, server));
        Ok(())
    }
}
