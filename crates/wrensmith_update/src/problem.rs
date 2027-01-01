// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::error::Error;
use std::io;
use std::path::{Path, PathBuf};

use semver::Version;

/// Is what lies behind a [`Problem`], for the log.
pub type Cause = Box<dyn Error + Send + Sync>;

/// Says why there is no update. The app that is installed works as before.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Problem {
    /// The server could not be reached, or did not give the file.
    #[error("the server did not give the file")]
    NoAnswer(#[source] Cause),
    /// The file about versions cannot be read, or has nothing for this system.
    #[error("the file about versions has nothing that fits this computer")]
    NothingFits(#[source] Cause),
    /// The file about versions does not count today: it is too old, or its end is too far away.
    ///
    /// Somebody can hold a new one back. The clock of this computer can be wrong too.
    #[error("the file about versions does not count today")]
    WrongDate(#[source] Cause),
    /// A signature, a hash, or the app inside the package is not what it has to be.
    #[error("the file is not from us, or somebody changed it")]
    NotTrusted(#[source] Cause),
    /// The disk is full.
    #[error("the disk is full")]
    DiskFull(#[source] Cause),
    /// This user may not change the folder of the app.
    #[error("this user may not change the folder of the app")]
    NotAllowed(#[source] Cause),
    /// This user may not write in the folder for downloads. It can belong to somebody else, such as after a start
    /// with `sudo`.
    #[error("this user may not write in the folder for downloads, {}", .folder.display())]
    NoFolder {
        /// The folder.
        folder: PathBuf,
        /// What the system says.
        #[source]
        cause: Cause,
    },
    /// A link, a file or another disk stands in the place of the folder for downloads. The app goes to no other place
    /// than its own, because it removes old files there.
    #[error("a link, a file or another disk stands in the place of the folder for downloads, {}", .0.display())]
    NotAFolder(PathBuf),
    /// The folder for downloads lies outside of the profile of this user, because a link leads there or another disk is
    /// connected on the way. Windows does not protect it from other users there, so one of them could change what is
    /// installed.
    #[error("the folder for downloads, {}, leads out of the profile of the user", .0.display())]
    OutsideOfTheProfile(PathBuf),
    /// Nobody can write in the place of the app any more, although that worked when it started.
    #[error("the app runs from a place where it cannot be replaced")]
    WrongPlace(#[source] Cause),
    /// The new version did not arrive whole beside the app.
    #[error("the new version is not whole")]
    NotWhole(#[source] Cause),
    /// The new version did not start on this computer, or not in time, or it says that it is another one. It
    /// never took the place of the old one.
    #[error("the new version does not start on this computer")]
    DoesNotStart(#[source] Cause),
    /// Windows installs one thing at a time, and does something else now. It works again after that.
    #[error("Windows is installing something else")]
    AnotherInstallation(#[source] Cause),
    /// This computer did not get the new version ready in time.
    #[error("this computer took too long to unpack the new version")]
    TooSlow(#[source] Cause),
    /// The app ended to make place for this version, and the old one started again.
    #[error("version {0} did not take its place")]
    NotInPlace(Version),
    /// Another app stands in the place of the one that runs, or none. A person or another program did that, so
    /// nothing replaces it. It can be a newer one.
    #[error("the app was replaced or removed while it ran")]
    Replaced,
    /// Something else failed.
    #[error("the update failed")]
    Other(#[source] Cause),
}

impl Problem {
    /// Returns the message with everything that lies behind it, for the log.
    #[must_use]
    pub fn whole(&self) -> String {
        let mut whole = self.to_string();
        let mut next = self.source();
        while let Some(error) = next {
            whole.push_str(": ");
            whole.push_str(&error.to_string());
            next = error.source();
        }
        whole
    }

    pub(crate) fn of_the_system(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => {
                Self::DiskFull(error.into())
            }
            io::ErrorKind::PermissionDenied => Self::NotAllowed(error.into()),
            io::ErrorKind::ReadOnlyFilesystem => Self::WrongPlace(error.into()),
            _ => Self::Other(error.into()),
        }
    }

    /// The same, for the folder that holds downloads.
    pub(crate) fn of_downloads(folder: &Path) -> impl Fn(io::Error) -> Self + Copy {
        move |error| match error.kind() {
            io::ErrorKind::NotADirectory | io::ErrorKind::CrossesDevices => {
                Self::NotAFolder(folder.to_owned())
            }
            io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => Self::NoFolder {
                folder: folder.to_owned(),
                cause: error.into(),
            },
            _ => Self::of_the_system(error),
        }
    }
}
