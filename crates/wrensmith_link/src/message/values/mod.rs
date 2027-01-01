// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the inspector asks about the parts of a thing.
//!
//! Only the engine knows the types of Bevy and of the game. What a type is stays the same as long as the
//! engine runs, so the app asks for it once. What its values are changes with every edit.

mod now;
mod types;

pub use now::{
    LeftOutPart, PartFrom, PartNow, ReadValues, ThingValues, ValueNow, WhyLeftOut, WhyLocked,
};
pub use types::{
    ChoiceInfo, DescribeTypes, DescribedTypes, FieldInfo, TypeInfo, ValueKind, ValueLimits,
};
