// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs;
use std::io;
use std::path::Path;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use wrensmith_project::{Access, save};

use crate::StoreError;
use crate::contents::Hash;

/// A small file of the store, with the hash of the exact text in it. A damaged date or number would
/// otherwise look like a right one.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Sealed<T> {
    sha256: Hash,
    content: T,
}

/// Reads a small file of the store, or finds none.
///
/// The first versions of the app wrote the content alone. Nothing tells whether such a one changed, and the
/// next write gives it a hash.
pub(crate) fn read<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, StoreError> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(source) => return Err(StoreError::at(path, source)),
    };
    let damaged = || StoreError::Damaged(path.to_owned());
    let content = match serde_json::from_slice::<Sealed<&RawValue>>(&bytes) {
        Ok(Sealed { sha256, content }) => {
            let content = content.get().as_bytes();
            if Hash::of(content) != sha256 {
                return Err(damaged());
            }
            content
        }
        Err(_) => &bytes,
    };
    serde_json::from_slice(content)
        .map(Some)
        .map_err(|_broken| damaged())
}

/// Writes a small file of the store whole. The disk has it, and everything flushed before it.
pub(crate) fn write(path: &Path, value: &impl Serialize) -> Result<(), StoreError> {
    let error = |error| StoreError::at(path, io::Error::other(error));
    let content = serde_json::to_string_pretty(value).map_err(error)?;
    let sealed = Sealed {
        sha256: Hash::of(content.as_bytes()),
        content: RawValue::from_string(content).map_err(error)?,
    };
    let bytes = serde_json::to_vec_pretty(&sealed).map_err(error)?;
    save(path, &bytes, Access::OnlyUser).map_err(|error| StoreError::saving(path, error))
}
