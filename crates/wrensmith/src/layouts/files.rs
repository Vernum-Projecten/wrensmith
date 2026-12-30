// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Reading and saving layouts, always away from the interface thread.

use std::collections::{BTreeMap, BTreeSet};
use std::mem;
use std::sync::{Mutex, MutexGuard, PoisonError};

use async_channel::{Receiver, Sender};
use wrensmith_project::layout::{Layout, LayoutError, LayoutFiles, LayoutOwner, NamedLayout};
use wrensmith_project::{ChangeError, Changed, Folders};

use super::shape::Arrangement;
use crate::saving::Inbox;

/// A change of the layouts with a name.
#[derive(Clone, Debug)]
pub(super) enum Change {
    Save(NamedLayout),
    Remove(String),
}

/// What became of a change.
pub(super) type Answer = Receiver<Result<(), ChangeError>>;

#[derive(Debug)]
enum Job {
    /// Where the panels of a window are.
    Window(LayoutOwner, Layout),
    Named(Change, Sender<Result<(), ChangeError>>),
}

/// Layouts of windows, the newest of each owner.
type Windows = BTreeMap<String, (LayoutOwner, Layout)>;

/// The files, and what waits to be written in them.
#[derive(Debug)]
pub(super) struct Files {
    disk: LayoutFiles,
    wanted: Inbox<Job>,
    /// Could not be written. The next job tries again, and so does the end of the app.
    failed: Mutex<Windows>,
    /// What a file had and this app could not use. It is copied before it is replaced.
    unusable: Mutex<Unusable>,
}

#[derive(Debug, Default)]
struct Unusable {
    windows: BTreeSet<String>,
    named: BTreeSet<String>,
}

/// The layouts with a name, as the file has them.
#[derive(Debug, Default)]
pub(super) struct Named {
    pub(super) usable: Vec<NamedLayout>,
    /// The names of the others, or nothing when the file does not say which names it has.
    pub(super) unusable: Option<BTreeSet<String>>,
}

impl Files {
    pub(super) fn new(folders: &Folders) -> Self {
        Self {
            disk: LayoutFiles::new(folders),
            wanted: Inbox::new(),
            failed: Mutex::default(),
            unusable: Mutex::default(),
        }
    }

    /// Puts a layout in the line. [`work`](Self::work) saves it.
    pub(super) fn add(&self, owner: LayoutOwner, layout: Layout) {
        self.wanted.add(Job::Window(owner, layout));
    }

    /// Puts a change of the layouts with a name in the line, and returns where its answer comes.
    pub(super) fn change(&self, change: Change) -> Answer {
        let (told, answer) = async_channel::bounded(1);
        self.wanted.add(Job::Named(change, told));
        answer
    }

    /// Saves everything that waits, in the order in which it came.
    pub(super) fn work(&self) {
        self.wanted.empty(|jobs| {
            let mut windows = mem::take(&mut *self.failed());
            for job in jobs {
                match job {
                    Job::Window(owner, layout) => {
                        windows.insert(key(&owner), (owner, layout));
                    }
                    Job::Named(change, told) => {
                        let done = match change {
                            Change::Save(layout) => self.save_named(&layout),
                            Change::Remove(name) => self.disk.remove_named(&name),
                        };
                        // Nobody listens any more when the app ends.
                        drop(told.try_send(done.map(drop)));
                    }
                }
            }
            for (key, (owner, layout)) in windows {
                // NOTE: no specification governs this: our own design. Panels that are not
                // where they were next time are no reason to disturb a person.
                if let Err(error) = self.save(&owner, &layout) {
                    tracing::warn!(reason = reason(&error), "a layout was not saved");
                    // A file of a newer version stays as it is, however often we try.
                    if !matches!(error, ChangeError::Newer { .. }) {
                        self.failed().insert(key, (owner, layout));
                    }
                }
            }
        });
    }

    fn save(&self, owner: &LayoutOwner, layout: &Layout) -> Result<(), ChangeError> {
        let key = key(owner);
        if self.unusable().windows.contains(&key) {
            self.disk.replace(owner, layout)?;
            self.unusable().windows.remove(&key);
        } else {
            self.disk.save(owner, layout)?;
        }
        Ok(())
    }

    fn save_named(&self, layout: &NamedLayout) -> Result<Changed, ChangeError> {
        if !self.unusable().named.contains(&layout.name) {
            return self.disk.save_named(layout);
        }
        let changed = self.disk.replace_named(layout)?;
        self.unusable().named.remove(&layout.name);
        Ok(changed)
    }

