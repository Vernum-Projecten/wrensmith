// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Finds a program without ever taking one from the project or the current folder.
//!
//! - `names`: which files a name can stand for, which differs on Windows
//! - `running`: programs that run now, by their name

mod names;
mod running;

use std::fs;
use std::path::{Path, PathBuf};

pub use running::running_programs;

use crate::environment::Environment;
use crate::request::Which;

/// Says why a program was not found.
#[derive(Clone, Debug, thiserror::Error, PartialEq, Eq)]
#[non_exhaustive]
pub enum FindError {
    /// No folder in `PATH` has it.
    #[error("{0} is not in any folder of PATH")]
    NotInPath(String),
    /// The only one lies in the project, and the user did not ask for that one.
    #[error("{} lies in the project, so it is not used", .0.display())]
    OnlyInProject(PathBuf),
    /// This file does not exist or cannot be started.
    #[error("{} is not a program", .0.display())]
    NotAProgram(PathBuf),
    /// The user chose this file for the program, and it does not exist or cannot be started.
    #[error("{} is not a program, and the user chose it", .0.display())]
    ChosenIsNoProgram(PathBuf),
    /// A name to look for has no folder in it.
    #[error("{0:?} is not a name of a program")]
    NotAName(String),
}

/// Is a program that was found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundProgram {
    path: PathBuf,
    batch: bool,
}

impl FoundProgram {
    /// Returns the full path.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Says whether it is a batch file, which Windows runs in `cmd.exe`.
    pub(crate) fn is_batch(&self) -> bool {
        self.batch
    }
}

/// Finds a program.
///
/// `app` is the program file of the app, and `project` the folder where nothing is taken from.
pub(crate) fn find(
    which: &Which,
    environment: &Environment,
    app: &Path,
    project: Option<&Path>,
) -> Result<FoundProgram, FindError> {
    let endings = names::endings(environment.get("PATHEXT"));
    match which {
        Which::Named(name) => in_path(name, &endings, environment, project),
        Which::At(path) => at(path, &endings),
        Which::BesideTheApp(name) => {
            let path = app.with_file_name(format!("{name}{}", std::env::consts::EXE_SUFFIX));
            at(&path, &endings)
        }
        Which::Shell => shell(environment, &endings, project),
    }
}

/// Takes the file that the user chose, and never another one in its place.
pub(crate) fn chosen(path: &Path, environment: &Environment) -> Result<FoundProgram, FindError> {
    let endings = names::endings(environment.get("PATHEXT"));
    at(path, &endings).map_err(|_missing| FindError::ChosenIsNoProgram(path.into()))
}

#[cfg(unix)]
fn shell(
    environment: &Environment,
    endings: &[String],
    _project: Option<&Path>,
) -> Result<FoundProgram, FindError> {
    let shell = crate::environment::shell_of_the_user(environment);
    // POSIX has a shell at this place on every system.
    at(shell.as_deref().unwrap_or(Path::new("/bin/sh")), endings)
}

/// <https://learn.microsoft.com/en-us/powershell/scripting/whats-new/migrating-from-windows-powershell-51-to-powershell-7>
#[cfg(windows)]
fn shell(
    environment: &Environment,
    endings: &[String],
    project: Option<&Path>,
) -> Result<FoundProgram, FindError> {
    let part_of_windows = r"System32\WindowsPowerShell\v1.0\powershell.exe";
    in_path("pwsh", endings, environment, project).or_else(|_not_installed| {
        let folder = crate::environment::folder_of_windows(environment);
        at(&folder.join(part_of_windows), endings)
    })
}

fn at(path: &Path, endings: &[String]) -> Result<FoundProgram, FindError> {
    let missing = || FindError::NotAProgram(path.into());
    let folder = path.parent().ok_or_else(missing)?;
    let name = path.file_name().ok_or_else(missing)?;
    match name.to_str() {
        Some(name) => first_in(folder, name, endings).ok_or_else(missing),
        // A name that is no text has no ending that we know.
        None if cfg!(unix) && is_program(path) => Ok(FoundProgram {
            path: path.into(),
            batch: false,
        }),
        None => Err(missing()),
    }
}

fn in_path(
    name: &str,
    endings: &[String],
    environment: &Environment,
    project: Option<&Path>,
) -> Result<FoundProgram, FindError> {
    if !names::is_plain(name) {
        return Err(FindError::NotAName(name.into()));
    }
    let project = project.map(real);
    let mut in_project = None;
    for folder in environment.path_folders() {
        // An empty or relative entry means the current folder, which is often the project.
        if !folder.is_absolute() {
            continue;
        }
        let Some(found) = first_in(&folder, name, endings) else {
            continue;
        };
        let inside = |path: &Path| {
            project
                .as_ref()
                .is_some_and(|project| real(path).starts_with(project))
        };
        // A link outside the project can lead into it, and the other way around.
        if inside(&folder) || inside(&found.path) {
            in_project.get_or_insert(found.path);
        } else {
            return Ok(found);
        }
    }
    Err(in_project.map_or_else(
        || FindError::NotInPath(name.into()),
        FindError::OnlyInProject,
    ))
}

