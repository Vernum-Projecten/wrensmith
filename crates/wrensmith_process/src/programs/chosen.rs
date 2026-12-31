// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use crate::environment::Environment;
use crate::request::{Program, RequestError, UserChoice, Which};

/// The programs of Rust. Cargo starts the others by their name, and they have to be of one version.
const OF_RUST: [&str; 5] = ["cargo", "rustc", "rustdoc", "rustfmt", "rust-analyzer"];

/// The files that the user chose for the names of programs.
#[derive(Debug, Default)]
pub(super) struct Chosen(Mutex<BTreeMap<&'static str, PathBuf>>);

impl Chosen {
    pub(super) fn choose(
        &self,
        name: &'static str,
        place: Option<UserChoice<PathBuf>>,
    ) -> Result<(), RequestError> {
        let place = place.map(UserChoice::into_value);
        if let Some(place) = place.as_ref().filter(|place| !place.is_absolute()) {
            return Err(RequestError::NotAbsolute(place.clone()));
        }
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        match place {
            Some(place) => drop(all.insert(name, place)),
            None => drop(all.remove(name)),
        }
        Ok(())
    }

    pub(super) fn place(&self, program: &Program) -> Option<PathBuf> {
        let Which::Named(name) = program.which() else {
            return None;
        };
        let all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        all.get(name.as_str()).cloned()
    }

    /// Puts the folder of the Cargo that the user chose in front, for Cargo and what belongs to it.
    pub(super) fn go_first(&self, program: &Program, environment: &mut Environment) {
        let is_of_rust =
            matches!(program.which(), Which::Named(name) if OF_RUST.contains(&name.as_str()));
        let cargo = self.place(&Program::named("cargo")).filter(|_| is_of_rust);
        let Some(folder) = cargo.as_deref().and_then(Path::parent) else {
            return;
        };
        let folders = std::iter::once(folder.to_owned()).chain(environment.path_folders());
        // A folder with the sign between two of them cannot stand in the list. Cargo itself starts all the same.
        match std::env::join_paths(folders) {
            Ok(path) => environment.set("PATH", path),
            Err(error) => tracing::warn!(%error, "the folder of the chosen Cargo is not in PATH"),
        }
    }
}
