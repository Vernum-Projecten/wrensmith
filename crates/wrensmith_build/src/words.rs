// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::VecDeque;

/// The bytes that are kept, from the end.
pub(crate) const MOST: usize = 64 * 1024;

/// So many signs of one line are kept.
const LONGEST: usize = 4_000;

/// The last lines that a program wrote. The oldest go when there are too many.
#[derive(Debug, Default)]
pub(crate) struct Words {
    lines: VecDeque<String>,
    size: usize,
}

impl Words {
    pub(crate) fn keep(&mut self, line: &str) {
        let mut line: String = line.trim_end().chars().take(LONGEST).collect();
        line.push('\n');
        self.size = self.size.saturating_add(line.len());
        self.lines.push_back(line);
        while self.size > MOST {
            let Some(oldest) = self.lines.pop_front() else {
                break;
            };
            self.size = self.size.saturating_sub(oldest.len());
        }
    }

    pub(crate) fn text(&self) -> String {
        self.lines.iter().map(String::as_str).collect()
    }
}