fn first_in(folder: &Path, name: &str, endings: &[String]) -> Option<FoundProgram> {
    names::candidates(name, endings)
        .into_iter()
        .map(|(name, batch)| FoundProgram {
            path: folder.join(name),
            batch,
        })
        .find(|found| is_program(&found.path))
}

/// Follows links as far as the path exists.
fn real(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_missing| path.into())
}

#[cfg(unix)]
fn is_program(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    fs::metadata(path).is_ok_and(|file| !file.is_dir() && file.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_program(path: &Path) -> bool {
    // A tool from the store of Windows is a link that only `symlink_metadata` can read.
    fs::metadata(path)
        .or_else(|_unreadable| fs::symlink_metadata(path))
        .is_ok_and(|file| !file.is_dir())
}

#[cfg(all(test, unix))]
#[expect(
    clippy::panic_in_result_fn,
    reason = "a test uses `?` for its setup and an assertion for its answer"
)]
mod tests {
    use std::io;
    use std::os::unix::fs::{PermissionsExt as _, symlink};

    use super::*;

    struct Place(tempfile::TempDir);

    impl Place {
        fn new() -> io::Result<Self> {
            Ok(Self(tempfile::tempdir()?))
        }

        fn path(&self, inside: &str) -> PathBuf {
            self.0.path().join(inside)
        }

        fn program(&self, inside: &str) -> io::Result<PathBuf> {
            let path = self.path(inside);
            fs::create_dir_all(path.parent().unwrap_or(&path))?;
            fs::write(&path, "")?;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755))?;
            Ok(path)
        }

        fn find(&self, path: &str, name: &str) -> Result<PathBuf, FindError> {
            let mut environment = Environment::default();
            environment.set("PATH", path);
            find(
                &Which::Named(name.into()),
                &environment,
                &self.path("app/wrensmith"),
                Some(&self.path("game")),
            )
            .map(|found| found.path)
        }
    }

    #[test]
    fn the_first_folder_with_a_program_wins() -> io::Result<()> {
        let place = Place::new()?;
        fs::create_dir_all(place.path("a/cargo"))?;
        fs::create_dir_all(place.path("b"))?;
        fs::write(place.path("b/cargo"), "no program")?;
        let expected = place.program("c/cargo")?;
        place.program("d/cargo")?;
        let path = ["a", "b", "c", "d"].map(|folder| place.path(folder).display().to_string());
        assert_eq!(place.find(&path.join(":"), "cargo"), Ok(expected));
        assert_eq!(
            place.find(&path.join(":"), "rustc"),
            Err(FindError::NotInPath("rustc".into()))
        );
        Ok(())
    }

    #[test]
    fn nothing_is_taken_from_the_current_folder() -> io::Result<()> {
        // The entry leads from the current folder to a program that can be started.
        let place = Place::new()?;
        let tool = place.program("tool")?;
        let up = "../".repeat(std::env::current_dir()?.components().count());
        let relative = format!("{up}{}", real(place.0.path()).display());
        assert!(is_program(&Path::new(&relative).join("tool")));
        for path in ["", ".", "::", &relative] {
            assert_eq!(
                place.find(path, "tool"),
                Err(FindError::NotInPath("tool".into()))
            );
        }
        let full = place.0.path().display().to_string();
        assert_eq!(place.find(&full, "tool"), Ok(tool));
        Ok(())
    }

    #[test]
    fn nothing_is_taken_from_the_project_also_not_through_a_link() -> io::Result<()> {
        let place = Place::new()?;
        let inside = place.program("game/bin/git")?;
        symlink(place.path("game/bin"), place.path("linked-folder"))?;
        fs::create_dir_all(place.path("links"))?;
        symlink(&inside, place.path("links/git"))?;
        for folder in ["game/bin", "linked-folder", "links"] {
            let folder = place.path(folder);
            assert_eq!(
                place.find(&folder.display().to_string(), "git"),
                Err(FindError::OnlyInProject(folder.join("git")))
            );
        }
        let outside = place.program("usr/git")?;
        let path = format!(
            "{}:{}",
            place.path("game/bin").display(),
            place.path("usr").display()
        );
        assert_eq!(place.find(&path, "git"), Ok(outside));
        Ok(())
    }

    #[test]
    fn a_name_with_a_folder_is_refused() -> io::Result<()> {
        let place = Place::new()?;
        for name in ["", ".", "..", "./git", "bin/git", "/usr/bin/git"] {
            assert_eq!(
                place.find("/usr/bin", name),
                Err(FindError::NotAName(name.into()))
            );
        }
        Ok(())
    }

    #[test]
    fn a_program_of_our_own_lies_beside_the_app() -> io::Result<()> {
        let place = Place::new()?;
        let engine = place.program("app/wrensmith_engine")?;
        let look = |name| {
            find(
                &Which::BesideTheApp(name),
                &Environment::default(),
                &place.path("app/wrensmith"),
                None,
            )
            .map(|found| found.path)
        };
        assert_eq!(look("wrensmith_engine"), Ok(engine));
        assert_eq!(
            look("other"),
            Err(FindError::NotAProgram(place.path("app/other")))
        );
        Ok(())
    }
}
