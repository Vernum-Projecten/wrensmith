// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use gpui_kit::SharedString;

/// Says how large a file is, as a person compares them.
pub(crate) fn size_of(bytes: u64) -> SharedString {
    const KILO: u64 = 1000;
    // What is taken off first lets the number go up only from the half.
    let (number, unit) = match bytes {
        0..KILO => (bytes, "B"),
        KILO..999_500 => (bytes.saturating_sub(499).div_ceil(KILO), "KB"),
        _ => (bytes.saturating_sub(499_999).div_ceil(KILO * KILO), "MB"),
    };
    format!("{number} {unit}").into()
}

#[cfg(test)]
mod tests {
    use super::size_of;

    #[test]
    fn a_size_has_one_short_number() {
        let sizes = [
            (0, "0 B"),
            (999, "999 B"),
            (1_600, "2 KB"),
            (999_600, "1 MB"),
            (2_400_000, "2 MB"),
        ];
        for (bytes, words) in sizes {
            assert_eq!(size_of(bytes), words);
        }
    }
}
