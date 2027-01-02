// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use serde::{Deserialize, Serialize};

use super::{PathInProject, SceneBytes};

/// Makes a small picture of a model or a picture of the project, for a list of files.
///
/// The engine makes one after the other, in the order of asking. It does so only without a scene in its view, so the app
/// has an engine of its own for this (ADR 0059). Without a picture the answer is
/// [`Refusal::NoPicture`](super::Refusal::NoPicture).
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct DrawSmallPicture {
    /// The file.
    pub file: PathInProject,
    /// How many pixels the picture has at each side, from 16 to 512.
    pub side: u32,
}

/// A small picture of a file, with nothing behind it.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[non_exhaustive]
pub struct SmallPicture {
    /// The picture as a PNG file.
    pub png: SceneBytes,
    /// Every file that the engine looked for, such as the textures of a model. A change of one of them makes another
    /// picture.
    pub files: Vec<PathInProject>,
}
