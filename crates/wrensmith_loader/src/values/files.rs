// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::any::TypeId;
use std::fmt;
use std::path::Path;

use bevy::asset::io::AssetSourceId;
use bevy::asset::{AssetPath, AssetServer, UntypedHandle};

use crate::left_out::Why;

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

    /// Returns the path of another scene, as a scene in one of these files names it.
    ///
    /// # Errors
    ///
    /// Returns why the path is left out.
    pub fn scene(&self, file: &str, from: &AssetSourceId<'_>) -> Result<AssetPath<'static>, Why> {
        let path = AssetPath::try_parse(file).map_err(|_problem| Why::NoPath)?;
        if path.label().is_some() {
            return Err(Why::PartOfAFile);
        }
        let is_elsewhere = match (&self.source, path.source()) {
            // A game knows nothing of the source that an editor has for its files.
            (AssetSourceId::Name(_), AssetSourceId::Name(_)) => true,
            (AssetSourceId::Name(_), AssetSourceId::Default) => false,
            (AssetSourceId::Default, source) => source != from,
        };
        // Bevy refuses such a path when a game loads it, and has no check for a loader.
        if is_elsewhere || path.is_unapproved() {
            return Err(Why::Outside);
        }
        // `a/../b.bsn` and `b.bsn` are one file.
        let path = AssetPath::from_path(Path::new("")).resolve(&path);
        Ok(self.whole(path))
    }

    /// Asks for a file of this kind.
    #[must_use]
    pub fn load(&self, kind: TypeId, path: AssetPath<'static>) -> UntypedHandle {
        let loads = self.server.load_builder();
        loads.load_erased(kind, self.whole(path))
    }
}
