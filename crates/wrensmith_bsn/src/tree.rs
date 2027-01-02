// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A scene as a tree. It borrows its texts from the file.

use std::borrow::Cow;

use crate::trivia::{Piece, next_piece};
use crate::{Limits, Mistake, Sink, read_into};

/// A whole scene.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene<'t> {
    /// The things that belong to no other thing.
    pub things: Vec<Thing<'t>>,
}

/// A thing, which becomes an entity in the game.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Thing<'t> {
    /// Its name, components, templates and other scenes, in the order of the file. A later one
    /// goes over an earlier one.
    pub parts: Vec<Part<'t>>,
    /// Its lists of other things, such as `Children`.
    pub lists: Vec<(Related<'t>, Vec<Thing<'t>>)>,
}

impl<'t> Thing<'t> {
    /// Returns the name behind `#`.
    #[must_use]
    pub fn name(&self) -> Option<&'t str> {
        self.parts.iter().rev().find_map(|part| match part.kind {
            PartKind::Name(name) => Some(name),
            _ => None,
        })
    }
}

/// The start of a list of things, such as `Children [`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Related<'t> {
    /// The type of the relationship.
    pub path: Path<'t>,
    /// All of it, up to and with the bracket.
    pub text: &'t str,
    /// Its place in the file.
    pub start: usize,
    /// How many brackets stand inside each other in its type.
    pub depth: usize,
}

/// A part of a thing.
#[derive(Clone, Debug, PartialEq)]
pub struct Part<'t> {
    /// What it is.
    pub kind: PartKind<'t>,
    /// All of it, as it is written.
    pub text: &'t str,
    /// Its place in the file.
    pub start: usize,
    /// How many brackets stand inside each other in it.
    pub depth: usize,
}

/// The kinds of parts that a thing can have.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum PartKind<'t> {
    /// `#Door`
    Name(&'t str),
    /// Another scene that this thing starts from, `:"door.bsn"` or `@"door.bsn"`.
    Scene {
        /// Whether Bevy keeps the finished scene for the next time, which `:` asks for.
        cached: bool,
        /// The path of the file, as Bevy finds an asset.
        file: Cow<'t, str>,
    },
    /// `Transform { x: 1.0 }`
    Component {
        /// The type.
        path: Path<'t>,
        /// The values that differ.
        fields: Fields<'t>,
    },
    /// `@village::House { size: 3 }`, a component that brings its scene, or a function.
    Template {
        /// The type or the function.
        path: Path<'t>,
        /// Its values.
        fields: Fields<'t>,
    },
    /// `~HandleTemplate("a.png")`
    TemplateValue {
        /// The type of the template.
        path: Path<'t>,
        /// Its values.
        fields: Fields<'t>,
    },
}

/// The name of a type, with the types in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Path<'t> {
    /// The name as it is written.
    pub text: &'t str,
    /// Its place in the file.
    pub start: usize,
}

impl<'t> Path<'t> {
    /// Returns the name as Bevy registers it, without `::` at the start, space and comments.
    ///
    /// ```
    /// let part = wrensmith_bsn::read_part("::a :: B::<c::D>", Default::default())?;
    /// let wrensmith_bsn::PartKind::Component { path, .. } = part.kind else {
    ///     return Ok(());
    /// };
    /// assert_eq!(path.type_path(), "a::B<c::D>");
    /// # Ok::<(), wrensmith_bsn::Mistake>(())
    /// ```
    #[must_use]
    pub fn type_path(&self) -> Cow<'t, str> {
        let text = self.text.strip_prefix("::").unwrap_or(self.text);
        let is_plain = |sign: char| sign.is_alphanumeric() || matches!(sign, '_' | ':');
        if text.chars().all(is_plain) {
            return Cow::Borrowed(text);
        }
        let (mut out, mut at) = (String::with_capacity(text.len()), 0);
        while let Some(found) = next_piece(text, at) {
            if !matches!(found.piece, Piece::Space) && !found.piece.is_trivia() {
                out.push_str(text.get(at..found.end).unwrap_or_default());
            }
            at = found.end;
        }
        // The two forms of Rust for the same type, and what Bevy puts behind a comma.
        Cow::Owned(
            out.replace("::<", "<")
                .replace(",>", ">")
                .replace(',', ", ")
                .replace(", )", ",)")
                .replace(';', "; "),
        )
    }
}

/// The values of a type. Those that are not there keep what the type gives them.
#[derive(Clone, Debug, PartialEq)]
pub enum Fields<'t> {
    /// Only the name of the type.
    None,
    /// `{ x: 1.0, y: 2.0 }`
    Named {
        /// The place behind the first bracket.
        inside: usize,
        /// The values.
        values: Vec<NamedValue<'t>>,
        /// The place of the last bracket.
        end: usize,
    },
    /// `(1.0, 2.0)`
    Listed {
        /// The place behind the first bracket.
        inside: usize,
        /// The values.
        values: Vec<ListedValue<'t>>,
        /// The place of the last bracket.
        end: usize,
    },
}

