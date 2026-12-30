// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;
use std::path::{Path, PathBuf};

use toml_edit::{DocumentMut, value};

use super::text::Text;
use super::{BrokenReason, Format, Found, VERSION, read, read_bytes};
use crate::save::{Access, Copied, SaveError, Saving, copy_aside, save_if};

/// How often to start again when someone else saves the file at the same moment.
const TRIES: usize = 10;

/// What changing a file did beside the change itself.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[non_exhaustive]
pub struct Changed {
    /// Where the old file went, because it was broken. Tell the user.
    pub set_aside: Option<PathBuf>,
    /// The copy of the old file, made before it was brought to a new version.
    pub backup: Option<PathBuf>,
}

/// A reason why a file was not changed. It is still as it was.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ChangeError {
    /// A newer Wrensmith wrote the file. Changing it could lose what that one added.
    #[error("{} has version {found}, and this Wrensmith knows up to {known}", .path.display())]
    Newer {
        /// The file.
        path: PathBuf,
        /// The version of the file.
        found: i64,
        /// The newest version that this program can read.
        known: i64,
    },
    /// The file is broken, and belongs to the project, so only a person may repair it.
    #[error("{} is broken", .path.display())]
    Broken {
        /// The file.
        path: PathBuf,
        /// What is wrong with it.
        #[source]
        reason: BrokenReason,
    },
    /// The file exists and cannot be read.
    #[error("{} cannot be read", .path.display())]
    Unreadable {
        /// The file.
        path: PathBuf,
        /// What the system answered.
        #[source]
        source: io::Error,
    },
    /// The old file could not be copied to a safe place first.
    #[error("the old {} cannot be kept", .path.display())]
    Keep {
        /// The file.
        path: PathBuf,
        /// What the system answered.
        #[source]
        source: io::Error,
    },
    /// Another program kept saving the file at the same moment.
    #[error("{} is being changed by another program", .0.display())]
    Contested(PathBuf),
    /// Another Wrensmith did not finish its change in time.
    #[error("another Wrensmith is changing {}", .0.display())]
    Busy(PathBuf),
    /// A name that should be a table holds something else.
    #[error("`{name}` in {} is not a table", .path.display())]
    NotATable {
        /// The file.
        path: PathBuf,
        /// The name in the file.
        name: String,
    },
    /// The new file could not be saved.
    #[error(transparent)]
    Save(#[from] SaveError),
}

/// Changes a document. It returns the name that is in the way when that is not a table.
pub(crate) type Edit<'a> = dyn Fn(&mut DocumentMut) -> Result<(), String> + 'a;

/// A file that is about to change.
pub(super) struct Before {
    document: DocumentMut,
    text: Text,
    /// The bytes on the disk, or nothing for a new file.
    bytes: Option<Vec<u8>>,
    /// Why the old bytes have to be kept.
    keep: Option<Keep>,
}

enum Keep {
    Broken,
    OldVersion(i64),
}

/// Reads the file again, changes one thing in it and saves it. Hold the lock of the file.
///
/// When someone saves the file in between, it starts again from their version. A broken file
/// of the user is copied aside first. One of a project (`LikeOtherFiles`) is left alone,
/// because it holds more than ours and Git may be in the middle of a merge.
pub(crate) fn change(
    path: &Path,
    format: Format,
    access: Access,
    edit: &Edit<'_>,
) -> Result<Changed, ChangeError> {
    change_with(path, format, access, false, edit)
}

/// The same for a file with a part that the caller cannot use. The old file is copied aside
/// first, as if it was broken.
pub(crate) fn change_unusable(
    path: &Path,
    format: Format,
    access: Access,
    edit: &Edit<'_>,
) -> Result<Changed, ChangeError> {
    change_with(path, format, access, true, edit)
}

