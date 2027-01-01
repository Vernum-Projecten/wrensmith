// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;

use deunicode::deunicode_with_tofu;

/// The most characters of a name. A path on Windows has room for 260 in all, and the files that
/// Cargo makes have the name in them twice.
const LONGEST: usize = 64;

/// The words of Rust, which cannot name a package.
///
/// From `src/util/restricted_names.rs` of Cargo 1.101, with `gen` of the edition 2024.
const WORDS: [&str; 52] = [
    "Self", "abstract", "as", "async", "await", "become", "box", "break", "const", "continue",
    "crate", "do", "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if",
    "impl", "in", "let", "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub",
    "ref", "return", "self", "static", "struct", "super", "trait", "true", "try", "type", "typeof",
    "unsafe", "unsized", "use", "virtual", "where", "while", "yield",
];

/// Names that belong to Rust, to folders that Cargo makes, to Bevy, or to our library in the game.
const TAKEN: [&str; 11] = [
    "alloc",
    "bevy",
    "build",
    "core",
    "deps",
    "examples",
    "incremental",
    "proc_macro",
    "std",
    "test",
    "wrensmith_loader",
];

/// The name of the folder of a new project, its package and its program. People read the name of the
/// game, which can be any text.
///
/// ```
/// use wrensmith_project::create::{NameError, ProjectName};
///
/// assert_eq!(ProjectName::new("My Island"), Err(NameError::Sign(' ')));
/// assert_eq!(ProjectName::suggested("My Island"), Some(ProjectName::new("my-island")?));
/// # Ok::<(), NameError>(())
/// ```
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProjectName(String);

/// Why a text cannot name a project. The rules are the same on every system, because a project
/// that is made on one has to open on the others.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum NameError {
    /// There is no text.
    #[error("a project needs a name")]
    Empty,
    /// Only letters from a to z, digits, `-` and `_` can be in a name.
    #[error("{0:?} cannot be in a name")]
    Sign(char),
    /// The first sign is a digit or `-`.
    #[error("a name begins with a letter")]
    Start,
    /// It has more than 64 signs.
    #[error("the name is too long")]
    TooLong,
    /// It is a word of the Rust language.
    #[error("the name is a word of Rust")]
    WordOfRust,
    /// Rust, Cargo, Bevy or Wrensmith uses it.
    #[error("the name is taken by Rust, Cargo, Bevy or Wrensmith")]
    Taken,
    /// Windows keeps it for a device, such as `con`.
    #[error("Windows does not allow the name")]
    KeptByWindows,
}

/// Writes a name as Rust wants it for a library, or each build would have a warning: small letters, and one `_`
/// between two words.
fn in_code(name: &str) -> String {
    let words: Vec<_> = name
        .split(['-', '_'])
        .filter(|word| !word.is_empty())
        .collect();
    words.join("_").to_ascii_lowercase()
}

impl ProjectName {
    /// Checks a name.
    ///
    /// Follows the rules of `cargo new`, and also refuses what it only warns about.
    /// <https://doc.rust-lang.org/cargo/reference/manifest.html#the-name-field>
    ///
    /// # Errors
    ///
    /// Returns the first rule that the name breaks.
    pub fn new(name: &str) -> Result<Self, NameError> {
        let first = name.chars().next().ok_or(NameError::Empty)?;
        let is_allowed = |sign: char| sign.is_ascii_alphanumeric() || matches!(sign, '-' | '_');
        if let Some(sign) = name.chars().find(|sign| !is_allowed(*sign)) {
            return Err(NameError::Sign(sign));
        }
        if !first.is_ascii_alphabetic() {
            return Err(NameError::Start);
        }
        if name.len() > LONGEST {
            return Err(NameError::TooLong);
        }
        let in_code = in_code(name);
        if WORDS.contains(&name) || WORDS.contains(&in_code.as_str()) {
            return Err(NameError::WordOfRust);
        }
        if TAKEN.contains(&in_code.as_str()) {
            return Err(NameError::Taken);
        }
        if is_a_device(&name.to_ascii_lowercase()) {
            return Err(NameError::KeptByWindows);
        }
        Ok(Self(name.to_owned()))
    }

    /// Returns the name of its library, as the code writes it.
    pub(super) fn in_code(&self) -> String {
        in_code(&self.0)
    }

    /// Makes a name out of what people call the game, or nothing when it has no letter and no digit.
    ///
    /// Rust has only letters from a to z in the name of a crate, so others are written with those.
    #[must_use]
    pub fn suggested(game: &str) -> Option<Self> {
        let mut name = String::new();
        for sign in deunicode_with_tofu(game, " ").chars() {
            if sign.is_ascii_alphanumeric() || sign == '_' {
                name.push(sign.to_ascii_lowercase());
            } else if sign != '\'' && !name.is_empty() && !name.ends_with('-') {
                name.push('-');
            }
        }
        let name = name.trim_matches(['-', '_']);
        let before = if name.starts_with(|sign: char| sign.is_ascii_digit()) {
            "game-"
        } else {
            ""
        };
        let name: String = before.chars().chain(name.chars()).take(LONGEST).collect();
        let name = name.trim_end_matches(['-', '_']);
        // A word that is taken is free with another one behind it.
        Self::new(name)
            .or_else(|_| Self::new(&format!("{name}-game")))
            .ok()
    }

    /// Returns the name as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ProjectName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Follows <https://learn.microsoft.com/en-us/windows/win32/fileio/naming-a-file>.
fn is_a_device(lower: &str) -> bool {
    let numbered = |device: &str| {
        lower
            .strip_prefix(device)
            .is_some_and(|number| matches!(number.as_bytes(), [b'1'..=b'9']))
    };
    matches!(lower, "con" | "prn" | "aux" | "nul") || numbered("com") || numbered("lpt")
}
