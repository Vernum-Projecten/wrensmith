// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Reading and saving layouts, always away from the interface thread.

use std::collections::BTreeMap;

use gpui_kit::component::dock::DockAreaState;
use wrensmith_project::layout::{Layout, LayoutError, LayoutFiles, LayoutOwner, NamedLayout};
use wrensmith_project::{ChangeError, Folders};

use crate::saving::Inbox;

/// The files, and what waits to be written in them.
#[derive(Debug)]
pub(super) struct Files {
    files: LayoutFiles,
    wanted: Inbox<(LayoutOwner, Layout)>,
}

impl Files {
    pub(super) fn new(folders: &Folders) -> Self {
        Self {
            files: LayoutFiles::new(folders),
            wanted: Inbox::new(),
        }
    }

    /// Puts a layout in the line. [`work`](Self::work) saves it.
    pub(super) fn add(&self, owner: LayoutOwner, layout: Layout) {
        self.wanted.add((owner, layout));
    }

    /// Saves the layouts that wait.
    pub(super) fn work(&self) {
        self.wanted.empty(|wanted| {
            let mut newest: BTreeMap<String, (LayoutOwner, Layout)> = BTreeMap::new();
            for (owner, layout) in wanted {
                newest.insert(format!("{owner:?}"), (owner, layout));
            }
            for (owner, layout) in newest.values() {
                // NOTE: no specification governs this: our own design. Panels that are not
                // where they were next time are no reason to disturb a person.
                if let Err(error) = self.files.save(owner, layout) {
                    tracing::warn!(reason = reason(&error), "a layout was not saved");
                }
            }
        });
    }

    /// Reads the layout of an owner, and says in the log when it cannot be used.
    pub(super) fn read(&self, owner: &LayoutOwner) -> Option<(Option<String>, DockAreaState)> {
        // It can wait in the line, when its window closed a moment ago.
        self.work();
        let layout = usable(self.files.read(owner)).flatten()?;
        let Some(state) = parse(&layout.panels) else {
            tracing::warn!("the panels of a layout cannot be read");
            return None;
        };
        Some((layout.name, state))
    }

    pub(super) fn read_named(&self) -> Vec<NamedLayout> {
        usable(self.files.read_named()).unwrap_or_default()
    }

    pub(super) fn save_named(&self, layout: &NamedLayout) -> Result<(), ChangeError> {
        self.files.save_named(layout).map(drop)
    }

    pub(super) fn remove_named(&self, name: &str) -> Result<(), ChangeError> {
        self.files.remove_named(name).map(drop)
    }
}

pub(super) fn parse(panels: &str) -> Option<DockAreaState> {
    serde_json::from_str(panels).ok()
}

/// Returns the layout as text, or nothing when that is not possible.
pub(crate) fn write(state: &DockAreaState) -> Option<String> {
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
    use gpui_kit::component::dock::DockAreaState;
    use wrensmith_project::layout::{Layout, LayoutOwner};

    use super::{Files, write};
    use crate::process::tests::folders;

    /// A window can open again before the background saved what the last one left.
    #[test]
    fn what_waits_is_saved_before_it_is_read() {
        let around = tempfile::tempdir().unwrap();
        let files = Files::new(&folders(around.path()));
        for name in ["old", "new"] {
            let layout = Layout {
                name: Some(name.to_owned()),
                panels: write(&DockAreaState::default()).unwrap(),
            };
            files.add(LayoutOwner::App, layout);
        }
        let (name, _) = files.read(&LayoutOwner::App).unwrap();
        assert_eq!(name.as_deref(), Some("new"));
    }
}
