// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use serde::{Deserialize, Serialize};

use crate::message::PathInProject;

/// Throws away the unsaved edits that a crash left of a scene, for a scene that ends the engine
/// each time it comes back. It works too when there are none.
///
/// A scene that is open stays as it is, and its unsaved edits are kept again from then on.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ForgetWork {
    /// The file of the scene.
    pub scene: PathInProject,
}
