// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Notices that another program changed the settings file.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use async_channel::Sender;
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};

/// How long to wait after the first sign of a change, so that a program can finish it.
pub(super) const QUIET: Duration = Duration::from_millis(100);

/// The system does not tell about changes of the file.
#[derive(Debug, thiserror::Error)]
pub(super) enum WatchError {
    #[error("the settings folder cannot be made: {0}")]
    Folder(#[source] io::Error),
    #[error("the settings folder cannot be watched: {:?}", .0.kind)]
    System(#[from] notify::Error),
}

/// Tells about changes until it is dropped.
#[derive(Debug)]
pub(super) struct Watch {
    _watcher: RecommendedWatcher,
}

impl Watch {
    /// Watches the folder and not the file, because saving puts a new file in its place. When
    /// the file is a link, the folder that it leads to is watched too.
    pub(super) fn start(file: &Path, changed: Sender<()>) -> Result<Self, WatchError> {
        let mut places = BTreeSet::from([file.to_owned()]);
        // NOTE: std::fs::canonicalize; it fails when there is no file yet, and then there is
        // no link to follow either.
        places.extend(file.canonicalize());
        let names: Vec<OsString> = places
            .iter()
            .filter_map(|place| place.file_name().map(ToOwned::to_owned))
            .collect();
        let mut watcher = notify::recommended_watcher(move |event: notify::Result<Event>| {
            if event.is_ok_and(|event| concerns(&event, &names)) {
                match changed.try_send(()) {
                    // A sign that nobody read yet stands for this one too.
                    Ok(()) | Err(_) => {}
                }
            }
        })?;
        let folders: BTreeSet<PathBuf> = places
            .iter()
            .filter_map(|place| place.parent().map(Path::to_owned))
            .collect();
        for folder in folders {
            watcher.watch(&folder, RecursiveMode::NonRecursive)?;
        }
        Ok(Self { _watcher: watcher })
    }
}

/// Whether an event can mean that one of the files changed. Our own reading does not count.
fn concerns(event: &Event, names: &[OsString]) -> bool {
    let is_ours = |path: &PathBuf| {
        path.file_name()
            .is_some_and(|name| names.iter().any(|own| own == name))
    };
    !event.kind.is_access() && (event.need_rescan() || event.paths.iter().any(is_ours))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::thread;
    use std::time::{Duration, Instant};

    use async_channel::Receiver;
    use notify::Event;
    use notify::event::{AccessKind, DataChange, EventKind, ModifyKind};

    use super::{Watch, concerns};

    const LIMIT: Duration = Duration::from_secs(20);

    /// Waits for a sign, and changes the file again until the watch is really there.
    fn hears(changes: &Receiver<()>, mut change: impl FnMut()) -> bool {
        let end = Instant::now() + LIMIT;
        while Instant::now() < end {
            change();
            let pause = Instant::now() + Duration::from_millis(500);
            while Instant::now() < pause {
                if changes.try_recv().is_ok() {
                    return true;
                }
                thread::yield_now();
            }
        }
        false
    }

    #[test]
    fn a_new_file_in_place_of_the_old_one_is_noticed() {
        let around = tempfile::tempdir().unwrap();
        let file = around.path().join("settings.toml");
        let (sender, changes) = async_channel::bounded(1);
        let _watch = Watch::start(&file, sender).unwrap();
        // The file comes, changes in place, and is replaced as our own saving does.
        assert!(hears(&changes, || fs::write(&file, "a").unwrap()));
        assert!(hears(&changes, || {
            let new = around.path().join("new");
            fs::write(&new, "b").unwrap();
            fs::rename(&new, &file).unwrap();
        }));
    }

    #[cfg(unix)]
    #[test]
    fn the_file_behind_a_link_is_watched_too() {
        let around = tempfile::tempdir().unwrap();
        let (settings, dotfiles) = (around.path().join("settings"), around.path().join("dots"));
        fs::create_dir_all(&settings).unwrap();
        fs::create_dir_all(&dotfiles).unwrap();
        let real = dotfiles.join("wrensmith.toml");
        fs::write(&real, "a").unwrap();
        let link = settings.join("settings.toml");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let (sender, changes) = async_channel::bounded(1);
        let _watch = Watch::start(&link, sender).unwrap();
        assert!(hears(&changes, || fs::write(&real, "b").unwrap()));
    }

    /// Reading the file would otherwise start the next read, for ever.
    #[test]
    fn reading_and_other_files_are_no_change() {
        let names = ["settings.toml".into()];
        let event = |kind, name: &str| Event::new(kind).add_path(PathBuf::from("/a").join(name));
        let modified = EventKind::Modify(ModifyKind::Data(DataChange::Any));
        assert!(concerns(&event(modified, "settings.toml"), &names));
        assert!(!concerns(
            &event(modified, "settings.broken-1.toml"),
            &names
        ));
        let read = EventKind::Access(AccessKind::Read);
        assert!(!concerns(&event(read, "settings.toml"), &names));
    }
}
