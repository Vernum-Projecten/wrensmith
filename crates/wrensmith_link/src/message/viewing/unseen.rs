// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use serde::{Deserialize, Serialize};

use crate::message::{PathInProject, Text, ThingNumber};

/// Why nobody can see a thing in the view, or move it there.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum WhyUnseen {
    /// It is hidden, or something is that it is in.
    Hidden {
        /// The one that is hidden itself.
        by: NamedThing,
    },
    /// Its size is zero, or that of something that it is in.
    NoSize {
        /// The one with that size.
        by: NamedThing,
    },
    /// A file that gives it its look is missing or broken.
    File {
        /// The file, when it has a place in the project.
        #[serde(default)]
        file: Option<PathInProject>,
    },
    /// It has a material and no mesh.
    NoMesh {},
    /// It has a mesh and no material.
    NoMaterial {},
    /// The camera looks elsewhere.
    OutOfView {},
    /// It is in the view, and smaller than a dot there.
    TooFar {},
    /// Nothing is wrong with how it looks, but it has no `Transform`, or something has none that it is in. So no tool
    /// moves it, and the game does not either.
    NoPlace {
        /// The nearest one without it.
        by: NamedThing,
    },
}

/// A thing with its name, for a sentence about it.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[expect(clippy::exhaustive_structs, reason = "the engine makes it")]
pub struct NamedThing {
    /// The thing.
    pub thing: ThingNumber,
    /// Its name, when it has one.
    #[serde(default)]
    pub name: Option<Text>,
}
