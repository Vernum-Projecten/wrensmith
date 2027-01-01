// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Splitting the text into signs.

use crate::mistake::{Mistake, MistakeKind};
use crate::not_yet::{NotYet, Notes};
use crate::quotes::{continues_name, starts_name, unquote};
use crate::trivia::{Piece, next_piece, next_trivia};
use crate::work::looked_at;

/// The endings that Rust allows behind a whole number.
const WHOLE: [&str; 12] = [
    "u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128", "isize",
];

/// The endings that Rust allows behind any number in tens.
const BROKEN: [&str; 2] = ["f32", "f64"];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Sign {
    Name,
    Bool(bool),
    Quoted,
    Letter(char),
    Int(i128),
    Float(f64),
    /// `--`
    TwoMinus,
    /// `::`
    TwoColons,
    /// `..`
    Range,
    /// `..=`
    RangeWithEnd,
    /// Any other sign of ASCII, such as `{`.
    Mark(char),
    End,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Token {
    pub(crate) sign: Sign,
    pub(crate) start: usize,
    pub(crate) end: usize,
}

#[derive(Debug)]
pub(crate) struct Lexer<'t> {
    pub(crate) text: &'t str,
    at: usize,
    pub(crate) notes: Notes,
}

impl<'t> Lexer<'t> {
    pub(crate) fn new(text: &'t str) -> Self {
        let mut notes = Notes::default();
        let mark = text.starts_with('\u{feff}');
        if mark {
            notes.add(NotYet::ByteOrderMark, 0);
        }
        Self {
            text,
            at: if mark { '\u{feff}'.len_utf8() } else { 0 },
            notes,
        }
    }

    pub(crate) fn mistake(&self, kind: MistakeKind, start: usize, end: usize) -> Mistake {
        Mistake::at(kind, self.text, start, end)
    }

    /// Points to the last line that has something, because that is where a person looks.
    pub(crate) fn ends_too_early(&self) -> Mistake {
        let end = self.text.trim_end().len();
        self.mistake(MistakeKind::EndsTooEarly, end, end)
    }

