// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The real trash of each system. Nobody finds files of a test in their own trash, so only the computers of GitHub run
//! this. Linux needs a desktop portal on the bus of the session.

use std::path::{Path, PathBuf};
use std::{env, fs, io};

use wrensmith_desktop::move_to_trash;

use crate::Outcome;

fn only_at_github() -> io::Result<()> {
    let is_there = env::var_os("GITHUB_ACTIONS").is_some();
    let refused =
        || io::Error::other("this fills the trash, so only the computers of GitHub run it");
    is_there.then_some(()).ok_or_else(refused)
}

/// Returns the folders where this system keeps what is in the trash.
fn trashes() -> io::Result<Vec<PathBuf>> {
    let home = env::home_dir().ok_or(io::ErrorKind::NotFound)?;
    if cfg!(target_os = "macos") {
        return Ok(vec![home.join(".Trash")]);
    }
    if cfg!(target_os = "linux") {
        // NOTE: freedesktop.org, Trash specification 1.0.
        let data = env::var_os("XDG_DATA_HOME").map(PathBuf::from);
        let data = data.unwrap_or_else(|| home.join(".local/share"));
        return Ok(vec![data.join("Trash/files")]);
    }
    // Each person has a folder of their own there.
    let disk = home.ancestors().last().ok_or(io::ErrorKind::NotFound)?;
    let all = fs::read_dir(disk.join("$Recycle.Bin"))?;
    all.map(|one| Ok(one?.path())).collect()
}

/// Returns the file in the trash that has this text.
fn in_the_trash(text: &str) -> io::Result<Option<PathBuf>> {
    for folder in trashes()? {
        // Those of other people cannot be read.
        for file in fs::read_dir(folder).into_iter().flatten() {
            let file = file?.path();
            if fs::read(&file).is_ok_and(|found| found == text.as_bytes()) {
                return Ok(Some(file));
            }
        }
    }
    Ok(None)
}

/// Returns the note with which the system puts a file back. macOS keeps none that a program can read.
fn note(file: &Path) -> Option<PathBuf> {
    let name = file.file_name()?.to_str()?;
    if cfg!(windows) {
        let number = name.strip_prefix("$R")?;
        return Some(file.with_file_name(format!("$I{number}")));
    }
    let info = file.parent()?.with_file_name("info");
    Some(info.join(format!("{name}.trashinfo")))
}

#[test]
#[ignore = "it fills the trash of the computer"]
fn a_file_is_in_the_real_trash_and_comes_back() -> Outcome {
    only_at_github()?;
    let around = tempfile::tempdir()?;
    let file = around.path().join("a hut of Zoë.bsn");
    // No other file has this text.
    let text = format!("#Hut of {}", around.path().display());
    fs::write(&file, &text)?;
    move_to_trash(&file)?;
    assert!(!file.exists());
    let kept = in_the_trash(&text)?.ok_or("it is not in the trash")?;
    if !cfg!(target_os = "macos") {
        let note = note(&kept).ok_or("the trash gave it a strange name")?;
        assert!(note.is_file(), "{}", note.display());
        fs::remove_file(note)?;
    }
    fs::rename(kept, &file)?;
    assert_eq!(fs::read_to_string(&file)?, text);
    Ok(())
}

/// Windows has no Recycle Bin for a folder in the network, also when that is on this computer.
#[cfg(windows)]
#[test]
#[ignore = "it asks the desktop of the computer"]
fn a_file_stays_where_there_is_no_trash() -> Outcome {
    only_at_github()?;
    let around = tempfile::tempdir()?;
    fs::write(around.path().join("hut.bsn"), "#Hut")?;
    let path = around.path().to_str().ok_or("a strange folder")?;
    let (disk, inside) = path.split_once(':').ok_or("no letter of a disk")?;
    let file = PathBuf::from(format!(r"\\localhost\{disk}${inside}\hut.bsn"));
    assert_eq!(fs::read_to_string(&file)?, "#Hut");
    let refused = move_to_trash(&file).err().ok_or("it said that it did")?;
    assert!(refused.to_string().contains("no Recycle Bin"), "{refused}");
    assert_eq!(fs::read_to_string(&file)?, "#Hut");
    Ok(())
}

/// The memory disk of Linux has no trash, by the function `g_file_trash` behind the portal.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "it asks the desktop of the computer"]
fn a_file_stays_where_there_is_no_trash() -> Outcome {
    only_at_github()?;
    let around = tempfile::tempdir_in("/dev/shm")?;
    let file = around.path().join("hut.bsn");
    fs::write(&file, "#Hut")?;
    let refused = move_to_trash(&file).err().ok_or("it said that it did")?;
    // A portal that is not there at all would be another error.
    assert!(
        refused.to_string().contains("Failed to trash file"),
        "{refused}"
    );
    assert_eq!(fs::read_to_string(&file)?, "#Hut");
    Ok(())
}
