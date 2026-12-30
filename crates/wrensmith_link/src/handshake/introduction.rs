// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeSet;

use semver::Version;
use serde::{Deserialize, Serialize};

use crate::message::{QUESTIONS, Question};

/// What an engine says about itself.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Introduction {
    /// The version of the engine.
    pub engine: Version,
    /// The version of Bevy inside it.
    pub bevy: Version,
    /// What it can do.
    pub abilities: Abilities,
}

/// The questions that an engine can answer, by their names on the wire.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(transparent)]
pub struct Abilities(BTreeSet<String>);

impl Abilities {
    /// Returns every question that this version of the crate knows.
    #[must_use]
    pub fn all() -> Self {
        Self(QUESTIONS.iter().map(|name| (*name).to_owned()).collect())
    }

    /// Takes a question out, for an engine whose Bevy cannot do it.
    #[must_use]
    pub fn without<Q: Question>(mut self) -> Self {
        self.0.remove(Q::NAME);
        self
    }

    /// Returns whether the engine can answer this question.
    #[must_use]
    pub fn has<Q: Question>(&self) -> bool {
        self.0.contains(Q::NAME)
    }
}
