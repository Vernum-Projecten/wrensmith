// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::any::TypeId;
use std::fmt;

use bevy::asset::io::AssetSourceId;
use bevy::asset::{AssetPath, AssetServer, UntypedHandle};

/// Lets Bevy load the files that a scene names.
#[derive(Clone)]
pub struct Files {
    server: AssetServer,
    /// Where a path without a source leads.
    source: AssetSourceId<'static>,
}

impl fmt::Debug for Files {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Files")
            .field("source", &self.source)
            .finish_non_exhaustive()
    }
}

impl Files {
    /// Takes a path as Bevy does.
    #[must_use]
    pub const fn new(server: AssetServer) -> Self {
        Self::in_source(server, AssetSourceId::Default)
    }

    /// Takes a path without a source as one in this source. An editor gives each project its own.
    #[must_use]
    pub const fn in_source(server: AssetServer, source: AssetSourceId<'static>) -> Self {
        Self { server, source }
    }

    /// Returns a path as Bevy needs it.
    #[must_use]
    pub fn whole(&self, path: AssetPath<'static>) -> AssetPath<'static> {
        match path.source() {
            AssetSourceId::Default => path.with_source(self.source.clone()),
            AssetSourceId::Name(_) => path,
        }
    }

    /// Returns a path as a scene names it.
    #[must_use]
    pub fn as_written(&self, path: &AssetPath<'_>) -> AssetPath<'static> {
        let path = path.clone_owned();
        if *path.source() == self.source {
            path.with_source(AssetSourceId::Default)
        } else {
            path
        }
    }

    /// Asks for a file of this kind.
    #[must_use]
    pub fn load(&self, kind: TypeId, path: AssetPath<'static>) -> UntypedHandle {
        let loads = self.server.load_builder();
        loads.load_erased(kind, self.whole(path))
    }
}
