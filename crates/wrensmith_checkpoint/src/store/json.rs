// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs;
use std::io;
use std::path::Path;

use serde::Serialize;
use serde::de::DeserializeOwned;
use wrensmith_project::{Access, save};

use crate::StoreError;

/// Reads a small file of the store, or finds none.
pub(crate) fn read<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, StoreError> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|_broken| StoreError::Damaged(path.to_owned())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(StoreError::at(path, source)),
    }
}

/// Writes a small file of the store whole. The disk has it, and everything flushed before it.
pub(crate) fn write(path: &Path, value: &impl Serialize) -> Result<(), StoreError> {
    let bytes = serde_json::to_vec_pretty(value)
        .map_err(|error| StoreError::at(path, io::Error::other(error)))?;
    save(path, &bytes, Access::OnlyUser).map_err(|error| StoreError::saving(path, error))
}
