// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The line in the Rust code of a game.
//!
//! The code is only divided into its words and brackets, by the crate that every macro uses. A file of
//! somebody else can have brackets as deep as it likes, and a full parser would call itself for each.

use std::ops::Range;
use std::path::PathBuf;

use proc_macro2::{Delimiter, Group, TokenStream, TokenTree};

use super::{CRATE, Code, PLUGIN, TextChange};

/// The plugins of Bevy with its assets, which the loader needs.
const OF_BEVY: &str = "DefaultPlugins";

/// What becomes of the line with the plugin.
pub(super) enum Added {
    /// The code names the library.
    Already,
    /// It goes behind the plugins of Bevy.
    Here(TextChange),
    /// No place is the only right one.
    Unclear,
}

/// Finds the place for the plugin. `library` is the name of the library in the code of the game.
pub(super) fn add(code: &[Code], library: &str) -> Added {
    if code.iter().any(|code| is_named(&code.text, library)) {
        return Added::Already;
    }
    // `main.rs` and `lib.rs` come first. An example in another file does not make them unclear.
    for code in code {
        let calls = calls(&code.text, |inside| {
            words(inside.clone()).any(|word| word == OF_BEVY)
        });
        // A test is no game.
        let calls: Vec<&Call> = calls.iter().filter(|call| !call.is_in_test).collect();
        match &calls[..] {
            [] => {}
            // Any other file can belong to another program.
            [call] if code.is_the_game => {
                return insert(&code.text, &call.place, library).map_or(Added::Unclear, |after| {
                    Added::Here(TextChange {
                        file: code.file.clone(),
                        before: code.text.clone(),
                        after,
                    })
                });
            }
            _ => return Added::Unclear,
        }
    }
    Added::Unclear
}

/// Returns the files without the line, and those that the person has to look at.
pub(super) fn remove(code: &[Code], library: &str) -> (Vec<TextChange>, Vec<PathBuf>) {
    let (mut changes, mut left) = (Vec::new(), Vec::new());
    for code in code {
        let mut after = code.text.clone();
        let calls = calls(&code.text, |inside| {
            let words: Vec<String> = words(inside.clone()).collect();
            words == [library, "BsnPlugin"]
        });
        // From the end, so that the places before stay right.
        for call in calls.iter().rev() {
            if let Some(place) = call.to_remove(&code.text) {
                after.replace_range(place, "");
            }
        }
        // This also finds what was not removed.
        if is_named(&after, library) {
            left.push(code.file.clone());
        }
        if after != code.text {
            changes.push(TextChange {
                file: code.file.clone(),
                before: code.text.clone(),
                after,
            });
        }
    }
    (changes, left)
}

/// Whether a text names the library, outside of its comments and texts.
fn is_named(text: &str, library: &str) -> bool {
    // Most files do not, and dividing them takes time.
    text.contains(library) && read(text).is_none_or(|code| words(code).any(|word| word == library))
}

/// Divides a text into words and brackets. Returns nothing when that is no Rust.
fn read(text: &str) -> Option<TokenStream> {
    text.parse().ok()
}

/// A call of `.add_plugins(...)`.
struct Call {
    /// From its dot to its last bracket.
    place: Range<usize>,
    /// Where the word or bracket before it ends.
    behind: usize,
    is_in_test: bool,
    around: Around,
}

/// What the call is a part of.
enum Around {
    /// Other calls, and it can go alone.
    Chain,
    /// The whole statement is this call, as in `app.add_plugins(...);`.
    Statement(Range<usize>),
    /// Something that nobody can shorten without knowing what it means.
    Unclear,
}

impl Call {
    /// Returns what goes with it, or nothing when that needs a person.
    fn to_remove(&self, text: &str) -> Option<Range<usize>> {
        let place = match &self.around {
            Around::Chain => self.place.clone(),
            Around::Statement(place) => place.clone(),
            Around::Unclear => return None,
        };
        let line = line_before(text, place.start);
        if !line.trim().is_empty() {
            return Some(place);
        }
        let start = place.start.saturating_sub(line.len());
        // The end of the line before goes too.
        let before = text.get(..start)?;
        let before = before.strip_suffix('\n').unwrap_or(before);
        let start = before.strip_suffix('\r').unwrap_or(before).len();
        // What stands behind it moves to the line before, and that can end in a comment.
        let rest = text.get(place.end..)?.lines().next().unwrap_or_default();
        let between = text.get(self.behind..place.start).unwrap_or_default();
        let joins_a_comment = !rest.trim().is_empty() && !between.trim().is_empty();
        (!joins_a_comment).then_some(start..place.end)
    }
}

