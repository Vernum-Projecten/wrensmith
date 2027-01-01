// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The number of a version for Windows, which compares three numbers and no words.

/// Returns the number that stands in the programs and in the `.msi`, or nothing for a version that we never make.
///
/// A finished version has its own. A test version, such as 0.3.0-beta.1, comes before 0.3.0 and after every
/// 0.2, so it stands at the end of 0.2. Only a version that ends with 0 has test versions, so nothing needs a
/// place between 0.3.0 and 0.3.1.
///
/// <https://learn.microsoft.com/en-us/windows/win32/msi/productversion>
pub(crate) fn for_windows([major, minor, patch]: [u32; 3], words: &str) -> Option<[u32; 3]> {
    if words.is_empty() {
        return Some([major, minor, patch]);
    }
    let (stage, count) = words.split_once('.')?;
    let first = match stage {
        "alpha" => 50_000,
        "beta" => 55_000,
        "rc" => 60_000,
        _ => return None,
    };
    let count = count
        .parse::<u32>()
        .ok()
        .filter(|count| (1..1000).contains(count))?;
    let (major, minor) = match minor.checked_sub(1) {
        Some(before) => (major, before),
        // The highest that Windows allows there.
        None => (major.checked_sub(1)?, 255),
    };
    (patch == 0).then_some([major, minor, first + count])
}
