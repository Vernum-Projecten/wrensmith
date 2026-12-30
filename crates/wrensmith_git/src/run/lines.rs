// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::progress::{self, Progress};

/// The last part of the words that is kept. A hook can say a lot, and its end says what was wrong.
const MOST: usize = 256 * 1024;

/// Splits what Git writes for the person into progress and words.
///
/// Git writes progress over itself, with a return to the start of the line.
#[derive(Debug, Default)]
pub(super) struct Lines {
    line: Vec<u8>,
    words: String,
    lost: u64,
}

impl Lines {
    /// Adds bytes as they come, and tells the progress in them.
    pub(super) fn add(&mut self, bytes: &[u8], mut tell: impl FnMut(Progress)) {
        for part in bytes.split_inclusive(|byte| matches!(byte, b'\n' | b'\r')) {
            self.line.extend_from_slice(part);
            if part.ends_with(b"\n") || part.ends_with(b"\r") || self.line.len() > MOST {
                self.finish_line(&mut tell);
            }
        }
    }

    fn finish_line(&mut self, tell: &mut impl FnMut(Progress)) {
        let line = std::mem::take(&mut self.line);
        let text = String::from_utf8_lossy(&line);
        if let Some(progress) = progress::read(&text) {
            return tell(progress);
        }
        // Git clears a line of a server with an escape sequence.
        let text = text.replace("\u{1b}[K", "");
        if text.ends_with('\r') && text.trim().is_empty() {
            return;
        }
        self.words.push_str(&text);
        // Cutting moves all that stays, so it does not happen for every line.
        if self.words.len() > MOST.saturating_mul(2) {
            self.cut();
        }
    }

    /// Takes away what is too much at the start.
    fn cut(&mut self) {
        let mut cut = self.words.len().saturating_sub(MOST);
        while !self.words.is_char_boundary(cut) {
            cut = cut.saturating_add(1);
        }
        drop(self.words.drain(..cut));
        self.lost = self
            .lost
            .saturating_add(u64::try_from(cut).unwrap_or(u64::MAX));
    }

    /// Returns the words, and how many bytes are missing before them.
    pub(super) fn finish(mut self) -> (String, u64) {
        if !self.line.is_empty() {
            self.finish_line(&mut |_progress| {});
        }
        self.cut();
        (self.words, self.lost)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;
    use crate::run::Step;

    #[test]
    fn progress_is_told_and_words_stay() {
        let text = "Cloning into 'x'...\nremote: Counting objects:  50% (1/2)\u{1b}[K\r\
                    remote: Counting objects: 100% (2/2), done.\u{1b}[K\nremote: hello\u{1b}[K\nfatal: no";
        for size in [1, 7, 1_000] {
            let (mut lines, mut told) = (Lines::default(), Vec::new());
            for part in text.as_bytes().chunks(size) {
                lines.add(part, |progress| told.push((progress.step, progress.done)));
            }
            let (words, lost) = lines.finish();
            assert_eq!(words, "Cloning into 'x'...\nremote: hello\nfatal: no");
            assert_eq!(lost, 0);
            assert_eq!(told, [(Step::Counting, 1), (Step::Counting, 2)]);
        }
    }

    /// A hook can show the output of a whole build. That was slow when every line moved all that stays.
    #[test]
    fn many_short_lines_take_no_time() {
        let text = "a short line of a build\n".repeat(1_000_000);
        let start = std::time::Instant::now();
        let mut kept = Lines::default();
        kept.add(text.as_bytes(), |_| {});
        let (words, lost) = kept.finish();
        assert_eq!(words.len(), MOST);
        assert_eq!(lost, u64::try_from(text.len() - MOST).unwrap_or_default());
        let took = start.elapsed();
        assert!(took < std::time::Duration::from_secs(10), "{took:?}");
    }

    proptest! {
        #[test]
        fn words_have_a_limit(lines in prop::collection::vec(("[é€a-z]{1,4}", 0..1_500_usize), 0..200)) {
            let lines: Vec<String> = lines.iter().map(|(part, times)| part.repeat(*times)).collect();
            let text = lines.join("\n");
            let mut kept = Lines::default();
            kept.add(text.as_bytes(), |_| {});
            let (words, lost) = kept.finish();
            prop_assert!(words.len() <= MOST);
            prop_assert!(text.ends_with(&words));
            prop_assert_eq!(u64::try_from(text.len() - words.len())?, lost);
        }
    }
}
