// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use semver::Version;
use serde::{Deserialize, Serialize};

/// The newest version of the protocol that this version of Wrensmith speaks.
///
/// It goes up when a message changes its meaning. A new message or field does not need that. Since 2, the app holds the
/// scenes and the engine only shows one (ADR 0048).
pub const PROTOCOL: u32 = 2;

/// The oldest version of the protocol that this version of Wrensmith speaks.
pub const OLDEST_PROTOCOL: u32 = 2;

/// The versions of the protocol that one side speaks.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct Protocols {
    pub(crate) oldest: u32,
    pub(crate) newest: u32,
}

/// Why the app does not welcome an engine.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum WhyNot {
    /// The engine only speaks older versions of the protocol.
    EngineTooOld,
    /// The engine only speaks newer versions of the protocol.
    EngineTooNew,
    /// The engine has another Bevy than the project.
    OtherBevy,
    /// A reason of a later version.
    #[serde(other)]
    Unknown,
}

impl Protocols {
    pub(crate) const OURS: Self = Self {
        oldest: OLDEST_PROTOCOL,
        newest: PROTOCOL,
    };

    /// Returns the newest version that both speak. This is what the app speaks.
    pub(crate) fn in_common(self, engine: Self) -> Result<u32, WhyNot> {
        if engine.newest < self.oldest {
            Err(WhyNot::EngineTooOld)
        } else if engine.oldest > self.newest {
            Err(WhyNot::EngineTooNew)
        } else {
            Ok(self.newest.min(engine.newest))
        }
    }
}

/// Whether two versions of Bevy open the same projects. Its minor versions break them, and
/// each version before a release can break them too.
pub(crate) fn same_line(one: &Version, other: &Version) -> bool {
    (one.major, one.minor) == (other.major, other.minor)
        && one.pre == other.pre
        && (one.pre.is_empty() || one.patch == other.patch)
}
