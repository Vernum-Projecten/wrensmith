// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::{Component, Path};

/// Replaces the home folder of the user by `~`, because it often holds a person's name.
#[derive(Clone, Debug, Default)]
pub(crate) struct HomeHider {
    /// The home folder in each way that a text can hold it, the longest first.
    spellings: Vec<String>,
}

impl HomeHider {
    pub(crate) fn new(home: Option<&Path>) -> Self {
        // A home of `/` would turn every path into nonsense.
        let named = home.filter(|home| {
            home.components()
                .any(|part| matches!(part, Component::Normal(_)))
        });
        let Some(home) = named.and_then(Path::to_str) else {
            return Self::default();
        };
        let home = home.trim_end_matches(['/', '\\']);
        let mut spellings = vec![
            home.to_owned(),
            // As `Debug` writes a path of Windows.
            home.replace('\\', "\\\\"),
            home.replace('\\', "/"),
        ];
        spellings.sort_by_key(|spelling| std::cmp::Reverse(spelling.len()));
        spellings.dedup();
        Self { spellings }
    }

    pub(crate) fn hide(&self, text: &str) -> String {
        let mut text = text.to_owned();
        for home in &self.spellings {
            text = replace_folder(&text, home);
        }
        text
    }
}

/// Replaces a folder, and leaves a neighbour such as `/home/anna` beside `/home/ann`.
fn replace_folder(text: &str, home: &str) -> String {
    let mut parts = text.split(home);
    let mut new = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let name_goes_on = part
            .chars()
            .next()
            .is_some_and(|next| next.is_alphanumeric() || matches!(next, '-' | '_'));
        new.push_str(if name_goes_on { home } else { "~" });
        new.push_str(part);
    }
    new
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::HomeHider;

    #[test]
    fn the_home_folder_becomes_a_tilde() {
        let hider = HomeHider::new(Some(Path::new("/home/ann/")));
        for (text, hidden) in [
            ("open /home/ann/game", "open ~/game"),
            ("/home/ann", "~"),
            ("in /home/ann. And /home/ann/x", "in ~. And ~/x"),
            ("/home/anna/game", "/home/anna/game"),
            ("nothing", "nothing"),
        ] {
            assert_eq!(hider.hide(text), hidden);
        }
    }

    #[test]
    fn a_home_of_windows_is_found_in_each_spelling() {
        // Only Windows reads the drive as a part of its own, and the rest is the same.
        let hider = HomeHider::new(Some(Path::new(r"C:\Users\ann")));
        for (text, hidden) in [
            (r"C:\Users\ann\game", r"~\game"),
            (r#""C:\\Users\\ann\\game""#, r#""~\\game""#),
            ("C:/Users/ann/game", "~/game"),
        ] {
            assert_eq!(hider.hide(text), hidden);
        }
    }

    #[test]
    fn a_home_without_a_name_hides_nothing() {
        for home in [None, Some(Path::new("/")), Some(Path::new(""))] {
            assert_eq!(HomeHider::new(home).hide("/usr/lib"), "/usr/lib");
        }
    }
}
