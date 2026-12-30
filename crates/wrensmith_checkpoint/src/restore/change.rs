// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use wrensmith_project::{flush_folder, move_into_place};

use super::plan::{Plan, WhyKept};
use super::stage::{Stage, copy_beside};
use crate::Work;
use crate::listing::Entry;
use crate::scan::{Stamp, has_real_parents};
use crate::work::Step;

/// Where the change of a project stopped.
#[derive(Debug)]
pub(super) struct Halt {
    pub(super) path: PathBuf,
    pub(super) source: io::Error,
}

/// Changes the project by a plan. Each file goes in one step, and nothing that is not recorded.
///
/// It returns the paths that stay as they are, beside those that the plan knows.
pub(super) fn change(
    root: &Path,
    plan: &Plan,
    stage: &Stage,
    work: &Work<'_>,
) -> Result<Vec<(PathBuf, WhyKept)>, Halt> {
    let mut kept = Vec::new();
    let mut folders = BTreeSet::new();
    let total = plan.remove.len().saturating_add(plan.put.len());
    let total = u64::try_from(total).ok();
    let mut done = 0_u64;
    let mut step = || {
        done = done.saturating_add(1);
        work.tell(Step::Changing, done, total);
    };
    for (path, (entry, stamp)) in &plan.remove {
        step();
        let full = root.join(path);
        let halt = |source| Halt {
            path: path.clone(),
            source,
        };
        match present(root, path).map_err(halt)? {
            Present::Nothing => {}
            Present::Something(found) if is_same(&found, &full, entry, *stamp) => {
                remove(&full, &found).map_err(halt)?;
                folders.extend(path.parent());
            }
            Present::Something(_) => kept.push((path.clone(), WhyKept::ChangedMeanwhile)),
            Present::BehindALink => kept.push((path.clone(), WhyKept::InTheWay)),
        }
    }
    for path in plan.remove_folders.iter().rev() {
        if has_real_parents(root, path) {
            // It stays when something is in it that no checkpoint has.
            drop(fs::remove_dir(root.join(path)));
            folders.extend(path.parent());
        }
    }
    for path in &plan.make_folders {
        // A file that is in the way is reported with what belongs in the folder.
        make_folder(root, path).map_err(|source| Halt {
            path: path.clone(),
            source,
        })?;
        folders.extend(path.parent());
    }
    for (path, put) in &plan.put {
        step();
        let Some(ready) = stage.ready.get(path) else {
            continue;
        };
        let full = root.join(path);
        let halt = |source| Halt {
            path: path.clone(),
            source,
        };
        match (present(root, path).map_err(halt)?, put.replaces) {
            (Present::Nothing, _) => {}
            (Present::Something(found), Some(stamp)) if !found.is_symlink() && !found.is_dir() => {
                if Stamp::of(&found) != stamp {
                    kept.push((path.clone(), WhyKept::ChangedMeanwhile));
                    continue;
                }
                may_be_replaced(&full, &found).map_err(halt)?;
            }
            _ => {
                kept.push((path.clone(), WhyKept::InTheWay));
                continue;
            }
        }
        move_here(ready, &full).map_err(halt)?;
        folders.extend(path.parent());
    }
    for folder in folders {
        flush_folder(&root.join(folder));
    }
    Ok(kept)
}

enum Present {
    Nothing,
    Something(fs::Metadata),
    /// A folder above it is a link now, or a file, so this would change something elsewhere.
    BehindALink,
}

fn present(root: &Path, path: &Path) -> io::Result<Present> {
    for above in path.ancestors().skip(1) {
        if above.as_os_str().is_empty() {
            break;
        }
        match root.join(above).symlink_metadata() {
            Ok(found) if !found.is_dir() => return Ok(Present::BehindALink),
            Ok(_) => {}
            Err(error) if is_nothing(&error) => {}
            Err(error) => return Err(error),
        }
    }
    match root.join(path).symlink_metadata() {
        Ok(found) => Ok(Present::Something(found)),
        Err(error) if is_nothing(&error) => Ok(Present::Nothing),
        Err(error) => Err(error),
    }
}

fn is_nothing(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
    )
}

