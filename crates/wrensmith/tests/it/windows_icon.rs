// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The program carries its icon.

#![expect(
    clippy::panic_in_result_fn,
    reason = "a test uses `?` for its setup and an assertion for its answer"
)]

use std::{error::Error, fs};

const ICON: &[u8] = include_bytes!("../../../../docs/design/brand/icon.ico");

#[test]
fn the_program_holds_the_largest_picture_of_the_icon() -> Result<(), Box<dyn Error>> {
    // The largest picture is the last part of the file.
    let picture = &ICON[ICON.len() - 256..];
    let program = fs::read(env!("CARGO_BIN_EXE_wrensmith"))?;
    assert!(program.windows(picture.len()).any(|part| part == picture));
    Ok(())
}
