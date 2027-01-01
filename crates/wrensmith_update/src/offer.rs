// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::time::SystemTime;

use semver::Version;
use serde::{Deserialize, Serialize};

use crate::keeper::Keeper;
use crate::versions::Release;

/// Is a version that is newer than the one that runs.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Offer {
    /// The new version.
    pub version: Version,
    /// When it came out, if GitHub says so.
    pub released: Option<SystemTime>,
    /// How many bytes the download has, when there is one.
    pub size: Option<u64>,
    /// What changed since the version that runs, the newest first.
    pub changes: Vec<Change>,
    /// A page about it for the browser.
    pub page: Option<String>,
    /// The address of the new `.deb` for the browser, when [`Keeper::DebPackage`] looks after this copy.
    pub deb: Option<String>,
}

/// Is what one version changed.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Change {
    /// The version.
    pub version: Version,
    /// The words behind the version, such as the date.
    pub heading: String,
    /// The text, in Markdown.
    pub text: String,
}

impl Offer {
    pub(crate) fn new(release: &Release, keeper: Keeper) -> Self {
        let package = release.package.as_ref();
        Self {
            version: release.version.clone(),
            released: release.published,
            size: package.map(|package| package.size),
            changes: release.changes.clone(),
            page: Some(release.page.clone()).filter(|page| page.starts_with("https://")),
            deb: package
                .filter(|_| keeper == Keeper::DebPackage)
                .map(|package| package.url.clone())
                .filter(|url| url.starts_with("https://")),
        }
    }
}
