// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::any::TypeId;
use std::collections::HashMap;
use std::fmt;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use bevy::asset::io::AssetSourceId;
use bevy::asset::uuid::Uuid;
use bevy::asset::{AssetPath, AssetServer, UntypedAssetId, UntypedHandle};
use bevy::tasks::futures::now_or_never;

use crate::left_out::Why;

/// Lets Bevy load the files that a scene names.
#[derive(Clone)]
pub struct Files {
    server: AssetServer,
    /// Where a path without a source leads.
    source: AssetSourceId<'static>,
    /// The paths that were asked for, when nothing may be loaded.
    names: Option<Arc<Mutex<Names>>>,
}

type Names = HashMap<UntypedAssetId, AssetPath<'static>>;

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
        Self {
            server,
            source,
            names: None,
        }
    }

    /// Makes one that loads nothing. Its handles are only good for [`path_of`](Self::path_of).
    ///
    /// Bevy reads a file that failed again each time that somebody asks for it.
    #[must_use]
    pub fn only_names(&self) -> Self {
        Self {
            names: Some(Arc::default()),
            ..self.clone()
        }
    }

    /// Returns the path of the file behind a handle.
    #[must_use]
    pub fn path_of(&self, handle: &UntypedHandle) -> Option<AssetPath<'static>> {
        let of_server = handle.path().map(AssetPath::clone_owned);
        of_server.or_else(|| {
            let names = self.names.as_ref()?.lock();
            names
                .unwrap_or_else(PoisonError::into_inner)
                .get(&handle.id())
                .cloned()
        })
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

    /// Whether something in this program loads such a file, by the rule of Bevy: the loader of a file makes each
    /// part of it behind `#`, and the kind of that part says nothing about the loader.
    pub(crate) fn has_loader(&self, kind: TypeId, path: &AssetPath<'static>) -> bool {
        // A loader that does not answer at once is one that a plugin announced, and Bevy waits for it.
        if path.label().is_some() {
            let loader = self.server.get_path_asset_loader(path.clone());
            now_or_never(loader).is_none_or(|loader| loader.is_ok())
        } else {
            let loader = self.server.get_asset_loader_with_asset_type_id(kind);
            now_or_never(loader).is_none_or(|loader| loader.is_ok())
        }
    }

    /// Asks for a file of this kind.
    #[must_use]
    pub fn load(&self, kind: TypeId, path: AssetPath<'static>) -> UntypedHandle {
        let path = self.whole(path);
        let Some(names) = &self.names else {
            return self.server.load_builder().load_erased(kind, path);
        };
        let mut names = names.lock().unwrap_or_else(PoisonError::into_inner);
        let count = u128::try_from(names.len()).unwrap_or(u128::MAX);
        let handle = UntypedHandle::Uuid {
            type_id: kind,
            uuid: Uuid::from_u128(u128::MAX.saturating_sub(count)),
        };
        names.insert(handle.id(), path);
        handle
    }
}
