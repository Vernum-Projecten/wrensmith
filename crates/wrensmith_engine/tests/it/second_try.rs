// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The second try of a test after the driver of a Mac built no shader.
//!
//! On the virtual Macs of GitHub that happens by chance, and the app then starts the engine again.
//! `.config/nextest.toml` gives each test a second try there. It counts only after this one reason,
//! so another test that fails by chance still fails, and so does a shader that never works.

use std::path::{Path, PathBuf};
use std::{env, fs, io};

/// How the engine logs this reason, and how wgpu does it for its own two shaders while the card opens.
const REASONS: [&str; 3] = [
    "why=ShaderRefused",
    "indirect-validation error: ComputePipeline(Internal(",
    "indirect-draw-validation error: ComputePipeline(Internal(",
];

/// Looks at a line that an engine logged.
pub(crate) fn note(line: &str) {
    if REASONS.iter().any(|reason| line.contains(reason))
        && let Some(mark) = mark()
    {
        fs::write(mark, line).expect("the second try reads this");
    }
}

/// Lets a second try go on only when the first one failed for this reason.
pub(crate) fn check() -> io::Result<()> {
    let is_first = env::var("NEXTEST_ATTEMPT").is_ok_and(|number| number == "1");
    match mark() {
        Some(mark) if !is_first && !mark.exists() => {
            Err(io::Error::other("the first try failed for another reason"))
        }
        _ => Ok(()),
    }
}

/// The file that the first try leaves. Without nextest there is no second one.
fn mark() -> Option<PathBuf> {
    let run = env::var("NEXTEST_RUN_ID").ok()?;
    let test = env::var("NEXTEST_TEST_NAME").ok()?;
    let name = format!("{run}-{}", test.replace("::", "-"));
    Some(Path::new(env!("CARGO_TARGET_TMPDIR")).join(name))
}