/// Says whether this is still what the checkpoint before the restore has.
fn is_same(found: &fs::Metadata, full: &Path, entry: &Entry, stamp: Option<Stamp>) -> bool {
    match entry {
        Entry::File { .. } => {
            !found.is_symlink() && !found.is_dir() && Some(Stamp::of(found)) == stamp
        }
        Entry::Link { target, .. } => {
            found.is_symlink()
                && full
                    .read_link()
                    .is_ok_and(|now| target.name().is_some_and(|then| now.as_os_str() == then))
        }
        Entry::Folder => false,
    }
}

#[cfg(unix)]
fn remove(full: &Path, _found: &fs::Metadata) -> io::Result<()> {
    fs::remove_file(full)
}

#[cfg(windows)]
fn remove(full: &Path, found: &fs::Metadata) -> io::Result<()> {
    use std::os::windows::fs::FileTypeExt as _;
    if found.file_type().is_symlink_dir() {
        return fs::remove_dir(full);
    }
    may_be_replaced(full, found)?;
    fs::remove_file(full)
}

/// Windows neither replaces nor removes a file that is marked as read-only. The file that comes in its
/// place has the mark again.
#[cfg(windows)]
fn may_be_replaced(full: &Path, found: &fs::Metadata) -> io::Result<()> {
    let mut permissions = found.permissions();
    if !permissions.readonly() {
        return Ok(());
    }
    #[expect(
        clippy::permissions_set_readonly_false,
        reason = "on Windows this is one mark, and the folder decides who may write"
    )]
    permissions.set_readonly(false);
    fs::set_permissions(full, permissions)
}

#[cfg(unix)]
#[expect(clippy::unnecessary_wraps, reason = "Windows can refuse it")]
fn may_be_replaced(_full: &Path, _found: &fs::Metadata) -> io::Result<()> {
    Ok(())
}

/// Makes a folder, also when the disk has one whose name differs in upper and lower case.
fn make_folder(root: &Path, path: &Path) -> io::Result<()> {
    let full = root.join(path);
    match present(root, path)? {
        Present::BehindALink => Ok(()),
        Present::Nothing => fs::create_dir_all(&full),
        Present::Something(found) if !found.is_dir() => Ok(()),
        Present::Something(_) => {
            let (Some(folder), Some(name)) = (full.parent(), full.file_name()) else {
                return Ok(());
            };
            let mut names = Vec::new();
            for entry in folder.read_dir()? {
                names.push(entry?.file_name());
            }
            if names.iter().any(|found| found == name) {
                return Ok(());
            }
            // The disk takes both names for one folder, so only one other name can be it.
            let wanted = name.to_string_lossy().to_lowercase();
            let other = names
                .iter()
                .find(|found| found.to_string_lossy().to_lowercase() == wanted);
            other.map_or(Ok(()), |other| fs::rename(folder.join(other), &full))
        }
    }
}

fn move_here(ready: &Path, full: &Path) -> io::Result<()> {
    match move_into_place(ready, full) {
        Err(error) if error.kind() == io::ErrorKind::CrossesDevices => {
            move_into_place(&copy_beside(ready, full)?, full)
        }
        moved => moved,
    }
}

/// Finds the files that another program holds open, so that Windows would refuse to replace them.
#[cfg(windows)]
pub(super) fn in_use(root: &Path, plan: &Plan) -> Vec<PathBuf> {
    use std::os::windows::fs::OpenOptionsExt as _;
    // NOTE: Microsoft, File Access Rights Constants; the right to delete, which renaming asks for.
    const DELETE: u32 = 0x0001_0000;
    // NOTE: Microsoft, System Error Codes; a sharing violation and a lock violation.
    const HELD: [i32; 2] = [32, 33];
    let replaced = plan.put.iter().filter(|(_, put)| put.replaces.is_some());
    let files = replaced.map(|(path, _)| path);
    let removed = plan.remove.iter().filter(|(_, (_, stamp))| stamp.is_some());
    let files = files.chain(removed.map(|(path, _)| path));
    let is_held = |path: &&PathBuf| {
        let opened = fs::OpenOptions::new()
            .access_mode(DELETE)
            .open(root.join(path));
        opened.is_err_and(|error| {
            error
                .raw_os_error()
                .is_some_and(|code| HELD.contains(&code))
        })
    };
    files.filter(is_held).cloned().collect()
}

/// The other systems replace a file that is open, and the program keeps the old one.
#[cfg(unix)]
pub(super) fn in_use(_root: &Path, _plan: &Plan) -> Vec<PathBuf> {
    Vec::new()
}
