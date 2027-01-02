// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Why an edit was refused, and the way to a value.

use std::fmt;

use wrensmith_bsn::{Mistake, MistakeKind, is_name};

use crate::document::{Broken, ThingId};

/// A reason why an edit was refused. The scene is then as it was.
#[derive(Clone, Debug, Eq, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum EditError {
    /// The thing is gone, or was never in this scene.
    #[error("the thing {0} is not in the scene")]
    NoThing(ThingId),
    /// The thing has no part with this key.
    #[error("the thing {0} does not have this part")]
    NoPart(ThingId),
    /// The thing has a part with this key already.
    #[error("the thing {0} has this part already")]
    PartIsThere(ThingId),
    /// The text that was given is wrong. The line is one of that text.
    #[error("the text cannot be used")]
    Text(#[source] Mistake),
    /// A text that must be a component, a template or another scene is something else.
    #[error("this is no component, no template and no other scene")]
    NotAPart,
    /// The type of a relationship is not written as one.
    #[error("this is no type for a list of things")]
    NotARelationship,
    /// This other thing has the same name, and something points to it. So nobody can say which of
    /// the two is meant, and the name cannot change or go.
    #[error(
        "the thing {0} has this name too, and something points to it. Change one of the two names in the file first"
    )]
    NameIsTaken(ThingId),
    /// Something points to the thing by its name, so it cannot go without one.
    #[error("something points to this thing by its name")]
    NameIsNeeded(ThingId),
    /// The part has no values, because it is a name or another scene.
    #[error("this part has no values")]
    NoValues,
    /// A step of the way leads to nothing. The number counts the steps that are there.
    ///
    /// The file only has the values that differ. So give the whole value of the first step that
    /// is missing, with its type, or run the command with [`Types`](crate::Types).
    #[error("the value on this way is not written in the file, after {0} steps")]
    ValueNotWritten(usize),
    /// A step names a field where values have no names, or a number where they have some. The
    /// number counts the steps that are right.
    #[error("the way to the value does not fit what is there, after {0} steps")]
    WrongStep(usize),
    /// A value without a name in front of others can not be left out, only the last one can.
    #[error("only the last value without a name can be left out")]
    NotTheLast,
    /// The value is no list, so it has no rows.
    #[error("this value is no list")]
    NotAList,
    /// The list has no row with this number, counted from 0.
    #[error("the list has no row {0}")]
    NoRow(usize),
    /// The row with this number is not the one that was meant, because the list changed since.
    #[error("row {0} of the list is another one now")]
    OtherRow(usize),
    /// A thing would be inside itself.
    #[error("a thing cannot move into itself")]
    IntoItself,
    /// The command names nothing to change.
    #[error("nothing was named")]
    Nothing,
    /// The scene would have more brackets inside each other than the reader takes.
    #[error("the scene would have too many things inside each other")]
    TooDeep,
    /// The scene would be larger than the reader takes.
    #[error("the scene would become too large")]
    SceneTooLarge,
    /// The steps of undo do not fit the scene.
    #[error(transparent)]
    Broken(#[from] Broken),
}

impl From<Mistake> for EditError {
    fn from(mistake: Mistake) -> Self {
        match mistake.kind {
            MistakeKind::TooLarge | MistakeKind::TooMany => Self::SceneTooLarge,
            MistakeKind::TooDeep => Self::TooDeep,
            _ => Self::Text(mistake),
        }
    }
}

/// A step on the way to a value.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum Step {
    /// The value with this name.
    Name(String),
    /// The value of a template with this name, which has `@` before it in the file. The component that
    /// the template makes can have a value with the same name.
    Property(String),
    /// A value without a name, counted from 0.
    Number(usize),
}

/// The way to a value in a component, such as `translation.x`, `0.size` or `@floors`.
///
/// ```
/// use wrensmith_scene::FieldPath;
///
/// let path: FieldPath = "translation.x".parse()?;
/// assert_eq!(path.steps().len(), 2);
/// # Ok::<(), wrensmith_scene::FieldPathError>(())
/// ```
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct FieldPath(Vec<Step>);

/// A text is no way to a value.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
#[error("the way to a value has names and numbers with points between them")]
pub struct FieldPathError;

impl FieldPath {
    pub(crate) const fn from_steps(steps: Vec<Step>) -> Self {
        Self(steps)
    }

    /// Returns the steps, from the outside to the inside.
    #[must_use]
    pub fn steps(&self) -> &[Step] {
        &self.0
    }
}

impl std::str::FromStr for FieldPath {
    type Err = FieldPathError;

    fn from_str(text: &str) -> Result<Self, FieldPathError> {
        let step = |step: &str| {
            if let Ok(number) = step.parse()
                && step.bytes().all(|byte| byte.is_ascii_digit())
            {
                Ok(Step::Number(number))
            } else if is_name(step) {
                Ok(Step::Name(step.to_owned()))
            } else if let Some(name) = step.strip_prefix('@').filter(|name| is_name(name)) {
                Ok(Step::Property(name.to_owned()))
            } else {
                Err(FieldPathError)
            }
        };
        text.split('.')
            .map(step)
            .collect::<Result<_, _>>()
            .map(Self)
    }
}

impl fmt::Display for FieldPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (place, step) in self.0.iter().enumerate() {
            if place > 0 {
                f.write_str(".")?;
            }
            match step {
                Step::Name(name) => f.write_str(name)?,
                Step::Property(name) => write!(f, "@{name}")?,
                Step::Number(number) => number.fmt(f)?,
            }
        }
        Ok(())
    }
}
