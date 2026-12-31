// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::Path;

use gpui_updater_core::{Ownership, OwnershipHints, install};

/// Says who looks after this installation.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Keeper {
    /// The app replaces itself.
    App,
    /// A package manager installed the app and has to update it. The app only tells about a version.
    Manager {
        /// The name of the package manager, such as `apt`.
        name: String,
        /// The command that a person can use, when it is known.
        command: Option<String>,
    },
    /// The app did not come from one of our packages, as when somebody built it. It only tells.
    Unknown,
}

impl Keeper {
    pub(crate) fn of(installed: &Path) -> Self {
        let owner = install::ownership(installed, &OwnershipHints::new());
        if owner.is_self_update() {
            return Self::App;
        }
        let name = match &owner {
            Ownership::Managed { manager, .. } => manager.name().to_owned(),
            other => other.to_string(),
        };
        Self::Manager {
            name,
            command: owner.update_command(),
        }
    }
}