    fn rest(&self) -> &'t str {
        self.text.get(self.at..).unwrap_or_default()
    }

    pub(crate) fn next(&mut self) -> Result<Token, Mistake> {
        let start = self.skip_trivia()?;
        let sign = self.sign(start)?;
        Ok(Token {
            sign,
            start,
            end: self.at,
        })
    }

    /// Goes to the next sign, and returns where it begins.
    fn skip_trivia(&mut self) -> Result<usize, Mistake> {
        while let Some(found) = next_trivia(self.text, self.at) {
            if !found.closed {
                let start = self.at;
                let end = start.saturating_add(2);
                return Err(self.mistake(MistakeKind::OpenComment, start, end));
            }
            if found.piece != Piece::Space {
                self.notes.add(NotYet::Comment, self.at);
            }
            self.at = found.end;
        }
        Ok(self.at)
    }

    fn sign(&mut self, start: usize) -> Result<Sign, Mistake> {
        let rest = self.rest();
        let Some(first) = rest.chars().next() else {
            return Ok(Sign::End);
        };
        let (sign, length) = match (rest.as_bytes(), first) {
            (_, letter) if starts_name(letter) => return Ok(self.name(start)),
            ([b'"', ..], _) => return self.quoted(start),
            ([b'\'', ..], _) => return self.letter(start),
            (
                [b'0'..=b'9', ..]
                | [b'+' | b'-' | b'.', b'0'..=b'9', ..]
                | [b'+' | b'-', b'.', b'0'..=b'9', ..],
                _,
            ) => return self.number(start),
            ([b'-', b'-', ..], _) => (Sign::TwoMinus, 2),
            ([b':', b':', ..], _) => (Sign::TwoColons, 2),
            ([b'.', b'.', b'=', ..], _) => (Sign::RangeWithEnd, 3),
            ([b'.', b'.', ..], _) => (Sign::Range, 2),
            (_, mark) if mark.is_ascii_punctuation() && !matches!(mark, '$' | '`' | '\\') => {
                (Sign::Mark(mark), 1)
            }
            _ => {
                let end = start.saturating_add(first.len_utf8());
                return Err(self.mistake(MistakeKind::UnknownSign, start, end));
            }
        };
        self.at = start.saturating_add(length);
        Ok(sign)
    }

    fn name(&mut self, start: usize) -> Sign {
        let rest = self.rest();
        let end = rest.find(|letter| !continues_name(letter));
        let name = rest.get(..end.unwrap_or(rest.len())).unwrap_or_default();
        self.at = start.saturating_add(name.len());
        looked_at(name.len());
        match name {
            "true" => return Sign::Bool(true),
            "false" => return Sign::Bool(false),
            _ => {}
        }
        if name.starts_with("true") || name.starts_with("false") {
            self.notes.add(NotYet::NameLikeBool, start);
        }
        if !name.is_ascii() {
            self.notes.add(NotYet::UnicodeName, start);
        }
        Sign::Name
    }

    fn quoted(&mut self, start: usize) -> Result<Sign, Mistake> {
        let inside = self.inside_quotes(start)?;
        // The merged reader cuts two bytes off behind `\x`, also in the middle of a letter.
        looked_at(inside.len());
        let mut rest = inside;
        while let Some((_, after)) = rest.split_once('\\') {
            let mut letters = after.chars();
            let escaped = letters.next();
            let is_hex = escaped == Some('x');
            rest = letters.as_str();
            if matches!(escaped, Some('\'' | '\n' | '\r'))
                || escaped == Some('u') && rest.starts_with('{')
            {
                self.notes.add(NotYet::RustEscape, start);
            }
            if is_hex && rest.len() >= 2 && !rest.is_char_boundary(2) {
                self.notes.add(NotYet::HexEscape, start);
            }
        }
        Ok(Sign::Quoted)
    }

    fn letter(&mut self, start: usize) -> Result<Sign, Mistake> {
        let inside = self.inside_quotes(start)?;
        self.notes.add(NotYet::Letter, start);
        let meaning = if inside == r"\'" {
            "'".into()
        } else {
            unquote(inside)
        };
        let mut letters = meaning.chars();
        match (letters.next(), letters.next()) {
            (Some(letter), None) => Ok(Sign::Letter(letter)),
            _ => Err(self.mistake(MistakeKind::BadLetter, start, self.at)),
        }
    }

    /// Goes behind the quote at the end, and returns what stands between the two.
    fn inside_quotes(&mut self, start: usize) -> Result<&'t str, Mistake> {
        let end = match next_piece(self.text, start) {
            Some(found) if found.closed => found.end,
            _ => {
                let end = start.saturating_add(1);
                return Err(self.mistake(MistakeKind::OpenQuote, start, end));
            }
        };
        self.at = end;
        let inside = start.saturating_add(1)..end.saturating_sub(1);
        Ok(self.text.get(inside).unwrap_or_default())
    }

    fn number(&mut self, start: usize) -> Result<Sign, Mistake> {
        let whole = Number::find(self.rest());
        self.at = start.saturating_add(whole.length);
        looked_at(whole.length);
        let number = self.text.get(start..self.at).unwrap_or_default();
        let meaning = whole.meaning(number);
        let meaning = meaning.map_err(|kind| self.mistake(kind, start, self.at))?;
        if number.starts_with('-') {
            self.notes.add(NotYet::NegativeNumber, start);
        }
        if whole.only_rust {
            self.notes.add(NotYet::RustNumber, start);
        } else if whole.has_exponent && !number.contains('.') {
            self.notes.add(NotYet::Exponent, start);
        }
        Ok(meaning)
    }
}

/// The shape of a number, before it is read.
struct Number {
    length: usize,
    /// 16 behind `0x`, and so on.
    radix: u32,
    has_exponent: bool,
    /// Has a point or an exponent.
    is_broken: bool,
    only_rust: bool,
    /// The letters at the end, such as `f32`.
    ending: usize,
}

