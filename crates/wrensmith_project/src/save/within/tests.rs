// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
#![expect(
    clippy::panic_in_result_fn,
    reason = "a test uses `?` for its setup and an assertion for its answer"
)]

use std::error::Error;
use std::fs::{self, FileTimes};
use std::path::{Path, PathBuf};

use tempfile::TempDir;
use wrensmith_place::{FolderMark, ProjectRoot};

use super::*;

type Outcome<T = ()> = Result<T, Box<dyn Error>>;

/// A trusted project with one scene.
fn project() -> Outcome<(TempDir, PathBuf, ProjectPath)> {
    let around = tempfile::tempdir()?;
    let path = around.path().join("assets/a.bsn");
    fs::create_dir_all(around.path().join("assets"))?;
    fs::write(&path, "old")?;
    let root = ProjectRoot::open(around.path())?;
    let mark = FolderMark::of(root.folder(), false).ok_or("a folder without a mark")?;
    let place = root.trusted(mark)?.resolve("assets/a.bsn")?;
    Ok((around, path, place))
}

fn save(place: &ProjectPath, look: bool) -> Result<Saving, SaveError> {
    save_in_project(place, b"new", Access::LikeOtherFiles, || Ok(look))
}

fn names(folder: Option<&Path>) -> Outcome<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(folder.ok_or("a folder")?)? {
        names.push(entry?.file_name().to_string_lossy().into_owned());
    }
    names.sort();
    Ok(names)
}

/// Another program changed the file meanwhile, and its text has to stay.
#[test]
fn a_last_look_that_says_no_leaves_the_file_of_somebody_else() -> Outcome {
    let (_around, path, place) = project()?;
    let mut looks = 0;
    let saving = save_in_project(&place, b"new", Access::LikeOtherFiles, || {
        looks += 1;
        fs::write(&path, "of somebody else").map_err(|_error| SaveError::ReadOnly(path.clone()))?;
        Ok::<_, SaveError>(false)
    })?;
    assert_eq!((saving, looks), (Saving::Stopped, 1));
    assert_eq!(fs::read_to_string(&path)?, "of somebody else");
    assert_eq!(names(path.parent())?, ["a.bsn"], "nothing is left");
    let broken = save_in_project(&place, b"new", Access::LikeOtherFiles, || {
        Err::<bool, _>(SaveError::ReadOnly(PathBuf::new()))
    });
    assert!(matches!(broken, Err(SaveError::ReadOnly(_))));
    assert_eq!(fs::read_to_string(&path)?, "of somebody else");
    assert_eq!(names(path.parent())?, ["a.bsn"], "nothing is left");
    assert_eq!(save(&place, true)?, Saving::Saved);
    assert_eq!(fs::read_to_string(&path)?, "new");
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_save_keeps_the_rights() -> Outcome {
    use std::os::unix::fs::PermissionsExt as _;
    let (_around, path, place) = project()?;
    for rights in [0o600, 0o755, 0o664] {
        fs::set_permissions(&path, fs::Permissions::from_mode(rights))?;
        save(&place, true)?;
        let now = path.metadata()?.permissions().mode();
        assert_eq!(now & 0o777, rights, "{rights:o}");
    }
    Ok(())
}

#[test]
fn a_read_only_file_is_refused_and_stays() -> Outcome {
    let (_around, path, place) = project()?;
    let before = path.metadata()?.permissions();
    let mut rights = before.clone();
    rights.set_readonly(true);
    fs::set_permissions(&path, rights)?;
    let refused = save(&place, true);
    // Windows cannot delete the folder of the test otherwise.
    fs::set_permissions(&path, before)?;
    assert!(matches!(refused, Err(SaveError::ReadOnly(_))));
    assert_eq!(fs::read_to_string(&path)?, "old");
    assert_eq!(names(path.parent())?, ["a.bsn"]);
    Ok(())
}

#[test]
fn what_is_no_file_is_refused_and_stays() -> Outcome {
    let (_around, path, place) = project()?;
    fs::remove_file(&path)?;
    fs::create_dir_all(&path)?;
    assert!(matches!(save(&place, true), Err(SaveError::Lookup { .. })));
    fs::remove_dir(&path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileTypeExt as _;
        // A socket is no file either, like a pipe.
        let _listener = std::os::unix::net::UnixListener::bind(&path)?;
        assert!(matches!(save(&place, true), Err(SaveError::Lookup { .. })));
        assert!(path.symlink_metadata()?.file_type().is_socket());
    }
    Ok(())
}

#[test]
fn only_old_files_of_an_earlier_crash_go() -> Outcome {
    let (_around, path, place) = project()?;
    let folder = path.parent().ok_or("a folder")?;
    let files = [
        (".a.bsn.one.wrensmith-tmp", true, false),
        (".a.bsn.two.wrensmith-tmp", false, true),
        (".b.bsn.one.wrensmith-tmp", true, true),
        (".a.bsn.one.swp", true, true),
    ];
    for (name, is_old, _) in files {
        let file = File::create(folder.join(name))?;
        if is_old {
            let then = file.metadata()?.modified()? - LEFT_BEHIND * 2;
            file.set_times(FileTimes::new().set_modified(then))?;
        }
    }
    save(&place, true)?;
    for (name, _, stays) in files {
        assert_eq!(folder.join(name).exists(), stays, "{name}");
    }
    Ok(())
}

/// The file has to be on the disk before it gets its name, and the name comes after that.
#[test]
fn the_file_and_then_its_folder_go_to_the_disk() -> Outcome {
    let (_around, path, place) = project()?;
    let mut seen = Vec::new();
    let look = || Ok::<_, SaveError>(true);
    save_with(&place, b"new", Access::LikeOtherFiles, look, |what| {
        let (is_file, size) = match what {
            Flush::File(file) => (true, file.metadata()?.len()),
            #[cfg(unix)]
            Flush::Folder(folder) => (false, u64::from(folder.metadata()?.is_file())),
        };
        seen.push((is_file, size, fs::read_to_string(&path)?));
        Ok(())
    })?;
    let mut wanted = vec![(true, 3, "old".to_owned())];
    if cfg!(unix) {
        wanted.push((false, 0, "new".to_owned()));
    }
    assert_eq!(seen, wanted);
    Ok(())
}

#[test]
fn a_file_that_does_not_reach_the_disk_is_not_saved() -> Outcome {
    let (_around, path, place) = project()?;
    let look = || Ok::<_, SaveError>(true);
    let full = |_: Flush<'_>| Err(io::ErrorKind::StorageFull.into());
    let refused = save_with(&place, b"new", Access::LikeOtherFiles, look, full);
    assert!(matches!(refused, Err(SaveError::Write { .. })));
    assert_eq!(fs::read_to_string(&path)?, "old");
    assert_eq!(names(path.parent())?, ["a.bsn"]);
    Ok(())
}
