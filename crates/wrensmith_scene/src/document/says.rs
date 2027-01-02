// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a thing without a name is called, by what stands in it.

use super::is_other_scene;

/// Parts that nearly every thing has, so they do not say what it is.
const COMMON: [&str; 4] = ["Transform", "Visibility", "Children", "Name"];

/// Returns the last name of the type of a part, by its key: `Door` for `village::Door`. Another scene has the name of
/// its file, without the folder and the ending.
#[must_use]
pub fn short_kind(key: &str) -> &str {
    if is_other_scene(key) {
        let file = key.trim_start_matches([':', '@']).trim_matches('"');
        let file = file.rsplit('/').next().unwrap_or(file);
        return file.split('.').next().unwrap_or(file);
    }
    let key = key.split('<').next().unwrap_or(key);
    let mut names = key.rsplit("::");
    let last = names.next().unwrap_or(key);
    // A value such as `Visibility::Inherited` has its type before it.
    let is_type = |name: &&str| name.starts_with(char::is_uppercase);
    names.next().filter(is_type).unwrap_or(last)
}

/// Whether nearly every thing has this part, such as a place.
#[must_use]
pub fn is_common(key: &str) -> bool {
    COMMON.contains(&short_kind(key))
}

/// Returns what a thing without a name is called, by the keys of its parts.
#[must_use]
pub fn says_what_it_is<'a>(keys: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let keys = keys.into_iter().filter(|key| !key.starts_with('#'));
    let mut keys = keys.filter(|key| !is_common(key));
    keys.next().map(short_kind)
}