impl Number {
    fn find(text: &str) -> Self {
        let bytes = text.as_bytes();
        let count = |from: usize, is_in: fn(u8) -> bool| {
            let rest = bytes.get(from..).unwrap_or_default();
            rest.iter().take_while(|byte| is_in(**byte)).count()
        };
        let digits = |from| count(from, |byte| byte.is_ascii_digit() || byte == b'_');
        let mut at = usize::from(matches!(bytes, [b'+' | b'-', ..]));
        let radix = match bytes.get(at..) {
            Some([b'0', b'x' | b'X', ..]) => 16,
            Some([b'0', b'o', ..]) => 8,
            Some([b'0', b'b', ..]) => 2,
            _ => 10,
        };
        let (mut is_broken, mut has_exponent) = (false, false);
        if radix == 10 {
            at = at.saturating_add(digits(at));
            // Two points are a range.
            if bytes.get(at) == Some(&b'.') && bytes.get(at.saturating_add(1)) != Some(&b'.') {
                is_broken = true;
                at = at.saturating_add(1);
                at = at.saturating_add(digits(at));
            }
            if let Some(b'e' | b'E') = bytes.get(at) {
                let sign = bytes.get(at.saturating_add(1));
                let sign = usize::from(matches!(sign, Some(b'+' | b'-')));
                let from = at.saturating_add(1).saturating_add(sign);
                let more = digits(from);
                if more > 0 {
                    (is_broken, has_exponent) = (true, true);
                    at = from.saturating_add(more);
                }
            }
        } else {
            at = at.saturating_add(2);
            at = at.saturating_add(count(at, |byte| byte.is_ascii_hexdigit() || byte == b'_'));
        }
        let ending = count(at, |byte| byte.is_ascii_alphanumeric() || byte == b'_');
        let length = at.saturating_add(ending);
        let has_line = bytes.get(..length).is_some_and(|all| all.contains(&b'_'));
        Self {
            length,
            radix,
            has_exponent,
            is_broken,
            only_rust: ending > 0 || has_line || matches!(radix, 2 | 8),
            ending,
        }
    }

