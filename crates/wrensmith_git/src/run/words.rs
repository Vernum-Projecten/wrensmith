// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;

use wrensmith_project::Foreign;

/// What Git, a hook or a server told the person, in full.
///
/// It has no password, also not in an address. It never reaches a log.
#[derive(Clone, Default, Eq, PartialEq)]
pub struct Words {
    text: Foreign<String>,
    lost: u64,
}

impl Words {
    pub(crate) fn new(text: &str, lost: u64) -> Self {
        Self {
            text: without_sign_ins(text.trim_end()).into(),
            lost,
        }
    }

    /// Returns the text for the screen, with its lines. It is meant to be copied too.
    #[must_use]
    pub fn shown(&self) -> String {
        self.text.with_its_lines()
    }

    /// Says how many bytes are missing at the start, because there were too many.
    #[must_use]
    pub const fn lost(&self) -> u64 {
        self.lost
    }

    /// Says whether there are no words.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.text.raw().is_empty()
    }

    /// Returns the text to look for what went wrong.
    pub(crate) fn raw(&self) -> &str {
        self.text.raw()
    }
}

impl fmt::Debug for Words {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Words({} bytes)", self.text.raw().len())
    }
}

/// Takes the name and the password out of every address in a text.
///
/// Git does this itself in many places, and a hook, a helper and an older Git do not.
fn without_sign_ins(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("://") {
        out.push_str(before);
        out.push_str("://");
        let ends = |sign: char| sign == '/' || sign.is_whitespace() || matches!(sign, '\'' | '"');
        let end = after.find(ends).unwrap_or(after.len());
        let (server, behind) = after.split_at(end);
        out.push_str(server.rsplit_once('@').map_or(server, |(_, server)| server));
        rest = behind;
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn an_address_loses_its_sign_in() {
        for (text, left) in [
            (
                "fatal: unable to access 'https://ann:s@cret@a.b/c': no",
                "fatal: unable to access 'https://a.b/c': no",
            ),
            ("https://ann@a.b and ssh://x:y@c", "https://a.b and ssh://c"),
            ("ann@a.b: no", "ann@a.b: no"),
            ("://", "://"),
        ] {
            assert_eq!(without_sign_ins(text), left);
        }
        assert!(!format!("{:?}", Words::new("secret", 0)).contains("secret"));
    }

    proptest! {
        #[test]
        fn a_text_without_an_address_stays(text in "[^:]{0,80}") {
            prop_assert_eq!(without_sign_ins(&text), text);
        }

        #[test]
        fn no_password_is_left(
            before in "[a-z ]{0,9}",
            password in "[A-Z0-9:@]{1,12}",
            after in "[a-z./]{1,12}",
        ) {
            let text = format!("{before}https://{password}@{after}");
            prop_assert_eq!(without_sign_ins(&text), format!("{before}https://{after}"));
        }
    }
}