/// Finds the calls of `add_plugins` whose brackets hold what is wanted, in the order of the text.
fn calls(text: &str, is_wanted: impl Fn(&TokenStream) -> bool) -> Vec<Call> {
    let mut found = Vec::new();
    // The reader leaves this mark out, and then every place is wrong.
    if text.starts_with('\u{feff}') || !text.contains("add_plugins") {
        return found;
    }
    let mut waiting: Vec<(TokenStream, bool)> =
        read(text).into_iter().map(|code| (code, false)).collect();
    while let Some((code, is_in_test)) = waiting.pop() {
        let tokens: Vec<TokenTree> = code.into_iter().collect();
        let mut is_test = is_in_test;
        for (at, token) in tokens.iter().enumerate() {
            let before = tokens.get(..at).unwrap_or_default();
            if ends_a_statement(token) && !matches!(token, TokenTree::Group(_)) {
                is_test = is_in_test;
            }
            let TokenTree::Group(group) = token else {
                continue;
            };
            if is_attribute(before, group) {
                // `#![cfg(test)]` counts for everything behind it.
                is_test |= words(group.stream()).any(|word| word == "test");
            } else {
                let after = tokens.get(at.saturating_add(1));
                if let Some(call) = call(before, group, after, is_test)
                    && is_wanted(&group.stream())
                {
                    found.push(call);
                }
                waiting.push((group.stream(), is_test));
            }
            if ends_a_statement(token) {
                is_test = is_in_test;
            }
        }
    }
    found.sort_by_key(|call| call.place.start);
    found
}

fn call(
    before: &[TokenTree],
    group: &Group,
    after: Option<&TokenTree>,
    is_in_test: bool,
) -> Option<Call> {
    let [receiver @ .., TokenTree::Punct(dot), TokenTree::Ident(name)] = before else {
        return None;
    };
    let is_call = dot.as_char() == '.'
        && *name == "add_plugins"
        && group.delimiter() == Delimiter::Parenthesis;
    if !is_call {
        return None;
    }
    let place = dot.span().byte_range().start..group.span().byte_range().end;
    let behind = receiver.last()?.span().byte_range().end;
    let start = receiver.iter().rposition(ends_a_statement);
    let start = start.map_or(0, |end| end.saturating_add(1));
    let receiver = receiver.get(start..).unwrap_or_default();
    // A name such as `app` or `self.app`, that alone would be no statement.
    let is_name = receiver.iter().all(|token| match token {
        TokenTree::Ident(word) => *word != "return" && *word != "break",
        TokenTree::Punct(sign) => sign.as_char() == '.',
        _ => false,
    });
    let next = after.and_then(|token| match token {
        TokenTree::Punct(sign) => Some((sign.as_char(), sign.span().byte_range().end)),
        _ => None,
    });
    let has_calls = receiver
        .iter()
        .any(|token| matches!(token, TokenTree::Group(group) if group.delimiter() == Delimiter::Parenthesis));
    let around = match next {
        Some(('.', _)) => Around::Chain,
        Some((';', end)) if is_name => {
            let first = receiver
                .first()
                .map_or(place.start, |first| first.span().byte_range().start);
            Around::Statement(first..end)
        }
        Some((';', _)) if has_calls => Around::Chain,
        // At the end of a function the type of the rest can be another one.
        _ => Around::Unclear,
    };
    Some(Call {
        place,
        behind,
        is_in_test,
        around,
    })
}

/// Whether some brackets belong to `#[...]` or `#![...]`.
fn is_attribute(before: &[TokenTree], group: &Group) -> bool {
    let is_sign = |token: &TokenTree, wanted| matches!(token, TokenTree::Punct(sign) if sign.as_char() == wanted);
    group.delimiter() == Delimiter::Bracket
        && match before {
            [.., sign, mark] if is_sign(mark, '!') => is_sign(sign, '#'),
            [.., mark] => is_sign(mark, '#'),
            [] => false,
        }
}

/// Whether a new statement can begin behind this.
fn ends_a_statement(token: &TokenTree) -> bool {
    match token {
        TokenTree::Punct(sign) => sign.as_char() == ';',
        TokenTree::Group(group) => group.delimiter() == Delimiter::Brace,
        _ => false,
    }
}

/// Goes through the words in some code, with those inside its brackets.
fn words(code: TokenStream) -> impl Iterator<Item = String> {
    let mut waiting = vec![code.into_iter()];
    std::iter::from_fn(move || {
        while let Some(code) = waiting.last_mut() {
            match code.next() {
                Some(TokenTree::Group(group)) => waiting.push(group.stream().into_iter()),
                Some(TokenTree::Ident(word)) => return Some(word.to_string()),
                Some(_) => {}
                None => drop(waiting.pop()),
            }
        }
        None
    })
}

/// Puts the line behind a call, on a line of its own when the call has one.
fn insert(text: &str, call: &Range<usize>, library: &str) -> Option<String> {
    let plugin = PLUGIN.replace(CRATE, library);
    let line = line_before(text, call.start);
    let new = if line.trim().is_empty() {
        let is_of_windows = text.get(..call.start)?.contains("\r\n");
        let end = if is_of_windows { "\r\n" } else { "\n" };
        format!("{end}{line}{plugin}")
    } else {
        plugin
    };
    let (before, after) = text.split_at_checked(call.end)?;
    Some(format!("{before}{new}{after}"))
}

/// Returns what stands before a place in its line.
fn line_before(text: &str, place: usize) -> &str {
    let before = text.get(..place).unwrap_or_default();
    before.rsplit('\n').next().unwrap_or_default()
}
