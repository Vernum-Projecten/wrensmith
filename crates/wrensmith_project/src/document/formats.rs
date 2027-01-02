// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The versions of every kind of file that is ours.
//!
//! Each kind has its own, so one can change without the others. A change of the form gives it the next
//! number. Until 1.0.0 nothing reads an older one (ADR 0058).

use super::Format;
use crate::layout::PANELS;

/// `settings.toml` of the user, and the settings of a project on this computer.
pub(crate) const SETTINGS: Format = Format {
    version: 1,
    needs: None,
};

/// `wrensmith.toml`. The version belongs to the whole file and not only to its settings, so
/// everything that reads or writes this file uses this format.
pub(crate) const PROJECT: Format = Format {
    version: 1,
    needs: None,
};

/// `windows.toml`, the places of windows.
pub(crate) const WINDOWS: Format = Format {
    version: 1,
    needs: None,
};

/// The files in `layouts`, which say where the panels of a window were.
pub(crate) const LAYOUT: Format = Format {
    version: 1,
    needs: Some(PANELS),
};

/// `layouts.toml`, the layouts that a person saved under a name.
pub(crate) const NAMED_LAYOUTS: Format = Format {
    version: 1,
    needs: None,
};
