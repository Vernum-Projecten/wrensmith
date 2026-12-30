// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::borrow::Cow;
use std::path::Path;

/// Returns a path as a person writes it, and as every tool understands it.
///
/// Windows puts `\\?\` before a path that it has resolved. `cmd.exe` cannot run in a folder
/// with it, and many tools do not know it. It stays where it means something: a path that is
/// too long, and a name that Windows would read in another way. Other systems have no such sign.
/// <https://learn.microsoft.com/en-us/windows/win32/fileio/naming-a-file>
#[must_use]
pub fn readable(path: &Path) -> Cow<'_, Path> {
    match path.to_str().filter(|_| cfg!(windows)).and_then(without) {
        Some(short) => Cow::Owned(short.into()),
        None => Cow::Borrowed(path),
    }
}

// NOTE: the crate `dunce` does this for a drive only. A project on a network share or in WSL
// resolves to `\\?\UNC\server\share`, which it leaves as it is.
pub(crate) fn without(path: &str) -> Option<String> {
    /// The longest path without the sign, and the longest folder is a bit shorter.
    const LONGEST: usize = 247;
    let rest = path.strip_prefix(r"\\?\")?;
    let (short, names) = if let Some(share) = rest.strip_prefix(r"UNC\") {
        (format!(r"\\{share}"), share)
    } else {
        let (drive, names) = rest.split_once(":\\")?;
        if drive.len() != 1 {
            return None;
        }
        (rest.to_owned(), names)
    };
    let fits = short.encode_utf16().count() <= LONGEST;
    (fits
        && names
            .split('\\')
            .all(|name| name.is_empty() || is_plain(name)))
    .then_some(short)
}

/// Says whether Windows leaves a name as it is.
fn is_plain(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).trim_end();
    let stem = stem.to_ascii_uppercase();
    let numbered = |device: &str| {
        stem.strip_prefix(device).is_some_and(|number| {
            matches!(number, "\u{b9}" | "\u{b2}" | "\u{b3}")
                || (number.len() == 1 && number.bytes().all(|digit| digit.is_ascii_digit()))
        })
    };
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || numbered("COM")
        || numbered("LPT");
    !device && !name.ends_with(['.', ' ']) && !name.contains('/')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ordinary_path_loses_the_sign() {
        for (path, short) in [
            (r"\\?\C:\Users\ann\my game", r"C:\Users\ann\my game"),
            (r"\\?\C:\", r"C:\"),
            (r"\\?\UNC\server\share\game", r"\\server\share\game"),
        ] {
            assert_eq!(without(path).as_deref(), Some(short));
        }
    }

    #[test]
    fn a_path_that_would_mean_something_else_keeps_it() {
        let long = format!(r"\\?\C:\{}", "a".repeat(260));
        for path in [
            r"C:\game",
            r"\\?\C:\game\nul",
            r"\\?\C:\game\Com1.txt",
            r"\\?\C:\game.\a",
            r"\\?\C:\game \a",
            r"\\?\Volume{b75e2c83}\game",
            &long,
        ] {
            assert_eq!(without(path), None, "{path}");
        }
    }
}
