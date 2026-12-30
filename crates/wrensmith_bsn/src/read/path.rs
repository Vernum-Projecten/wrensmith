// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Reading the names of types, without calling itself for a type in a type.

use super::Reader;
use super::lex::Sign;
use crate::mistake::{Mistake, MistakeKind};
use crate::not_yet::NotYet;
use crate::tree::Path;

/// What was read last.
#[derive(Clone, Copy, Eq, PartialEq)]
enum Before {
    /// A name, which can have types behind it.
    Name,
    /// The end of the types of a name. Another name can follow with `::`.
    Types,
    /// A whole type or number that takes nothing more.
    Whole,
    /// A bracket that may close at once, or a comma.
    Start,
    /// A bracket or a sign that needs a type behind it.
    Need,
}

impl<'t> Reader<'t> {
    /// Reads the name of a type, with the types in it.
    pub(super) fn path(&mut self) -> Result<Path<'t>, Mistake> {
        let start = self.next.start;
        // The brackets that are open, by the one that closes each.
        let mut open: Vec<char> = Vec::new();
        let mut before = Before::Need;
        loop {
            before = match before {
                Before::Start | Before::Need => self.start_type(&mut open, before)?,
                Before::Name if self.sees('<') => self.open_types(&mut open)?,
                Before::Name | Before::Types if self.next.sign == Sign::TwoColons => {
                    self.take()?;
                    // `Handle::<Image>`, as Rust writes it in an expression.
                    if before == Before::Name && self.sees('<') {
                        self.open_types(&mut open)?
                    } else {
                        self.expect(Sign::Name)?;
                        Before::Name
                    }
                }
                Before::Name | Before::Types | Before::Whole => {
                    let Some(bracket) = open.last_mut() else {
                        break;
                    };
                    if self.sees(*bracket) {
                        self.close_types(&mut open)?
                    } else if *bracket == ']' && self.sees(';') {
                        // Only the number is still to come, so another `;` has no place.
                        self.take()?;
                        self.take_number()?;
                        Before::Whole
                    } else if *bracket != ']' && self.sees(',') {
                        self.take()?;
                        Before::Start
                    } else {
                        return Err(self.refuse(MistakeKind::WrongSign));
                    }
                }
            };
        }
        Ok(Path {
            text: self.slice(start, self.behind),
            start,
        })
    }

    fn start_type(&mut self, open: &mut Vec<char>, before: Before) -> Result<Before, Mistake> {
        let is_inside = !open.is_empty();
        match self.next.sign {
            Sign::Name | Sign::TwoColons => {
                self.take_if(Sign::TwoColons)?;
                self.expect(Sign::Name)?;
                Ok(Before::Name)
            }
            Sign::Int(_) | Sign::Bool(_) | Sign::Letter(_) if is_inside => {
                self.take()?;
                Ok(Before::Whole)
            }
            Sign::Mark('(') if is_inside => {
                self.open('(')?;
                open.push(')');
                Ok(Before::Start)
            }
            Sign::Mark('[') if is_inside => {
                self.open('[')?;
                open.push(']');
                Ok(Before::Need)
            }
            Sign::Mark(mark) if before == Before::Start && open.last() == Some(&mark) => {
                self.close_types(open)
            }
            _ => Err(self.refuse(MistakeKind::WrongSign)),
        }
    }

    fn open_types(&mut self, open: &mut Vec<char>) -> Result<Before, Mistake> {
        self.note(NotYet::Generics, self.next.start);
        self.open('<')?;
        open.push('>');
        Ok(Before::Start)
    }

    fn close_types(&mut self, open: &mut Vec<char>) -> Result<Before, Mistake> {
        let bracket = open.pop().unwrap_or('>');
        self.close(bracket)?;
        Ok(if bracket == '>' {
            Before::Types
        } else {
            Before::Whole
        })
    }

    /// Takes the length of an array.
    fn take_number(&mut self) -> Result<(), Mistake> {
        if matches!(self.next.sign, Sign::Int(_) | Sign::Name) {
            self.take().map(drop)
        } else {
            Err(self.refuse(MistakeKind::WrongSign))
        }
    }
}
