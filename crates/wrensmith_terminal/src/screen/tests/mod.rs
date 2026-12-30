// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the screen shows after a stream of bytes.
//!
//! - `safety`: what a program tries that it may not do
//! - `showing`: text, colors, sizes and the lines above
//! - `using`: selecting and searching

mod safety;
mod showing;
mod using;

use wrensmith_process::TerminalSize;

use super::{Frame, Screen};
use crate::look;

fn size(columns: u16, lines: u16) -> TerminalSize {
    TerminalSize {
        columns,
        lines,
        width: columns.saturating_mul(8),
        height: lines.saturating_mul(16),
    }
}

/// Returns a screen of 20 columns and 4 lines after these bytes.
fn after(bytes: impl AsRef<[u8]>) -> Screen {
    let mut screen = Screen::new(size(20, 4), look::for_tests());
    screen.feed(bytes.as_ref());
    screen
}

fn lines(frame: &Frame) -> Vec<String> {
    frame.rows.iter().map(|row| row.text().0).collect()
}

fn answer(screen: &Screen) -> String {
    String::from_utf8_lossy(&screen.take_replies()).into_owned()
}
