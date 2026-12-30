// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io::{self, Read};

/// A longer line is thrown away. One message of the compiler can show a lot of code.
const LONGEST: usize = 4 * 1024 * 1024;

/// Reads until the end and hands over each line, without the sign that ended it.
///
/// Cargo draws over its last line with a carriage return, so that ends a line too.
pub(super) fn each(mut from: impl Read, mut take: impl FnMut(&str)) {
    let mut line = Vec::new();
    let mut is_too_long = false;
    let mut part = vec![0; 64 * 1024];
    let mut end = |line: &mut Vec<u8>, is_too_long: &mut bool| {
        if !line.is_empty() && !*is_too_long {
            take(&String::from_utf8_lossy(line));
        }
        line.clear();
        *is_too_long = false;
    };
    loop {
        let size = match from.read(&mut part) {
            Ok(0) => break,
            Ok(size) => size,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => {
                tracing::debug!(%error, "the output of Cargo stopped");
                break;
            }
        };
        let mut pieces = part
            .get(..size)
            .unwrap_or_default()
            .split(|byte| matches!(byte, b'\n' | b'\r'))
            .peekable();
        while let Some(piece) = pieces.next() {
            if line.len().saturating_add(piece.len()) > LONGEST {
                is_too_long = true;
                line.clear();
            }
            if !is_too_long {
                line.extend_from_slice(piece);
            }
            // The last piece goes on in the next part.
            if pieces.peek().is_some() {
                end(&mut line, &mut is_too_long);
            }
        }
    }
    end(&mut line, &mut is_too_long);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Gives a few bytes at a time, as a pipe can.
    struct Slowly<'a>(&'a [u8], usize);

    impl Read for Slowly<'_> {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            let size = self.1.min(self.0.len()).min(buffer.len());
            let (now, later) = self.0.split_at(size);
            buffer[..size].copy_from_slice(now);
            self.0 = later;
            Ok(size)
        }
    }

    #[test]
    fn lines_are_whole_however_they_arrive() {
        for size in [1, 2, 3, 100] {
            let mut lines = Vec::new();
            each(Slowly("één\r\n\rtwo\n\nthree".as_bytes(), size), |line| {
                lines.push(line.to_owned());
            });
            assert_eq!(lines, ["één", "two", "three"]);
        }
    }

    #[test]
    fn a_line_without_an_end_does_not_fill_the_memory() {
        let endless = io::repeat(b'x').take(u64::try_from(LONGEST).unwrap() * 3);
        let mut lines = Vec::new();
        each(endless.chain(&b"\nafter\n"[..]), |line| {
            lines.push(line.to_owned());
        });
        assert_eq!(lines, ["after"]);
    }
}
