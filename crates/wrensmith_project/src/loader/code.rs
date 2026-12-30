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

pub(super) fn add(code: &[Code]) -> Added {
    if code.iter().any(names_the_crate) {
        return Added::Already;
    }
    // `main.rs` and `lib.rs` come first. An example in another file does not make them unclear.
    for code in code {
        let calls = calls(&code.text, |inside| {
            words(inside.clone()).any(|word| word == OF_BEVY)
        });
        match &calls[..] {
            [] => {}
            [call] => {
                return insert(&code.text, call).map_or(Added::Unclear, |after| {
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

/// Returns the files without the line, and those that name the library in another way.
pub(super) fn remove(code: &[Code]) -> (Vec<TextChange>, Vec<PathBuf>) {
    let (mut changes, mut left) = (Vec::new(), Vec::new());
    for code in code {
        let mut after = code.text.clone();
        let calls = calls(&code.text, |inside| {
            let words: Vec<String> = words(inside.clone()).collect();
            words == [CRATE, "BsnPlugin"]
        });
        // From the end, so that the places before stay right.
        for call in calls.iter().rev() {
            let line = line_before(&code.text, call.start);
            let is_alone = line.trim().is_empty();
            let start = if is_alone {
                let start = call.start.saturating_sub(line.len());
                // The end of the line before goes too.
                let before = code.text.get(..start).unwrap_or_default();
                let before = before.strip_suffix('\n').unwrap_or(before);
                before.strip_suffix('\r').unwrap_or(before).len()
            } else {
                call.start
            };
            after.replace_range(start..call.end, "");
        }
        if is_named(&after) {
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

fn names_the_crate(code: &Code) -> bool {
    is_named(&code.text)
}

/// Whether a text names the library, outside of its comments and texts.
fn is_named(text: &str) -> bool {
    // Most files do not, and dividing them takes time.
    text.contains(CRATE) && read(text).is_none_or(|code| words(code).any(|word| word == CRATE))
}

/// Divides a text into words and brackets. Returns nothing when that is no Rust.
fn read(text: &str) -> Option<TokenStream> {
    text.parse().ok()
}

/// Finds the calls of `add_plugins` whose brackets hold what is wanted, in the order of the text.
fn calls(text: &str, is_wanted: impl Fn(&TokenStream) -> bool) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    // The reader leaves this mark out, and then every place is wrong.
    if text.starts_with('\u{feff}') || !text.contains("add_plugins") {
        return found;
    }
    let mut waiting: Vec<TokenStream> = read(text).into_iter().collect();
    while let Some(code) = waiting.pop() {
        let mut before: [Option<TokenTree>; 2] = [None, None];
        for token in code {
            if let TokenTree::Group(group) = &token {
                if let Some(call) = call(&before, group)
                    && is_wanted(&group.stream())
                {
                    found.push(call);
                }
                waiting.push(group.stream());
            }
            before.rotate_left(1);
            before[1] = Some(token);
        }
    }
    found.sort_by_key(|call| call.start);
    found
}

/// Returns the place of `.add_plugins(...)`, from its dot to its last bracket.
fn call(before: &[Option<TokenTree>; 2], group: &Group) -> Option<Range<usize>> {
    let [Some(TokenTree::Punct(dot)), Some(TokenTree::Ident(name))] = before else {
        return None;
    };
    let is_call = dot.as_char() == '.'
        && *name == "add_plugins"
        && group.delimiter() == Delimiter::Parenthesis;
    is_call.then(|| dot.span().byte_range().start..group.span().byte_range().end)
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
fn insert(text: &str, call: &Range<usize>) -> Option<String> {
    let line = line_before(text, call.start);
    let new = if line.trim().is_empty() {
        let is_of_windows = text.get(..call.start)?.contains("\r\n");
        let end = if is_of_windows { "\r\n" } else { "\n" };
        format!("{end}{line}{PLUGIN}")
    } else {
        PLUGIN.to_owned()
    };
    let (before, after) = text.split_at_checked(call.end)?;
    Some(format!("{before}{new}{after}"))
}

/// Returns what stands before a place in its line.
fn line_before(text: &str, place: usize) -> &str {
    let before = text.get(..place).unwrap_or_default();
    before.rsplit('\n').next().unwrap_or_default()
}
