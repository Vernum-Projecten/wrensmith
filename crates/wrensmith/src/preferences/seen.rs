// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Notices that another program changed the file of the person.

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use gpui_kit::{App, Task};
use wrensmith_project::Stamp;

use super::job::Files;
use super::look_again;
use crate::tasks::Look;

/// How long to wait after the first sign of a change, so that a program can finish it.
const QUIET: Duration = Duration::from_millis(100);

/// Reads the file again after each change by another program, until it is dropped.
pub(super) struct Follows {
    pub(super) look: Look,
    _listens: Task<()>,
}

impl Follows {
    pub(super) fn begin(files: &Arc<Files>, cx: &App) -> Self {
        let files = Arc::clone(files);
        let find = move |last: Option<&Seen>, _: &dyn Fn() -> bool| {
            Seen::next(last, files.stamp(), SystemTime::now())
        };
        let (look, changes) = Look::begin("settings", find, |_| false, cx);
        let listens = cx.spawn(async move |cx| {
            // The first answer comes too, because a file can change while the app starts.
            while changes.recv().await.is_ok() {
                // Many programs save a file in several steps, which belong to one change.
                cx.background_executor().timer(QUIET).await;
                cx.update(look_again);
            }
        });
        Self {
            look,
            _listens: listens,
        }
    }
}

/// What one look saw. Another value asks to read the file again.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Seen {
    /// Nothing stands for a file that is not there or cannot be asked for.
    stamp: Option<Stamp>,
    /// Counts the looks at a file that is so new that one more change would not show.
    unsure: u32,
}

impl Seen {
    fn next(last: Option<&Self>, stamp: Option<Stamp>, now: SystemTime) -> Self {
        let is_sure = stamp.is_none_or(|stamp| stamp.is_settled(now));
        let unsure = match last {
            _ if is_sure => 0,
            Some(last) => last.unsure.wrapping_add(1).max(1),
            None => 1,
        };
        Self { stamp, unsure }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::{Duration, SystemTime};

    use wrensmith_project::Stamp;

    use super::Seen;

    #[cfg(unix)]
    #[test]
    fn a_change_of_the_file_behind_a_link_is_a_change() {
        use wrensmith_project::settings::SettingsFiles;
        use wrensmith_project::{Build, Folders};

        use super::Files;

        let around = tempfile::tempdir().unwrap();
        let folders = Folders::inside(around.path(), Build::Release);
        let folder = folders.settings().to_owned();
        let files = Files::new(SettingsFiles::new(&folders));
        fs::create_dir_all(folder).unwrap();
        let real = around.path().join("dotfiles.toml");
        fs::write(&real, "").unwrap();
        std::os::unix::fs::symlink(&real, files.file()).unwrap();
        let before = files.stamp();
        assert!(before.is_some());
        assert_eq!(files.stamp(), before);
        fs::write(&real, "# longer").unwrap();
        assert_ne!(files.stamp(), before);
    }

    /// Another file of the same size and time takes the name.
    #[test]
    fn a_file_like_the_one_before_is_another_one() {
        use wrensmith_project::settings::SettingsFiles;
        use wrensmith_project::{Build, Folders};

        use super::Files;

        let around = tempfile::tempdir().unwrap();
        let folders = Folders::inside(around.path(), Build::Release);
        let files = Files::new(SettingsFiles::new(&folders));
        fs::create_dir_all(folders.settings()).unwrap();
        let moment = SystemTime::now() - Duration::from_hours(1);
        let write = |file: &std::path::Path, text: &str| {
            fs::write(file, text).unwrap();
            let times = fs::FileTimes::new().set_modified(moment);
            #[cfg(windows)]
            let times = std::os::windows::fs::FileTimesExt::set_created(times, moment);
            let file = fs::File::options().write(true).open(file).unwrap();
            file.set_times(times).unwrap();
        };
        let new = files.file().with_extension("new");
        write(&files.file(), "# one");
        write(&new, "# two");
        let before = files.stamp();
        assert_eq!(files.stamp(), before);
        fs::rename(new, files.file()).unwrap();
        assert_ne!(files.stamp(), before);
    }

    /// Some disks keep the time in steps of two seconds, so two changes can have one stamp.
    #[test]
    fn a_file_that_just_changed_is_read_until_a_change_would_show() {
        let around = tempfile::tempdir().unwrap();
        let file = around.path().join("settings.toml");
        fs::write(&file, "").unwrap();
        let stamp = Some(Stamp::of(&file.metadata().unwrap()));
        let now = SystemTime::now();
        let first = Seen::next(None, stamp, now);
        let second = Seen::next(Some(&first), stamp, now);
        assert_ne!(first, second);
        // The last change can have come after the last look.
        let later = now + Duration::from_secs(10);
        let sure = Seen::next(Some(&second), stamp, later);
        assert_ne!(second, sure);
        assert_eq!(sure, Seen::next(Some(&sure), stamp, later));
        assert_eq!(sure, Seen::next(None, stamp, later));
        // A file that went away is a change, and stays away.
        let gone = Seen::next(Some(&sure), None, later);
        assert_ne!(sure, gone);
        assert_eq!(gone, Seen::next(Some(&gone), None, now));
    }
}
