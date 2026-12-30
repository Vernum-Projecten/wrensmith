// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;
use std::fs::Metadata;
use std::io;
use std::path::Path;

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Who may read, write and run something, in the nine bits of `chmod`.
///
/// Windows has the mark for read-only files only, and that takes away the right to write.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Rights(u32);

/// All that this can stand for. The other bits, such as the one that lets a program run as somebody
/// else, are neither kept nor given back.
const ALL: u32 = 0o777;

impl Rights {
    /// A folder that only the user can open.
    pub(crate) const PRIVATE_FOLDER: Self = Self(0o700);

    #[cfg(unix)]
    #[expect(clippy::unnecessary_wraps, reason = "Windows knows none for a folder")]
    pub(crate) fn of(found: &Metadata) -> Option<Self> {
        use std::os::unix::fs::PermissionsExt as _;
        Some(Self(found.permissions().mode() & ALL))
    }

    #[cfg(windows)]
    pub(crate) fn of(found: &Metadata) -> Option<Self> {
        let is_read_only = found.permissions().readonly();
        (!found.is_dir()).then_some(Self(if is_read_only { 0o444 } else { 0o666 }))
    }

    /// Only what both allow, and everything for the user, so that a restore can work in the folder.
    pub(crate) fn while_changing(self, other: Self) -> Self {
        Self(self.0 & other.0 | Self::PRIVATE_FOLDER.0)
    }

    /// Says whether the user can change the names in a folder.
    pub(crate) fn is_open(self) -> bool {
        self.0 & 0o300 == 0o300
    }

    /// Gives a file of ours these rights.
    #[cfg(unix)]
    pub(crate) fn give(self, at: &Path) -> io::Result<()> {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(at, std::fs::Permissions::from_mode(self.0))
    }

    #[cfg(windows)]
    pub(crate) fn give(self, at: &Path) -> io::Result<()> {
        let mut permissions = at.metadata()?.permissions();
        permissions.set_readonly(self.0 & 0o200 == 0);
        std::fs::set_permissions(at, permissions)
    }

    /// Gives a folder of the project these rights, and leaves its other bits.
    #[cfg(unix)]
    pub(crate) fn give_folder(self, at: &Path) -> io::Result<()> {
        use rustix::fs::{Mode, OFlags};
        use std::os::unix::fs::PermissionsExt as _;
        // A link could take its place, and would lead to a folder of somebody else.
        let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let folder = std::fs::File::from(rustix::fs::open(at, flags, Mode::empty())?);
        let others = folder.metadata()?.permissions().mode() & 0o7000;
        folder.set_permissions(std::fs::Permissions::from_mode(others | self.0))
    }

    #[cfg(windows)]
    #[expect(
        clippy::unnecessary_wraps,
        clippy::unused_self,
        reason = "a folder has rights on the other systems only"
    )]
    pub(crate) fn give_folder(self, _at: &Path) -> io::Result<()> {
        Ok(())
    }

    fn parse(text: &str) -> Option<Self> {
        let bits = u32::from_str_radix(text, 8).ok()?;
        (bits <= ALL).then_some(Self(bits))
    }
}

impl fmt::Display for Rights {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:03o}", self.0)
    }
}

impl Serialize for Rights {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Rights {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::parse(&text).ok_or_else(|| D::Error::custom("not the rights of a file"))
    }
}
