// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Reading the signs by the grammar of Bevy.

mod lex;
mod path;
mod value;

use crate::mistake::{Mistake, MistakeKind};
use crate::not_yet::{NotYet, Notes};
use crate::quotes::unquote;
use crate::tree::{Part, PartKind, Related, Value};
use lex::{Lexer, Sign, Token};

/// How much a scene may ask for. The reader refuses the rest before it takes memory for it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Limits {
    /// The most bytes of the text.
    pub bytes: usize,
    /// The most brackets inside each other, also those around the types of a type. A program
    /// that goes through the tree may call itself for each one.
    pub depth: usize,
    /// The most things and parts together.
    pub parts: usize,
    /// The most values in one part, also those inside others. A value takes much more memory than its text.
    pub values: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            bytes: 16 << 20,
            depth: 256,
            parts: 1_000_000,
            values: 1_000_000,
        }
    }
}

impl Limits {
    /// Refuses a text that is too large. Reading does this too, so call it only when something else
    /// happens to the text before.
    ///
    /// # Errors
    ///
    /// Returns [`MistakeKind::TooLarge`] with the place of the end.
    pub fn check_size(self, text: &str) -> Result<(), Mistake> {
        let end = text.len();
        if end > self.bytes {
            return Err(Mistake::at(MistakeKind::TooLarge, text, end, end));
        }
        Ok(())
    }
}

/// Gets each part of a scene while it is read, in the order of the file.
///
/// Every method does nothing by itself, so take only those that you need.
pub trait Sink<'t> {
    /// A thing begins, at the first of its signs or at the `--` behind an empty one.
    fn thing_starts(&mut self, at: usize) {
        let _: usize = at;
    }

    /// The thing has a name, a component, a template or another scene.
    fn part(&mut self, part: Part<'t>) {
        drop(part);
    }

    /// The thing has a list of other things, which follow now.
    fn list_starts(&mut self, related: Related<'t>) {
        let _: Related<'t> = related;
    }

    /// The list ends. This is the place of its bracket.
    fn list_ends(&mut self, bracket: usize) {
        let _: usize = bracket;
    }

    /// The thing ends. This is the place of the `--` behind it, when there is one.
    fn thing_ends(&mut self, separator: Option<usize>) {
        let _: Option<usize> = separator;
    }
}

/// Reads a scene like [`read_into`], and returns what the reader of Bevy would refuse.
pub(crate) fn read_notes<'t>(
    text: &'t str,
    limits: Limits,
    sink: &mut impl Sink<'t>,
) -> Result<Notes, Mistake> {
    let mut reader = Reader::new(text, limits)?;
    reader.things(sink)?;
    Ok(reader.lexer.notes)
}

/// Reads a scene, and hands on each part of it.
///
/// # Errors
///
/// Returns the first mistake, also for a scene beyond the limits. The sink may have got parts
/// already.
pub fn read_into<'t>(
    text: &'t str,
    limits: Limits,
    sink: &mut impl Sink<'t>,
) -> Result<(), Mistake> {
    read_notes(text, limits, sink).map(drop)
}

/// Reads one part of a thing, such as a component. Lists of things are no such part.
///
/// Only the editor needs this.
///
/// # Errors
///
/// Returns the first mistake, also when more than one part is there.
pub fn read_part(text: &str, limits: Limits) -> Result<Part<'_>, Mistake> {
    let mut reader = Reader::new(text, limits)?;
    match reader.part()? {
        Entry::Part(part) => reader.end_with(part),
        Entry::List(related) => {
            let end = related.start.saturating_add(related.text.len());
            let kind = MistakeKind::WrongSign;
            Err(reader.lexer.mistake(kind, end.saturating_sub(1), end))
        }
    }
}

/// Reads one value, such as `Vec3 { x: 1.0 }`.
///
/// Only the editor needs this.
///
/// # Errors
///
/// Returns the first mistake, also when more than one value is there.
pub fn read_value(text: &str, limits: Limits) -> Result<Value<'_>, Mistake> {
    let mut reader = Reader::new(text, limits)?;
    let value = reader.value()?;
    reader.end_with(value)
}