fn change_with(
    path: &Path,
    format: Format,
    access: Access,
    keeps_a_copy: bool,
    edit: &Edit<'_>,
) -> Result<Changed, ChangeError> {
    for _ in 0..TRIES {
        let mut before = Before::read(path, format, access)?;
        if keeps_a_copy && before.bytes.is_some() {
            before.keep = Some(Keep::Broken);
        }
        set_version(&mut before.document, format);
        edit(&mut before.document).map_err(|name| ChangeError::NotATable {
            path: path.to_owned(),
            name,
        })?;
        let new = before.text.write(&before.document);
        if before.bytes.as_ref() == Some(&new) {
            return Ok(Changed::default());
        }
        let mut copy = None;
        let saving = save_if(path, &new, access, || {
            let is_the_same = || Ok(read_bytes(path)? == before.bytes);
            before.last_look(path, &mut copy, is_the_same)
        });
        match saving {
            Ok(Saving::Saved) => return Ok(before.changed(copy)),
            Ok(Saving::Stopped) => {}
            Err(error) => {
                // A network drive can report an error for a replacement that did happen, and
                // then the copy is all that is left of the old file.
                if let Some(copy) = copy
                    && read_bytes(path).is_ok_and(|now| now == before.bytes)
                {
                    copy.undo();
                }
                return Err(error);
            }
        }
    }
    Err(ChangeError::Contested(path.to_owned()))
}

impl Before {
    pub(super) fn read(path: &Path, format: Format, access: Access) -> Result<Self, ChangeError> {
        let path = path.to_owned();
        match read(&path, format) {
            Found::Missing => Ok(Self {
                document: DocumentMut::new(),
                text: Text::default(),
                bytes: None,
                keep: None,
            }),
            Found::Usable(usable) => Ok(Self {
                document: usable.document,
                text: usable.text,
                bytes: Some(usable.bytes),
                keep: (usable.version < format.current())
                    .then_some(Keep::OldVersion(usable.version)),
            }),
            Found::Broken { reason, .. } if access == Access::LikeOtherFiles => {
                Err(ChangeError::Broken { path, reason })
            }
            Found::Broken { bytes, .. } => Ok(Self {
                document: DocumentMut::new(),
                text: Text::default(),
                bytes: Some(bytes),
                keep: Some(Keep::Broken),
            }),
            Found::Newer { version } => Err(ChangeError::Newer {
                path,
                found: version,
                known: format.current(),
            }),
            Found::Unreadable(source) => Err(ChangeError::Unreadable { path, source }),
        }
    }

    /// Checks that nobody saved the file since it was read, and keeps the old bytes.
    ///
    /// The copy is made this late so that a new try does not leave one more behind. While another
    /// program holds the file, this is asked several times, and one copy is enough.
    pub(super) fn last_look(
        &self,
        path: &Path,
        copy: &mut Option<Copied>,
        mut is_the_same: impl FnMut() -> io::Result<bool>,
    ) -> Result<bool, ChangeError> {
        let mut look = || {
            is_the_same().map_err(|source| ChangeError::Unreadable {
                path: path.to_owned(),
                source,
            })
        };
        let mut goes_on = look()?;
        if goes_on
            && copy.is_none()
            && let Some(keep) = &self.keep
        {
            let label = match keep {
                Keep::Broken => "broken".to_owned(),
                Keep::OldVersion(version) => format!("version-{version}"),
            };
            let bytes = self.bytes.as_deref().unwrap_or_default();
            let made = copy_aside(path, &label, bytes).map_err(|source| ChangeError::Keep {
                path: path.to_owned(),
                source,
            })?;
            *copy = Some(made);
            // Making the copy took time.
            goes_on = look()?;
        }
        if !goes_on && let Some(copy) = copy.take() {
            copy.undo();
        }
        Ok(goes_on)
    }

    fn changed(self, copy: Option<Copied>) -> Changed {
        let path = copy.map(|copy| copy.path);
        match self.keep {
            Some(Keep::Broken) => Changed {
                set_aside: path,
                backup: None,
            },
            Some(Keep::OldVersion(_)) | None => Changed {
                set_aside: None,
                backup: path,
            },
        }
    }
}

/// Writes the version, with its comments when it is there already.
fn set_version(document: &mut DocumentMut, format: Format) {
    let current = format.current();
    match document
        .get_mut(VERSION)
        .and_then(|item| item.as_value_mut())
    {
        Some(version) if version.as_integer() == Some(current) => {}
        Some(version) => {
            let decor = version.decor().clone();
            *version = current.into();
            *version.decor_mut() = decor;
        }
        None => {
            // In a file with comments only, they belong above the first line and not below.
            let comments = document
                .is_empty()
                .then(|| document.trailing().as_str().map(ToOwned::to_owned))
                .flatten();
            document.insert(VERSION, value(current));
            if let (Some(comments), Some(mut key)) = (comments, document.key_mut(VERSION)) {
                key.leaf_decor_mut().set_prefix(comments);
                document.set_trailing("");
            }
        }
    }
}
