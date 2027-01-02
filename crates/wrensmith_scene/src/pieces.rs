// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The pieces of a scene as they go to another process or to the disk.

use std::borrow::Cow;

use serde::{Deserialize, Serialize};
use wrensmith_bsn::trivia::{is_trivia, next_piece};
use wrensmith_bsn::{Limits, read_part};

use crate::document::{Frame, Kind, ListId, Listed, Part};
use crate::text::Text;

#[derive(Deserialize, Serialize)]
pub(crate) struct KeptFrame<'a> {
    #[serde(borrow)]
    gap: Cow<'a, str>,
    #[serde(borrow)]
    lead: Cow<'a, str>,
    #[serde(borrow)]
    rest: Cow<'a, str>,
    separator: bool,
}

#[derive(Deserialize, Serialize)]
pub(crate) struct KeptPart<'a> {
    #[serde(borrow)]
    gap: Cow<'a, str>,
    #[serde(borrow)]
    text: Cow<'a, str>,
    /// The list that begins here, and its end.
    #[serde(borrow)]
    list: Option<(u64, Cow<'a, str>)>,
}

/// The data does not fit together.
#[derive(Debug)]
pub(crate) struct Damaged;

pub(crate) fn text(text: &Text) -> Cow<'_, str> {
    Cow::Borrowed(text.as_str())
}

/// Takes a piece that may hold only space and comments.
pub(crate) fn trivia(text: &str) -> Result<Text, Damaged> {
    if is_trivia(text) {
        Ok(Text::from(text))
    } else {
        Err(Damaged)
    }
}

impl<'a> KeptFrame<'a> {
    pub(crate) fn of(frame: &'a Frame) -> Self {
        Self {
            gap: text(&frame.gap),
            lead: text(&frame.lead),
            rest: text(&frame.rest),
            separator: frame.separator,
        }
    }

    pub(crate) fn open(&self) -> Result<Frame, Damaged> {
        Ok(Frame {
            gap: trivia(&self.gap)?,
            lead: trivia(&self.lead)?,
            rest: trivia(&self.rest)?,
            separator: self.separator,
        })
    }
}

impl<'a> KeptPart<'a> {
    pub(crate) fn of(part: &'a Part) -> Self {
        let list = match &part.kind {
            Kind::List(listed) => Some((listed.list.0, text(&listed.close))),
            _ => None,
        };
        Self {
            gap: text(&part.gap),
            text: text(&part.text),
            list,
        }
    }

    pub(crate) fn open(&self) -> Result<Part, Damaged> {
        let gap = trivia(&self.gap)?;
        let whole = Text::from(&*self.text);
        let Some((list, close)) = &self.list else {
            return Part::read(gap, whole).map_err(|_mistake| Damaged);
        };
        let path = self.text.strip_suffix('[').ok_or(Damaged)?;
        let depth = read_part(path, Limits::default()).map_err(|_mistake| Damaged)?;
        let mut start = 0;
        while let Some(found) = next_piece(path, start).filter(|found| found.piece.is_trivia()) {
            start = found.end;
        }
        trivia(close.strip_prefix(']').ok_or(Damaged)?)?;
        let kind = Kind::List(Box::new(Listed {
            list: ListId(*list),
            close: Text::from(&**close),
        }));
        let end = whole.len();
        Ok(Part::new(gap, whole, start..end, depth.depth, kind))
    }
}
