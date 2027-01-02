// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use semver::Version;
use serde::{Deserialize, Serialize};

/// The number of the protocol. An app and an engine only work together when both have the same one.
///
/// It goes up when a message that exists changes. A new message does not need that.
pub const PROTOCOL: u32 = 3;

/// Why the app does not welcome an engine.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum WhyNot {
    /// The engine comes from a Wrensmith with another protocol.
    OtherVersion,
    /// The engine has another Bevy than the project.
    OtherBevy,
}

/// Whether two versions of Bevy open the same projects. Its minor versions break them, and
/// each version before a release can break them too.
pub(crate) fn same_line(one: &Version, other: &Version) -> bool {
    (one.major, one.minor) == (other.major, other.minor)
        && one.pre == other.pre
        && (one.pre.is_empty() || one.patch == other.patch)
}
