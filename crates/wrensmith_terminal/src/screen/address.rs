// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ops::Range;

use url::Url;

/// The longest address. Browsers took no longer one for years, and others use the same limit.
///
/// <https://gist.github.com/egmontkob/eb114294efbcd5adb1944c9f3cb5feda>
const LONGEST: usize = 2083;

/// Is an address that a program wrote and that may be offered to the person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Address(Url);

impl Address {
    /// Takes a web page or a mail address, and nothing else.
    ///
    /// A file, or a link that another app listens to, can do something by being opened.
    pub(crate) fn new(text: &str) -> Option<Self> {
        if text.len() > LONGEST || text.chars().any(char::is_control) {
            return None;
        }
        let url = Url::parse(text).ok()?;
        matches!(url.scheme(), "http" | "https" | "mailto").then_some(Self(url))
    }

    /// Returns all of it, only with signs of ASCII. No sign can hide or look like another one.
    pub(crate) fn as_str(&self) -> &str {
        self.0.as_str()
    }

    /// Returns the computer that gets the question, or the mail address.
    ///
    /// `https://bank.example@other.example` goes to `other.example`.
    pub(crate) fn goes_to(&self) -> &str {
        self.0.host_str().unwrap_or_else(|| self.0.path())
    }
}

/// Finds the addresses in a line of text. The numbers count signs.
pub(crate) fn in_text(line: &[char]) -> Vec<(Range<usize>, Address)> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(rest) = line.get(at..).filter(|rest| !rest.is_empty()) {
        let begins = ["https://", "http://", "mailto:"]
            .iter()
            .any(|scheme| begins_with(rest, scheme));
        let in_a_word = at
            .checked_sub(1)
            .and_then(|before| line.get(before))
            .is_some_and(|sign| sign.is_alphanumeric());
        if !begins || in_a_word {
            at = at.saturating_add(1);
            continue;
        }
        let length = length(rest);
        let end = at.saturating_add(length);
        let text: String = rest.iter().take(length).collect();
        if let Some(address) = Address::new(&text) {
            found.push((at..end, address));
        }
        at = end.max(at.saturating_add(1));
    }
    found
}

fn begins_with(line: &[char], text: &str) -> bool {
    let mut signs = line.iter();
    text.chars().all(|wanted| {
        signs
            .next()
            .is_some_and(|sign| sign.eq_ignore_ascii_case(&wanted))
    })
}

/// Returns how many signs belong to the address at the start of this text.
fn length(text: &[char]) -> usize {
    let ends =
        |sign: &char| sign.is_whitespace() || sign.is_control() || "<>\"`'{}|\\^│".contains(*sign);
    let mut length = text.iter().position(ends).unwrap_or(text.len());
    // What closes a sentence or a bracket around the address is no part of it.
    while let Some(last) = length.checked_sub(1).and_then(|last| text.get(last)) {
        let count = |wanted: char| {
            text.iter()
                .take(length)
                .filter(|sign| **sign == wanted)
                .count()
        };
        let is_part = match last {
            '.' | ',' | ';' | ':' | '!' | '?' | '*' | '_' | '~' => false,
            ')' => count('(') >= count(')'),
            ']' => count('[') >= count(']'),
            _ => true,
        };
        if is_part {
            break;
        }
        length = length.saturating_sub(1);
    }
    length
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(line: &str) -> Vec<String> {
        let signs: Vec<char> = line.chars().collect();
        in_text(&signs)
            .into_iter()
            .map(|(range, _)| signs[range].iter().collect())
            .collect()
    }

    #[test]
    fn addresses_end_before_the_sentence_does() {
        assert_eq!(
            found("See https://a.example/b_(c) (or http://d.example/). Mail mailto:e@f.example!"),
            [
                "https://a.example/b_(c)",
                "http://d.example/",
                "mailto:e@f.example"
            ]
        );
        assert_eq!(found("xhttps://a.example https:// file:///etc"), [""; 0]);
        assert_eq!(found("日本 https://a.example/é"), ["https://a.example/é"]);
    }

    #[test]
    fn only_web_pages_and_mail_are_offered() {
        for wrong in [
            "file:///etc/passwd",
            "ssh://a.example",
            "javascript:alert(1)",
            "vscode://file/a",
            "C:\\a.exe",
            "https://a.example/\n",
        ] {
            assert_eq!(Address::new(wrong), None, "{wrong}");
        }
        assert_eq!(
            Address::new(&format!("https://a.example/{}", "a".repeat(2083))),
            None
        );
    }

    #[test]
    fn the_person_sees_where_an_address_really_goes() {
        let goes_to = |text| Address::new(text).map(|address| address.goes_to().to_owned());
        assert_eq!(
            goes_to("https://bank.example@evil.example/"),
            Some("evil.example".into())
        );
        // The first letter is Cyrillic.
        assert_eq!(
            goes_to("https://\u{0430}pple.example"),
            Some("xn--pple-43d.example".into())
        );
        assert_eq!(goes_to("mailto:a@b.example"), Some("a@b.example".into()));
    }
}
