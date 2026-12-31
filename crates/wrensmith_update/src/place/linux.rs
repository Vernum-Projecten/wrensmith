// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{env, fs};

use wrensmith_process::{Folder, Program, Programs, Start, Word};

use super::Found;
use crate::problem::Cause;
use crate::{Problem, Setup, trial};

/// Our `.deb` has a file with this name beside the programs. `packaging/linux/package.sh` puts it there.
const MARK: &str = "deb-package";

/// Asks which package a file came with: <https://manpages.debian.org/trixie/dpkg/dpkg-query.1.en.html>
const DPKG_QUERY: &str = "/usr/bin/dpkg-query";

const LIMIT: Duration = Duration::from_secs(10);

/// An `AppImage` names its file in `APPIMAGE`, and the place where it is open in `APPDIR`:
/// <https://docs.appimage.org/packaging-guide/environment-variables.html>
pub(super) fn find(setup: &Setup) -> Result<Found, Problem> {
    let program = env::current_exe().map_err(Problem::of_the_system)?;
    let named = |name: &str| env::var_os(name).map(PathBuf::from);
    if let Some(app) = app_image(named("APPIMAGE"), named("APPDIR"), &program) {
        return Ok(Found::Ours(app));
    }
    Ok(match program.parent() {
        Some(folder) if is_deb(folder, &setup.programs)? => Found::Deb,
        _ => Found::Other,
    })
}

/// A program that an `AppImage` starts, such as a terminal, gets both names too, and stands elsewhere.
fn app_image(file: Option<PathBuf>, folder: Option<PathBuf>, program: &Path) -> Option<PathBuf> {
    let (file, folder) = (file?, fs::canonicalize(folder?).ok()?);
    let is_inside = folder.parent().is_some() && program.starts_with(folder);
    (is_inside && file.is_absolute() && file.is_file()).then_some(file)
}

/// Others make packages of their own from our `.deb`, with the same files in them. Only where `dpkg` knows the
/// file, a person can open a new `.deb`.
fn is_deb(folder: &Path, programs: &Programs) -> Result<bool, Problem> {
    let mark = folder.join(MARK);
    if !mark.is_file() || !Path::new(DPKG_QUERY).is_file() {
        return Ok(false);
    }
    let start = || -> Result<Start, Cause> {
        let program = Program::of_the_system(Path::new(DPKG_QUERY))?;
        Ok(Start::new(program, Folder::elsewhere(Path::new("/"))?)
            .argument(Word::fixed("--search"))
            .argument(Word::path(&mark)?))
    };
    match trial::run(programs, start().map_err(Problem::Other)?, LIMIT) {
        Ok(_) => Ok(true),
        Err(trial::Trouble::Ended { .. }) => Ok(false),
        Err(trouble) => Err(Problem::Other(trouble.into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[expect(
        clippy::panic_in_result_fn,
        reason = "a test uses `?` for its setup and an assertion for its answer"
    )]
    #[test]
    fn only_the_program_inside_an_appimage_belongs_to_it() -> std::io::Result<()> {
        let folder = tempfile::tempdir()?;
        let open = fs::canonicalize(folder.path())?.join("open");
        fs::create_dir_all(&open)?;
        let file = folder.path().join("Wrensmith.AppImage");
        fs::write(&file, "")?;
        let found = |file: &Path, open: &Path, program: &Path| {
            app_image(Some(file.to_owned()), Some(open.to_owned()), program)
        };
        let inside = open.join("usr/bin/wrensmith");
        assert_eq!(found(&file, &open, &inside), Some(file.clone()));
        assert_eq!(found(&file, &open, Path::new("/usr/bin/other")), None);
        assert_eq!(found(&file, Path::new("/"), &inside), None);
        assert_eq!(found(&folder.path().join("gone"), &open, &inside), None);
        assert_eq!(app_image(None, Some(open.clone()), &inside), None);
        assert_eq!(app_image(Some(file), None, &inside), None);
        Ok(())
    }
}
