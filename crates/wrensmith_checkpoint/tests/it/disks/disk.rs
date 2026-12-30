// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Makes a real disk in a file, with the tools of each system.
//!
//! - macOS: `hdiutil`, which needs no rights. macOS 27 asks for `diskutil image`, and the computers of
//!   GitHub have macOS 26, where `hdiutil` is not deprecated yet
//! - Linux: `mkfs`, and `mount` through `sudo`, because only the administrator connects a disk
//! - Windows: `diskpart`, which only an administrator may start

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use crate::support::Answer;

/// How the disk keeps its files.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Kind {
    Fat,
    ExFat,
    /// The older one of macOS, which keeps the time in whole seconds.
    #[cfg(target_os = "macos")]
    Hfs,
    /// The usual one of the system.
    Usual,
}

impl Kind {
    /// The kinds that keep the time of a change in coarse steps.
    pub(super) const COARSE: &[Self] = &[
        Self::Fat,
        Self::ExFat,
        #[cfg(target_os = "macos")]
        Self::Hfs,
    ];

    /// The kinds whose first folder has the same number on each disk.
    pub(super) const UNSURE: &[Self] = &[Self::Fat, Self::ExFat];

    #[cfg(target_os = "macos")]
    const fn name(self) -> &'static str {
        match self {
            Self::Fat => "MS-DOS",
            Self::ExFat => "ExFAT",
            Self::Hfs => "HFS+",
            Self::Usual => "APFS",
        }
    }

    #[cfg(target_os = "linux")]
    const fn name(self) -> &'static str {
        match self {
            Self::Fat => "vfat",
            Self::ExFat => "exfat",
            Self::Usual => "ext4",
        }
    }

    #[cfg(windows)]
    const fn name(self) -> &'static str {
        match self {
            Self::Fat => "fat32",
            Self::ExFat => "exfat",
            Self::Usual => "ntfs",
        }
    }
}

/// A disk that is connected at a folder, until it is dropped or taken away.
pub(super) struct Disk {
    #[cfg_attr(windows, expect(dead_code, reason = "nobody asks for it there"))]
    kind: Kind,
    image: PathBuf,
    pub(super) at: PathBuf,
}

#[expect(clippy::disallowed_types, reason = "only the system makes disks")]
fn run(program: &str, arguments: &[&OsStr]) -> Answer {
    let done = std::process::Command::new(program)
        .args(arguments)
        .output()?;
    if done.status.success() {
        Ok(())
    } else {
        Err(format!("{program} {arguments:?}: {done:?}").into())
    }
}

impl Disk {
    /// Makes a disk of 40 MB in the file `image`, and connects it at `at`.
    pub(super) fn make(
        kind: Kind,
        image: PathBuf,
        at: PathBuf,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        #[cfg(target_os = "macos")]
        run(
            "/usr/bin/hdiutil",
            &[
                "create".as_ref(),
                "-size".as_ref(),
                "40m".as_ref(),
                "-fs".as_ref(),
                kind.name().as_ref(),
                "-layout".as_ref(),
                "NONE".as_ref(),
                image.as_os_str(),
            ],
        )?;
        #[cfg(target_os = "linux")]
        {
            fs::File::create_new(&image)?.set_len(40 << 20)?;
            run(&format!("mkfs.{}", kind.name()), &[image.as_os_str()])?;
        }
        #[cfg(windows)]
        diskpart(&[
            &format!("create vdisk file=\"{}\" maximum=40", image.display()),
            "attach vdisk",
            "create partition primary",
            &format!("format fs={} quick", kind.name()),
            "detach vdisk",
        ])?;
        Self::connected(kind, image, at)
    }

    /// Connects a disk that is there already.
    pub(super) fn connected(
        kind: Kind,
        image: PathBuf,
        at: PathBuf,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        fs::create_dir_all(&at)?;
        crate::support::times_are_coarse();
        let disk = Self { kind, image, at };
        disk.connect()?;
        Ok(disk)
    }

    #[cfg(target_os = "macos")]
    pub(super) fn connect(&self) -> Answer {
        let start = ["attach", "-nobrowse", "-mountpoint"].map(OsStr::new);
        let places = [self.at.as_os_str(), self.image.as_os_str()];
        run("/usr/bin/hdiutil", &[&start[..], &places].concat())
    }

    #[cfg(target_os = "macos")]
    pub(super) fn take_away(&self) -> Answer {
        let words = ["detach", "-force"].map(OsStr::new);
        run(
            "/usr/bin/hdiutil",
            &[&words[..], &[self.at.as_os_str()]].concat(),
        )
    }

    /// The disk has no owners, or belongs to the administrator at first.
    #[cfg(target_os = "linux")]
    pub(super) fn connect(&self) -> Answer {
        use std::os::unix::fs::MetadataExt as _;
        let me = self.image.metadata()?;
        let (owner, group) = (me.uid(), me.gid());
        let is_usual = self.kind == Kind::Usual;
        let options = if is_usual {
            "loop".to_owned()
        } else {
            format!("loop,uid={owner},gid={group}")
        };
        let start = ["-n", "mount", "-o", &options].map(OsStr::new);
        let places = [self.image.as_os_str(), self.at.as_os_str()];
        run("sudo", &[&start[..], &places].concat())?;
        if is_usual {
            let owner = format!("{owner}:{group}");
            // The folder that a new disk has is of the administrator too.
            let words = ["-n", "chown", "-R", &owner].map(OsStr::new);
            run("sudo", &[&words[..], &[self.at.as_os_str()]].concat())?;
        }
        Ok(())
    }

    /// The system lets go of it, although a program still has a file open.
    #[cfg(target_os = "linux")]
    pub(super) fn take_away(&self) -> Answer {
        let words = ["-n", "umount", "--lazy"].map(OsStr::new);
        run("sudo", &[&words[..], &[self.at.as_os_str()]].concat())
    }

    #[cfg(windows)]
    pub(super) fn connect(&self) -> Answer {
        diskpart(&[
            &format!("select vdisk file=\"{}\"", self.image.display()),
            "attach vdisk",
            "select partition 1",
            // The system can remember a letter for it.
            "remove all noerr",
            &format!("assign mount=\"{}\"", self.at.display()),
        ])
    }

    #[cfg(windows)]
    pub(super) fn take_away(&self) -> Answer {
        diskpart(&[
            &format!("select vdisk file=\"{}\"", self.image.display()),
            "select partition 1",
            "remove all noerr",
            "detach vdisk",
        ])
    }

    /// Copies the whole disk while it is away, as a person duplicates an image or a stick.
    #[cfg(unix)]
    pub(super) fn duplicate(
        &self,
        image: &Path,
        at: PathBuf,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        fs::copy(&self.image, image)?;
        Self::connected(self.kind, image.to_owned(), at)
    }

    pub(super) fn image(&self) -> &Path {
        &self.image
    }
}

/// Lets the tool of Windows do one step after the other. It ends with an error at the first that fails.
#[cfg(windows)]
fn diskpart(steps: &[&str]) -> Answer {
    let folder = tempfile::tempdir()?;
    let script = folder.path().join("steps.txt");
    fs::write(&script, steps.join("\r\n"))?;
    run("diskpart", &["/s".as_ref(), script.as_os_str()])
}

impl Drop for Disk {
    fn drop(&mut self) {
        let _gone = self.take_away();
    }
}
