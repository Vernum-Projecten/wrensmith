// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Where the panels of a window were, and the layouts that a person saved under a name.
//!
//! [`LayoutFiles`] keeps one file for each project and one for the app without a project, so
//! that a damaged file costs one layout. The named layouts stand together in a file of their
//! own, because a person uses them in every project.

mod file;
mod named;

pub(crate) use file::PANELS;
pub use file::{Layout, LayoutError, LayoutFiles, LayoutOwner};
pub use named::NamedLayout;