/// What a thing can have.
enum Entry<'t> {
    Part(Part<'t>),
    List(Related<'t>),
}

struct Reader<'t> {
    lexer: Lexer<'t>,
    next: Token,
    /// Where the last sign that was taken ends.
    behind: usize,
    limits: Limits,
    depth: usize,
    /// The deepest brackets since the last part began.
    deepest: usize,
    parts: usize,
    /// The values since the last part began.
    values: usize,
}

impl<'t> Reader<'t> {
    fn new(text: &'t str, limits: Limits) -> Result<Self, Mistake> {
        limits.check_size(text)?;
        let mut lexer = Lexer::new(text);
        let next = lexer.next()?;
        Ok(Self {
            lexer,
            next,
            behind: 0,
            limits,
            depth: 0,
            deepest: 0,
            parts: 0,
            values: 0,
        })
    }

    fn slice(&self, start: usize, end: usize) -> &'t str {
        self.lexer.text.get(start..end).unwrap_or_default()
    }

    fn take(&mut self) -> Result<Token, Mistake> {
        let token = self.next;
        self.behind = token.end;
        self.next = self.lexer.next()?;
        Ok(token)
    }

    fn sees(&self, mark: char) -> bool {
        self.next.sign == Sign::Mark(mark)
    }

    fn take_if(&mut self, sign: Sign) -> Result<bool, Mistake> {
        let is_there = self.next.sign == sign;
        if is_there {
            self.take()?;
        }
        Ok(is_there)
    }

    fn expect(&mut self, sign: Sign) -> Result<Token, Mistake> {
        if self.next.sign == sign {
            self.take()
        } else {
            Err(self.refuse(MistakeKind::WrongSign))
        }
    }

    /// Refuses the next sign, or the end of the text.
    fn refuse(&self, kind: MistakeKind) -> Mistake {
        if self.next.sign == Sign::End {
            return self.lexer.ends_too_early();
        }
        self.lexer.mistake(kind, self.next.start, self.next.end)
    }

    fn end_with<T>(&self, answer: T) -> Result<T, Mistake> {
        if self.next.sign == Sign::End {
            Ok(answer)
        } else {
            Err(self.refuse(MistakeKind::MoreThanOne))
        }
    }

    fn note(&mut self, what: NotYet, at: usize) {
        self.lexer.notes.add(what, at);
    }

    /// Takes a bracket that opens.
    fn open(&mut self, bracket: char) -> Result<Token, Mistake> {
        self.depth = self.depth.saturating_add(1);
        self.deepest = self.deepest.max(self.depth);
        if self.depth > self.limits.depth {
            return Err(self.refuse(MistakeKind::TooDeep));
        }
        self.expect(Sign::Mark(bracket))
    }

    /// Takes a bracket that closes.
    fn close(&mut self, bracket: char) -> Result<Token, Mistake> {
        self.depth = self.depth.saturating_sub(1);
        self.expect(Sign::Mark(bracket))
    }

    fn count_part(&mut self) -> Result<(), Mistake> {
        self.parts = self.parts.saturating_add(1);
        if self.parts > self.limits.parts {
            return Err(self.refuse(MistakeKind::TooMany));
        }
        Ok(())
    }

    fn count_value(&mut self) -> Result<(), Mistake> {
        self.values = self.values.saturating_add(1);
        if self.values > self.limits.values {
            return Err(self.refuse(MistakeKind::TooManyValues));
        }
        Ok(())
    }

    /// Reads all things of the file, with those in their lists.
    fn things(&mut self, sink: &mut impl Sink<'t>) -> Result<(), Mistake> {
        let (mut open_lists, mut in_thing) = (0_usize, false);
        loop {
            let sign = self.next.sign;
            if !in_thing {
                match sign {
                    Sign::End if open_lists == 0 => return Ok(()),
                    Sign::Mark(']') if open_lists > 0 => {
                        let end = self.close(']')?;
                        sink.list_ends(end.start);
                        open_lists = open_lists.saturating_sub(1);
                        // The thing that has this list goes on.
                        in_thing = true;
                        continue;
                    }
                    Sign::End | Sign::Mark(']') => {
                        return Err(self.refuse(MistakeKind::WrongSign));
                    }
                    _ => {}
                }
                self.count_part()?;
                sink.thing_starts(self.next.start);
                in_thing = true;
            }
            match self.next.sign {
                Sign::Mark(',') => return Err(self.refuse(MistakeKind::CommaBetweenThings)),
                Sign::TwoMinus => {
                    let separator = self.take()?;
                    if open_lists == 0 {
                        self.note(NotYet::SeveralThings, separator.start);
                    }
                    sink.thing_ends(Some(separator.start));
                    in_thing = false;
                }
                Sign::End | Sign::Mark(']') => {
                    sink.thing_ends(None);
                    in_thing = false;
                }
                _ => {
                    self.count_part()?;
                    (self.deepest, self.values) = (self.depth, 0);
                    match self.part()? {
                        Entry::Part(part) => sink.part(part),
                        Entry::List(related) => {
                            sink.list_starts(related);
                            open_lists = open_lists.saturating_add(1);
                            in_thing = false;
                        }
                    }
                }
            }
        }
    }

    /// Reads a part of a thing, or the start of a list up to its bracket.
    fn part(&mut self) -> Result<Entry<'t>, Mistake> {
        let start = self.next.start;
        let outside = self.depth;
        let kind = match self.next.sign {
            Sign::Mark('#') => {
                self.take()?;
                let name = match self.next.sign {
                    Sign::Name => self.take()?,
                    Sign::Quoted => return Err(self.refuse(MistakeKind::QuotedName)),
                    _ => return Err(self.refuse(MistakeKind::WrongSign)),
                };
                PartKind::Name(self.slice(name.start, name.end))
            }
            Sign::Mark(':') => {
                self.take()?;
                self.scene(true)?
            }
            Sign::Mark('@') => {
                self.note(NotYet::Template, start);
                self.take()?;
                if self.next.sign == Sign::Quoted {
                    self.scene(false)?
                } else {
                    let (path, fields) = self.kind_with_fields()?;
                    PartKind::Template { path, fields }
                }
            }
            Sign::Mark('~') => {
                self.note(NotYet::TemplateValue, start);
                self.take()?;
                let (path, fields) = self.kind_with_fields()?;
                PartKind::TemplateValue { path, fields }
            }
            Sign::Mark('(') => return Err(self.refuse(MistakeKind::BracketsAroundThing)),
            Sign::Mark('{') => return Err(self.refuse(MistakeKind::Code)),
            Sign::Name | Sign::TwoColons => {
                let path = self.path()?;
                if self.sees('[') {
                    let depth = self.deepest.saturating_sub(outside);
                    let bracket = self.open('[')?;
                    return Ok(Entry::List(Related {
                        path,
                        text: self.slice(start, bracket.end),
                        start,
                        depth,
                    }));
                }
                let fields = self.fields_of(path)?;
                PartKind::Component { path, fields }
            }
            _ => return Err(self.refuse(MistakeKind::WrongSign)),
        };
        Ok(Entry::Part(Part {
            kind,
            text: self.slice(start, self.behind),
            start,
            depth: self.deepest.saturating_sub(outside),
        }))
    }

    /// Reads the file of another scene.
    fn scene(&mut self, cached: bool) -> Result<PartKind<'t>, Mistake> {
        match self.next.sign {
            Sign::Quoted => {
                let path = self.take()?;
                let inside = path.start.saturating_add(1)..path.end.saturating_sub(1);
                let file = unquote(self.slice(inside.start, inside.end));
                Ok(PartKind::Scene { cached, file })
            }
            Sign::Mark('{') => Err(self.refuse(MistakeKind::Code)),
            _ => Err(self.refuse(MistakeKind::WrongSign)),
        }
    }

    /// Refuses what can only follow in Rust, such as `.clone()`.
    fn refuse_code(&self) -> Result<(), Mistake> {
        if matches!(self.next.sign, Sign::Mark('.' | '!' | '|' | '?')) {
            Err(self.refuse(MistakeKind::Code))
        } else {
            Ok(())
        }
    }
}
