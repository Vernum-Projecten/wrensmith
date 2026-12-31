// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::time::{Instant, SystemTime};

use wrensmith_checkpoint::Rule;

use crate::support::{Answer, World, asked, later, quiet};

#[expect(clippy::integer_division, reason = "nobody needs the rest")]
fn megabytes(bytes: u64) -> u64 {
    bytes / 1_000_000
}

/// Writes bytes that no program can make smaller.
fn noise(size: usize, seed: u64) -> Vec<u8> {
    let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    let mut bytes = Vec::with_capacity(size + 8);
    while bytes.len() < size {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        bytes.extend_from_slice(&state.to_le_bytes());
    }
    bytes.truncate(size);
    bytes
}

/// Measures 20,000 files and 13 large ones, together about 3 GB. Run it with
/// `cargo nextest run --release -p wrensmith_checkpoint --run-ignored only --no-capture size`.
#[test]
#[ignore = "it needs 10 GB of the disk and measures only"]
fn a_large_project() -> Answer {
    const LARGE: usize = 200 * 1024 * 1024;
    let world = World::new()?;
    for number in 0..20_000_u64 {
        let size = if number % 2 == 0 {
            1_000
        } else {
            2_000 + usize::try_from(number)? * 3
        };
        world.write(
            &format!("assets/{}/{number}.bin", number % 200),
            noise(size, number + 1),
        )?;
    }
    for number in 0..13 {
        world.write(
            &format!("models/{number}.glb"),
            noise(LARGE, 1_000_000 + number),
        )?;
    }
    let checkpoints = world.open()?;
    let mut report = String::new();
    let mut measure = |what: &str, act: &mut dyn FnMut() -> Answer| -> Answer {
        let start = Instant::now();
        act()?;
        let time = start.elapsed();
        writeln!(
            report,
            "{what}: {time:.2?}, store {} MB",
            megabytes(checkpoints.bytes()?)
        )?;
        Ok(())
    };
    let mut first = None;
    measure("first checkpoint", &mut || {
        first = Some(checkpoints.record(asked("first"), &quiet())?.checkpoint);
        Ok(())
    })?;
    let first = first.ok_or("no checkpoint")?;
    measure("nothing changed", &mut || {
        checkpoints.record(asked("same"), &quiet())?;
        Ok(())
    })?;
    for number in 0..10 {
        world.write(&format!("assets/{number}/{number}.bin"), "changed")?;
    }
    let mut model = fs::OpenOptions::new()
        .append(true)
        .open(world.game().join("models/0.glb"))?;
    model.write_all(b"changed")?;
    drop(model);
    measure("changes since the first", &mut || {
        assert_eq!(
            checkpoints.changes_since(first.id, &quiet())?.changed.len(),
            11
        );
        Ok(())
    })?;
    measure("ten small files and a model changed", &mut || {
        checkpoints.record(asked("second"), &quiet())?;
        Ok(())
    })?;
    measure("restore those", &mut || {
        let restored = checkpoints.restore(first.id, SystemTime::now(), &quiet())?;
        assert_eq!(restored.written.len(), 11);
        Ok(())
    })?;
    fs::remove_dir_all(world.game().join("assets"))?;
    fs::remove_dir_all(world.game().join("models"))?;
    measure("restore everything", &mut || {
        let restored = checkpoints.restore(first.id, SystemTime::now(), &quiet())?;
        assert_eq!(restored.written.len(), 20_013);
        Ok(())
    })?;
    measure("clean up", &mut || {
        checkpoints.clean_up(Rule { days: 0, newest: 2 }, later(), &quiet())?;
        Ok(())
    })?;
    println!(
        "{} files, {} MB\n{report}",
        first.files,
        megabytes(first.bytes)
    );
    Ok(())
}
