// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use serde::{Deserialize, Serialize};

/// A number that is neither infinite nor no number at all.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, PartialOrd, Serialize)]
#[serde(try_from = "f32", into = "f32")]
pub struct Amount(f32);

/// A place in the world of a scene, a distance in it, or a factor for each axis.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Position {
    x: Amount,
    y: Amount,
    z: Amount,
}

impl Amount {
    /// Returns the number, or nothing when it is infinite or no number.
    #[must_use]
    pub fn new(number: f32) -> Option<Self> {
        number.is_finite().then_some(Self(number))
    }

    /// Returns the number.
    #[must_use]
    pub const fn get(self) -> f32 {
        self.0
    }
}

impl Position {
    /// Returns the place, or nothing when a number is infinite or no number.
    #[must_use]
    pub fn new(x: f32, y: f32, z: f32) -> Option<Self> {
        Some(Self {
            x: Amount::new(x)?,
            y: Amount::new(y)?,
            z: Amount::new(z)?,
        })
    }

    /// Returns the number of each axis.
    #[must_use]
    pub const fn get(self) -> [f32; 3] {
        [self.x.0, self.y.0, self.z.0]
    }
}

impl TryFrom<f32> for Amount {
    type Error = &'static str;

    fn try_from(number: f32) -> Result<Self, Self::Error> {
        Self::new(number).ok_or("no proper number")
    }
}

impl From<Amount> for f32 {
    fn from(amount: Amount) -> Self {
        amount.0
    }
}