/// A value with a name.
#[derive(Clone, Debug, PartialEq)]
pub struct NamedValue<'t> {
    /// The name of the field.
    pub name: &'t str,
    /// Whether `@` stands before it, for a value of the template itself.
    pub is_property: bool,
    /// The place of the name, or of the `@`.
    pub start: usize,
    /// The value.
    pub value: Value<'t>,
    /// The place of the comma behind it.
    pub comma: Option<usize>,
}

/// A value without a name.
#[derive(Clone, Debug, PartialEq)]
pub struct ListedValue<'t> {
    /// The value.
    pub value: Value<'t>,
    /// The place of the comma behind it.
    pub comma: Option<usize>,
}

/// A value, as it is written and as it is meant.
#[derive(Clone, Debug, PartialEq)]
pub struct Value<'t> {
    /// What it means.
    pub kind: ValueKind<'t>,
    /// All of it, as it is written.
    pub text: &'t str,
    /// Its place in the file.
    pub start: usize,
}

/// The type that stands for a list of values, with a value for each row. Bevy has no form of its own yet.
pub const LIST: &str = "wrensmith_loader::List";

/// The type that stands for two values that belong together, in a row of a [`LIST`].
pub const PAIR: &str = "wrensmith_loader::Pair";

impl<'t> Value<'t> {
    /// Returns the rows, when this is a list of values.
    ///
    /// ```
    /// let value = wrensmith_bsn::read_value("wrensmith_loader::List(1, 2)", Default::default())?;
    /// assert_eq!(value.rows().map(<[_]>::len), Some(2));
    /// # Ok::<(), wrensmith_bsn::Mistake>(())
    /// ```
    #[must_use]
    pub fn rows(&self) -> Option<&[ListedValue<'t>]> {
        self.values_of(LIST)
    }

    /// Returns two values that belong together.
    #[must_use]
    pub fn pair(&self) -> Option<(&ListedValue<'t>, &ListedValue<'t>)> {
        match self.values_of(PAIR)? {
            [first, second] => Some((first, second)),
            _ => None,
        }
    }

    fn values_of(&self, name: &str) -> Option<&[ListedValue<'t>]> {
        match &self.kind {
            ValueKind::Type {
                path,
                fields: Fields::Listed { values, .. },
            } if path.type_path() == name => Some(values),
            _ => None,
        }
    }
}

/// The kinds of values.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum ValueKind<'t> {
    /// A whole number.
    Int(i128),
    /// Any other number.
    Float(f64),
    /// `true` or `false`.
    Bool(bool),
    /// A text. For a field with a file, it is the path of an asset.
    Text(Cow<'t, str>),
    /// `'a'`
    Letter(char),
    /// The name of another thing in this file, `#Door`.
    Reference(&'t str),
    /// A type, or the choice of an enum.
    Type {
        /// The type. For an enum, the choice stands at its end.
        path: Path<'t>,
        /// Its values.
        fields: Fields<'t>,
    },
    /// Several values without a type.
    Tuple {
        /// The place behind the first bracket.
        inside: usize,
        /// The values.
        values: Vec<ListedValue<'t>>,
        /// The place of the last bracket.
        end: usize,
    },
    /// `0..3` or `0..=3`
    Range {
        /// Where it starts.
        from: Box<Value<'t>>,
        /// Where it ends.
        to: Box<Value<'t>>,
        /// Whether the end belongs to it.
        with_end: bool,
    },
}

/// Reads a scene with the usual [`Limits`].
///
/// # Errors
///
/// Returns the first mistake, with its line.
pub fn read(text: &str) -> Result<Scene<'_>, Mistake> {
    let mut builder = Builder::default();
    read_into(text, Limits::default(), &mut builder)?;
    Ok(Scene {
        things: builder.done,
    })
}

/// Puts the parts together. A list waits here while its things are read.
#[derive(Default)]
struct Builder<'t> {
    /// The finished things of the list that is read now.
    done: Vec<Thing<'t>>,
    thing: Thing<'t>,
    outside: Vec<(Vec<Thing<'t>>, Thing<'t>, Related<'t>)>,
}

impl<'t> Sink<'t> for Builder<'t> {
    fn part(&mut self, part: Part<'t>) {
        self.thing.parts.push(part);
    }

    fn list_starts(&mut self, related: Related<'t>) {
        let (done, thing) = (
            std::mem::take(&mut self.done),
            std::mem::take(&mut self.thing),
        );
        self.outside.push((done, thing, related));
    }

    fn list_ends(&mut self, _: usize) {
        if let Some((done, thing, related)) = self.outside.pop() {
            let things = std::mem::replace(&mut self.done, done);
            self.thing = thing;
            self.thing.lists.push((related, things));
        }
    }

    fn thing_ends(&mut self, _: Option<usize>) {
        self.done.push(std::mem::take(&mut self.thing));
    }
}
