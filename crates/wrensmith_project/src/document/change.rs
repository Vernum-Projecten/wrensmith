// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;
use std::path::{Path, PathBuf};

use toml_edit::{DocumentMut, value};

use super::text::Text;
use super::{BrokenReason, Format, Found, VERSION, read, read_bytes};
use crate::save::{Access, SaveError, Saving, copy_aside, save_if};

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

/// Reads the file again, changes one thing in it and saves it.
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
    for _ in 0..TRIES {
        let mut changed = Changed::default();
        let keep_error = |source| ChangeError::Keep {
            path: path.to_owned(),
            source,
        };
        let (mut document, text, old) = match read(path, format) {
            Found::Missing => (DocumentMut::new(), Text::default(), None),
            Found::Usable(usable) => {
                if usable.version < format.current() {
                    let label = format!("version-{}", usable.version);
                    let copy = copy_aside(path, &label, &usable.bytes).map_err(keep_error)?;
                    changed.backup = Some(copy);
                }
                (usable.document, usable.text, Some(usable.bytes))
            }
            Found::Broken { reason, bytes } => {
                if access == Access::LikeOtherFiles {
                    return Err(ChangeError::Broken {
                        path: path.to_owned(),
                        reason,
                    });
                }
                let copy = copy_aside(path, "broken", &bytes).map_err(keep_error)?;
                changed.set_aside = Some(copy);
                (DocumentMut::new(), Text::default(), Some(bytes))
            }
            Found::Newer { version } => {
                return Err(ChangeError::Newer {
                    path: path.to_owned(),
                    found: version,
                    known: format.current(),
                });
            }
            Found::Unreadable(source) => {
                return Err(ChangeError::Unreadable {
                    path: path.to_owned(),
                    source,
                });
            }
        };
        set_version(&mut document, format);
        edit(&mut document).map_err(|name| ChangeError::NotATable {
            path: path.to_owned(),
            name,
        })?;
        let new = text.write(&document);
        if old.as_ref() == Some(&new) {
            return Ok(changed);
        }
        let unchanged = || read_bytes(path).is_ok_and(|now| now == old);
        if save_if(path, &new, access, unchanged)? == Saving::Saved {
            return Ok(changed);
        }
    }
    Err(ChangeError::Contested(path.to_owned()))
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
