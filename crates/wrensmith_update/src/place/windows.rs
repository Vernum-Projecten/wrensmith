// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::{Path, PathBuf};
use std::{env, fs};

use windows_registry::CURRENT_USER;

use super::Found;
use crate::{Problem, Setup};

/// Our installer writes its folder here. `packaging/windows/wrensmith.wxs` has the same names.
const KEY: &str = r"Software\Wrensmith\Installer";
const FOLDER: &str = "Folder";

/// Others unpack our installer, or copy the folder elsewhere. Only where Windows installed the app, it can
/// install a new one over it.
pub(super) fn find(_setup: &Setup) -> Result<Found, Problem> {
    let program = env::current_exe().map_err(Problem::of_the_system)?;
    let folder = CURRENT_USER
        .open(KEY)
        .and_then(|key| key.get_string(FOLDER));
    Ok(match (folder, program.parent()) {
        (Ok(folder), Some(around)) if is_the_same(Path::new(&folder), around) => {
            Found::Ours(program)
        }
        _ => Found::Other,
    })
}

/// Two names can be the same folder, such as a short one with `~`.
fn is_the_same(one: &Path, other: &Path) -> bool {
    let real = |path: &Path| fs::canonicalize(path).ok();
    real(one).is_some_and(|one: PathBuf| real(other) == Some(one))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[expect(
        clippy::panic_in_result_fn,
        reason = "a test uses `?` for its setup and an assertion for its answer"
    )]
    #[test]
    fn a_folder_is_the_same_under_each_of_its_names() -> std::io::Result<()> {
        let folder = tempfile::tempdir()?;
        let one = folder.path().join("Wrensmith");
        fs::create_dir_all(&one)?;
        // The installer writes a line at the end.
        assert!(is_the_same(&one.join(""), &one));
        assert!(is_the_same(&folder.path().join("WRENSMITH"), &one));
        assert!(!is_the_same(folder.path(), &one));
        assert!(!is_the_same(
            &folder.path().join("gone"),
            &folder.path().join("gone")
        ));
        Ok(())
    }
}