    fn meaning(&self, number: &str) -> Result<Sign, MistakeKind> {
        let bad = MistakeKind::BadNumber;
        let before = self.length.saturating_sub(self.ending);
        let (body, ending) = number.split_at_checked(before).ok_or(bad)?;
        let is_float = self.is_broken || BROKEN.contains(&ending);
        let is_known = match ending {
            "" => true,
            _ if is_float => BROKEN.contains(&ending) && self.radix == 10,
            _ => WHOLE.contains(&ending),
        };
        let (sign, digits) = match body.strip_prefix(['+', '-']) {
            Some(digits) if body.starts_with('-') => ("-", digits),
            Some(digits) => ("", digits),
            None => ("", body),
        };
        let plain: String = digits.chars().filter(|sign| *sign != '_').collect();
        if is_known && is_float {
            // NOTE: `f64::from_str`; it only refuses what is no number, and gives infinity
            // for one that is too large.
            let value: f64 = format!("{sign}{plain}").parse().map_err(|_error| bad)?;
            return if value.is_finite() {
                Ok(Sign::Float(value))
            } else {
                Err(MistakeKind::NumberTooLarge)
            };
        }
        let plain = if self.radix == 10 {
            Some(plain.as_str())
        } else {
            plain.get(2..)
        };
        let is_right = |plain: &&str| {
            is_known && !plain.is_empty() && plain.chars().all(|digit| digit.is_digit(self.radix))
        };
        let plain = plain.filter(is_right).ok_or(bad)?;
        // NOTE: `i128::from_str_radix`; with only digits in it, the size is all it can refuse.
        i128::from_str_radix(&format!("{sign}{plain}"), self.radix)
            .map(Sign::Int)
            .map_err(|_error| MistakeKind::NumberTooLarge)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signs(text: &str) -> Result<Vec<Sign>, Mistake> {
        let mut lexer = Lexer::new(text);
        let mut all = Vec::new();
        loop {
            match lexer.next()?.sign {
                Sign::End => return Ok(all),
                sign => all.push(sign),
            }
        }
    }

    fn wrong(text: &str) -> MistakeKind {
        signs(text).unwrap_err().kind
    }

    /// The numbers are those of the tests in <https://github.com/bevyengine/bevy/pull/27278>.
    #[test]
    fn numbers_read_as_in_the_repair_for_bevy() {
        assert_eq!(
            signs("-10 -0.5 -.5 -0x10 -- -1 --1 1 0").unwrap(),
            [
                Sign::Int(-10),
                Sign::Float(-0.5),
                Sign::Float(-0.5),
                Sign::Int(-16),
                Sign::TwoMinus,
                Sign::Int(-1),
                Sign::TwoMinus,
                Sign::Int(1),
                Sign::Int(1),
                Sign::Int(0),
            ]
        );
        assert_eq!(
            signs("1e5 2E-3 1.5e+2 -1e5 0x1e5 1. 1e-999").unwrap(),
            [
                Sign::Float(1e5),
                Sign::Float(2e-3),
                Sign::Float(1.5e2),
                Sign::Float(-1e5),
                Sign::Int(0x1e5),
                Sign::Float(1.0),
                Sign::Float(0.0),
            ]
        );
        for (text, value) in [
            ("-170141183460469231731687303715884105728", i128::MIN),
            ("-0x80000000000000000000000000000000", i128::MIN),
            ("0x7fffffffffffffffffffffffffffffff", i128::MAX),
            ("+0x10", 16),
            ("-0X1E5", -0x1e5),
        ] {
            assert_eq!(signs(text).unwrap(), [Sign::Int(value)], "{text}");
        }
        for text in [
            "170141183460469231731687303715884105728",
            "-0x80000000000000000000000000000001",
            "1e999",
            "-1.0e999",
        ] {
            assert_eq!(wrong(text), MistakeKind::NumberTooLarge, "{text}");
        }
    }

    #[test]
    fn numbers_of_rust_are_read() {
        for (text, sign) in [
            ("1_000", Sign::Int(1000)),
            ("0b101", Sign::Int(5)),
            ("0o17", Sign::Int(15)),
            ("0xffu8", Sign::Int(255)),
            ("1f32", Sign::Float(1.0)),
            ("1_0.5_0f64", Sign::Float(10.5)),
        ] {
            assert_eq!(signs(text).unwrap(), [sign], "{text}");
        }
        for text in ["0x", "10abc", "1.5u8", "0b12", "1e", "0x1f64z"] {
            assert_eq!(wrong(text), MistakeKind::BadNumber, "{text}");
        }
    }

    #[test]
    fn a_range_is_no_number_with_a_point() {
        assert_eq!(
            signs("0..3 -5..=5").unwrap(),
            [
                Sign::Int(0),
                Sign::Range,
                Sign::Int(3),
                Sign::Int(-5),
                Sign::RangeWithEnd,
                Sign::Int(5),
            ]
        );
    }

    #[test]
    fn letters_in_quotes_are_one_letter() {
        assert_eq!(
            signs(r"'a' '\n' '\'' '\x41' 'é'").unwrap(),
            ['a', '\n', '\'', 'A', 'é'].map(Sign::Letter)
        );
        assert_eq!(wrong("'ab'"), MistakeKind::BadLetter);
        assert_eq!(wrong("''"), MistakeKind::BadLetter);
    }

    #[test]
    fn what_never_ends_is_named_where_it_begins() {
        assert_eq!(wrong("A \"b"), MistakeKind::OpenQuote);
        assert_eq!(wrong("A /* b"), MistakeKind::OpenComment);
        let mistake = signs("A\n é $").unwrap_err();
        assert_eq!(
            (mistake.kind, mistake.line, mistake.column),
            (MistakeKind::UnknownSign, 2, 4)
        );
        assert_eq!(mistake.sign, "$");
    }
}