    fn unusable(&self) -> MutexGuard<'_, Unusable> {
        self.unusable.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn failed(&self) -> MutexGuard<'_, Windows> {
        self.failed.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Reads the layout of an owner, and says in the log when it cannot be used.
    pub(super) fn read(&self, owner: &LayoutOwner) -> Option<(Option<String>, Arrangement)> {
        // It can wait in the line, when its window closed a moment ago.
        self.work();
        let failed = self.failed().get(&key(owner)).cloned();
        let layout = match failed {
            Some((_, layout)) => layout,
            None => usable(self.disk.read(owner)).flatten()?,
        };
        let Some(state) = parse(&layout.panels) else {
            tracing::warn!("the panels of a layout cannot be read");
            self.unusable().windows.insert(key(owner));
            return None;
        };
        Some((layout.name, state))
    }

    /// Reads the layouts with a name. One that cannot be used stays in the file, and nobody is
    /// offered it.
    pub(super) fn read_named(&self) -> Named {
        let Some(named) = usable(self.disk.read_named()) else {
            return Named::default();
        };
        let (usable, others): (Vec<_>, Vec<_>) = named
            .into_iter()
            .partition(|layout| parse(&layout.panels).is_some());
        let others: BTreeSet<_> = others.into_iter().map(|layout| layout.name).collect();
        for _ in &others {
            tracing::warn!("a layout with a name cannot be read");
        }
        self.unusable().named.extend(others.iter().cloned());
        Named {
            usable,
            unusable: Some(others),
        }
    }
}

fn key(owner: &LayoutOwner) -> String {
    format!("{owner:?}")
}

pub(super) fn parse(panels: &str) -> Option<Arrangement> {
    serde_json::from_str(panels).ok()
}

/// Returns the layout as text, or nothing when that is not possible.
pub(crate) fn write(state: &Arrangement) -> Option<String> {
    serde_json::to_string(state).ok()
}

// The path of a project can say who the person is, so the log has the reason only.
fn usable<T>(read: Result<T, LayoutError>) -> Option<T> {
    let reason = match read {
        Ok(read) => return Some(read),
        Err(LayoutError::Broken { .. }) => "broken",
        Err(LayoutError::Newer { .. }) => "newer",
        Err(_) => "unreadable",
    };
    tracing::warn!(reason, "a file with layouts cannot be used");
    None
}

fn reason(error: &ChangeError) -> &'static str {
    match error {
        ChangeError::Busy(_) | ChangeError::Contested(_) => "busy",
        ChangeError::Newer { .. } => "newer",
        ChangeError::Broken { .. } | ChangeError::NotATable { .. } => "broken",
        ChangeError::Unreadable { .. } => "unreadable",
        _ => "not written",
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use wrensmith_project::layout::{Layout, LayoutOwner, NamedLayout};

    use super::{Change, Files, write};
    use crate::layouts::shape::Arrangement;
    use crate::process::tests::folders;

    fn layout(name: &str) -> Layout {
        Layout {
            name: Some(name.to_owned()),
            panels: write(&Arrangement::default()).unwrap(),
        }
    }

    fn save(name: &str) -> Change {
        Change::Save(NamedLayout {
            name: name.to_owned(),
            panels: layout(name).panels,
        })
    }

    fn name(files: &Files) -> Option<String> {
        files.read(&LayoutOwner::App).unwrap().0
    }

    /// A window can open again before the background saved what the last one left.
    #[test]
    fn what_waits_is_saved_before_it_is_read() {
        let around = tempfile::tempdir().unwrap();
        let files = Files::new(&folders(around.path()));
        for name in ["old", "new"] {
            files.add(LayoutOwner::App, layout(name));
        }
        assert_eq!(name(&files).as_deref(), Some("new"));
    }

    /// The end of the app does this work when nothing else did.
    #[test]
    fn changes_of_named_layouts_wait_in_one_line() {
        let around = tempfile::tempdir().unwrap();
        let files = Files::new(&folders(around.path()));
        let changes = [
            save("One"),
            Change::Remove("One".to_owned()),
            save("Two"),
            Change::Remove("Two".to_owned()),
            save("Two"),
        ];
        let answers = changes.map(|change| files.change(change));
        assert!(
            files.read_named().usable.is_empty(),
            "nothing is written yet"
        );
        files.work();
        assert!(answers.iter().all(|it| matches!(it.try_recv(), Ok(Ok(())))));
        let names: Vec<_> = files
            .read_named()
            .usable
            .into_iter()
            .map(|it| it.name)
            .collect();
        assert_eq!(names, ["Two"]);
    }

    #[test]
    fn a_newer_layout_wins_from_one_that_was_not_written() {
        let around = tempfile::tempdir().unwrap();
        let files = Files::new(&folders(around.path()));
        let folder = around.path().join("data/layouts");
        fs::create_dir_all(folder.parent().unwrap()).unwrap();
        fs::write(&folder, "").unwrap();
        files.add(LayoutOwner::App, layout("old"));
        files.work();
        assert_eq!(name(&files).as_deref(), Some("old"), "it is not lost");
        files.add(LayoutOwner::App, layout("new"));
        fs::remove_file(&folder).unwrap();
        assert_eq!(name(&files).as_deref(), Some("new"));
        assert!(folder.join("app.toml").exists());
    }
}
