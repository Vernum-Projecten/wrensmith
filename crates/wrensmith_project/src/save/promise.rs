// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::Path;

use objc2::rc::autoreleasepool;
use objc2_foundation::{NSArray, NSNumber, NSString, NSURL};

/// Asks the disk of a folder whether it can exchange two files in one step.
///
/// On macOS before 27.2 a disk with FAT forgets that it was asked to exchange them. It lets the new file
/// write over the old one, and says that all went well. So nobody may ask it for that.
/// <https://developer.apple.com/documentation/foundation/nsurlvolumesupportsswaprenamingkey>
pub(super) fn can_exchange(folder: &Path) -> bool {
    // The address of a link would tell about the disk of the link.
    let Ok(folder) = folder.canonicalize() else {
        return false;
    };
    autoreleasepool(|_| {
        // Only unsafe code can read the constant of Apple, so its name stands here. A wrong one gets no
        // answer, which is a no.
        let key = NSString::from_str("NSURLVolumeSupportsSwapRenamingKey");
        let folder = NSURL::from_directory_path(folder)?;
        let found = folder.resourceValuesForKeys_error(&NSArray::from_slice(&[&*key]));
        let answer = found.ok()?.objectForKey(&key)?;
        Some(answer.downcast_ref::<NSNumber>()?.as_bool())
    })
    .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::can_exchange;

    /// The disk of every Mac can do it, so this also shows that the name of the question is right.
    #[test]
    fn the_usual_disk_promises_it() {
        let folder = tempfile::tempdir().unwrap();
        assert!(can_exchange(folder.path()));
        assert!(!can_exchange(&folder.path().join("nothing")));
    }
}
