// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::error::Error;
use std::io;

use gpui_updater_core::{Error as Core, ErrorKind};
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
    /// The app runs from a place where nothing can be replaced, such as a disk image.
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
            // The library gives a cut connection this way too.
            io::ErrorKind::ConnectionAborted
            | io::ErrorKind::ConnectionRefused
            | io::ErrorKind::ConnectionReset
            | io::ErrorKind::HostUnreachable
            | io::ErrorKind::NetworkDown
            | io::ErrorKind::NetworkUnreachable
            | io::ErrorKind::NotConnected
            | io::ErrorKind::TimedOut
            | io::ErrorKind::UnexpectedEof => Self::NoAnswer(error.into()),
            _ => Self::Other(error.into()),
        }
    }
}

impl From<Core> for Problem {
    fn from(error: Core) -> Self {
        match error {
            Core::Io(error) => Self::of_the_system(error),
            Core::ManifestExpired { .. } => Self::WrongDate(error.into()),
            _ => match error.kind() {
                ErrorKind::Network => Self::NoAnswer(error.into()),
                ErrorKind::Metadata | ErrorKind::Unsupported => Self::NothingFits(error.into()),
                ErrorKind::Verification => Self::NotTrusted(error.into()),
                ErrorKind::Location => Self::WrongPlace(error.into()),
                ErrorKind::Permission => Self::NotAllowed(error.into()),
                _ => Self::Other(error.into()),
            },
        }
    }
}
