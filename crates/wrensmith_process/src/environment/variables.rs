// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::env;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::path::PathBuf;

/// Is a name of a variable. On Windows `Path` and `PATH` are the same one.
#[derive(Clone, Debug)]
struct Name(OsString);

impl Name {
    fn compared(&self) -> OsString {
        if cfg!(windows) {
            self.0.to_ascii_uppercase()
        } else {
            self.0.clone()
        }
    }
}

impl Ord for Name {
    fn cmp(&self, other: &Self) -> Ordering {
        self.compared().cmp(&other.compared())
    }
}

impl PartialOrd for Name {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Name {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Name {}

/// Holds the variables that a program gets.
///
/// They can hold keys and passwords, so the `Debug` form only says how many there are.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Environment(BTreeMap<Name, OsString>);

impl Environment {
    /// Reads the environment that the app itself was started with.
    #[must_use]
    pub fn of_the_app() -> Self {
        env::vars_os().collect()
    }

    pub(crate) fn get(&self, name: impl AsRef<OsStr>) -> Option<&OsStr> {
        self.0
            .get(&Name(name.as_ref().into()))
            .map(OsString::as_os_str)
    }

    pub(crate) fn set(&mut self, name: impl Into<OsString>, value: impl Into<OsString>) {
        let name = Name(name.into());
        // The new spelling of the name wins, which `insert` would not do.
        self.0.remove(&name);
        self.0.insert(name, value.into());
    }

    pub(crate) fn remove(&mut self, name: impl Into<OsString>) {
        self.0.remove(&Name(name.into()));
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (&OsStr, &OsStr)> {
        self.0
            .iter()
            .map(|(name, value)| (name.0.as_os_str(), value.as_os_str()))
    }

    /// Lists the folders in `PATH`, in their order.
    pub(crate) fn path_folders(&self) -> Vec<PathBuf> {
        self.get("PATH")
            .map_or_default(|path| env::split_paths(path).collect())
    }
}

impl FromIterator<(OsString, OsString)> for Environment {
    fn from_iter<I: IntoIterator<Item = (OsString, OsString)>>(variables: I) -> Self {
        let mut environment = Self::default();
        for (name, value) in variables {
            // Windows keeps the current folder of each drive in names such as `=C:`.
            if !name.is_empty() && !name.as_encoded_bytes().starts_with(b"=") {
                environment.set(name, value);
            }
        }
        environment
    }
}

impl fmt::Debug for Environment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Environment({} variables)", self.0.len())
    }
}

/// Returns the folder of Windows, from the environment that the system gave the app.
#[cfg(windows)]
pub(crate) fn folder_of_windows(of_the_app: &Environment) -> PathBuf {
    of_the_app
        .get("SystemRoot")
        .map(PathBuf::from)
        .filter(|folder| folder.is_absolute())
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_debug_text_holds_no_names_and_no_values() {
        let mut environment = Environment::default();
        environment.set("SECRET_NAME", "sk-secret");
        assert_eq!(format!("{environment:?}"), "Environment(1 variables)");
    }

    #[test]
    fn the_case_of_a_name_counts_except_on_windows() {
        let mut environment = Environment::default();
        environment.set("Path", "a");
        environment.set("PATH", "b");
        let expected = if cfg!(windows) { 1 } else { 2 };
        assert_eq!(environment.iter().count(), expected);
        assert_eq!(environment.get("PATH"), Some(OsStr::new("b")));
    }

    #[test]
    fn hidden_names_of_windows_are_left_out() {
        let environment: Environment = [("=C:".into(), r"C:\game".into())].into_iter().collect();
        assert_eq!(environment.iter().count(), 0);
    }
}
