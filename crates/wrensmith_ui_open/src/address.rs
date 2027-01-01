// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use url::Url;

/// The longest address. Browsers took no longer one for years, and others use the same limit.
///
/// <https://gist.github.com/egmontkob/eb114294efbcd5adb1944c9f3cb5feda>
const LONGEST: usize = 2083;

/// Is an address that somebody else wrote and that may be offered to the person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Address(Url);

impl Address {
    /// Takes a web page or a mail address, and nothing else.
    ///
    /// A file, or a link that another app listens to, can do something by being opened.
    #[must_use]
    pub fn new(text: &str) -> Option<Self> {
        if text.len() > LONGEST || text.chars().any(char::is_control) {
            return None;
        }
        let url = Url::parse(text).ok()?;
        matches!(url.scheme(), "http" | "https" | "mailto").then_some(Self(url))
    }

    /// Returns all of it, only with signs of ASCII. No sign can hide or look like another one.
    #[must_use]
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }

    /// Returns the computer that gets the question, or the mail address.
    ///
    /// `https://bank.example@other.example` goes to `other.example`.
    #[must_use]
    pub fn goes_to(&self) -> &str {
        self.0.host_str().unwrap_or_else(|| self.0.path())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
