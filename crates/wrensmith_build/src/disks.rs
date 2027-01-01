// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::{Path, PathBuf};

use wrensmith_process::{Program, Programs};

use crate::ask::{Answer, Tools};
use crate::computer::Places;

/// macOS shows this part of the disk of the system in the main folder, and names it in full here.
const DATA: &str = "/System/Volumes/Data";

/// Returns the folders where macOS shows disks, also those of a network, or nothing without an
/// answer.
///
/// `mount` asks the system what it knows, and never a disk, so one that is away holds up nothing.
/// It waits for that program, so call it in the background.
/// <https://github.com/apple-oss-distributions/diskdev_cmds/blob/main/mount.tproj/mount.c>
#[must_use]
pub fn disks_of_macos(programs: &Programs, places: &Places) -> Option<Vec<PathBuf>> {
    match Tools::to_the_end(programs, places).ask(Program::named("mount"), &[]) {
        Answer::Said { ended, text, .. } if ended.went_well() => Some(in_list(&text)),
        _ => None,
    }
}

/// Reads lines such as `//ann@nas/games on /Users/ann/nas (smbfs, nodev)`.
fn in_list(text: &str) -> Vec<PathBuf> {
    let mut disks = Vec::new();
    for line in text.lines() {
        let Some((names, _)) = line.rsplit_once(" (") else {
            continue;
        };
        // Both names can hold these letters. One folder too many changes nothing.
        for (place, _) in names.match_indices(" on /") {
            let Some(folder) = names
                .get(place..)
                .and_then(|rest| rest.strip_prefix(" on "))
            else {
                continue;
            };
            let folder = Path::new(folder);
            if let Ok(inside) = folder.strip_prefix(DATA) {
                disks.push(Path::new("/").join(inside));
            }
            disks.push(folder.to_owned());
        }
    }
    disks
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::in_list;

    #[test]
    fn each_folder_with_a_disk_is_read() {
        let disks = in_list(
            "/dev/disk3s1s1 on / (apfs, sealed, local, read-only, journaled)\n\
             //ann@nas/games on /Users/ann/my nas (old) (smbfs, nodev, nosuid)\n\
             nas:/a on /b on /Users/ann/far (nfs)\n\
             auto_home on /System/Volumes/Data/home (autofs, automounted, nobrowse)\n\
             nothing\n",
        );
        for folder in ["/", "/Users/ann/my nas (old)", "/Users/ann/far", "/home"] {
            assert!(
                disks.iter().any(|disk| disk == Path::new(folder)),
                "{disks:?}"
            );
        }
    }
}
