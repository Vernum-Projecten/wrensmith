// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Counting the bytes that are looked at. A test holds that no text makes the reader look at the
//! same bytes over and over. Seconds would depend on the computer.

/// Notes that this many bytes were looked at. Outside of tests it does nothing.
pub(crate) fn looked_at(bytes: usize) {
    #[cfg(test)]
    tests::COUNT.set(tests::COUNT.get().saturating_add(bytes));
    #[cfg(not(test))]
    let _: usize = bytes;
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use crate::trivia::{ends_in_line_comment, is_trivia, next_piece};
    use crate::{Limits, not_yet, read_part, read_value};

    thread_local! {
        pub(super) static COUNT: Cell<usize> = const { Cell::new(0) };
    }

    const PIECES: [&str; 34] = [
        "A", "a", "1", "-1.5", "0x1", "#A", "@A", "~A", ":\"b\"", "\"\"", "\"\\x4\"", "'a'", "é",
        "::", "a::b", "a:", ",", "(", ")", "()", "{", "}", "{}", "[]", "[", "]", "<", ">", "..",
        "--", "/", "/**/", "//", " ",
    ];

    fn work(what: impl FnOnce()) -> usize {
        COUNT.set(0);
        what();
        COUNT.get()
    }

    /// Some of these texts are scenes, some hold one long value, and most stop at a mistake.
    #[test]
    fn no_text_is_looked_at_over_and_over() {
        for one in PIECES {
            for other in PIECES {
                for (start, end) in [
                    ("", ""),
                    ("A(", "1)"),
                    ("A{", "}"),
                    ("A<", ">"),
                    ("A", "\n"),
                ] {
                    let count = 3_000_usize.div_euclid(one.len() + other.len());
                    let text = format!("{start}{}{end}", format!("{one}{other}").repeat(count));
                    let most = text.len() * 4 + 100;
                    let shape = format!("{start}{one}{other}..{end}");
                    let limits = Limits::default();
                    assert!(
                        work(|| drop(not_yet(&text, limits))) <= most,
                        "scene {shape}"
                    );
                    assert!(
                        work(|| drop(read_part(&text, limits))) <= most,
                        "part {shape}"
                    );
                    assert!(
                        work(|| drop(read_value(&text, limits))) <= most,
                        "value {shape}"
                    );
                    let comment = work(|| _ = ends_in_line_comment(&text));
                    assert!(comment <= most, "comment {shape}");
                    assert!(work(|| _ = is_trivia(&text)) <= most, "trivia {shape}");
                    let pieces = work(|| {
                        let mut at = 0;
                        while let Some(found) = next_piece(&text, at) {
                            at = found.end;
                        }
                    });
                    assert!(pieces <= most, "pieces {shape}");
                }
            }
        }
    }
}
