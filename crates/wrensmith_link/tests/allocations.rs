// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Counts what an input and a picture cost in memory, on both sides together.
//!
//! It is a test program of its own, because it counts everything that its process does.

use std::sync::Arc;
use std::thread;
use std::time::Duration;

use dhat::{HeapStats, Profiler};
use wrensmith_link::app::{Door, Engine, Expected, Pulse};
use wrensmith_link::engine::{Abilities, Drawing, FromApp, Introduction, Link, PixelFormat};
use wrensmith_link::message::{Input, InputNumber, PixelSize, Point};
use wrensmith_project::{Build, Folders};

#[global_allocator]
static MEMORY: dhat::Alloc = dhat::Alloc;

const LONG: Duration = Duration::from_secs(60);

type Outcome = Result<(), Box<dyn std::error::Error>>;

fn meet() -> Result<(Engine, Link), Box<dyn std::error::Error>> {
    let around = tempfile::tempdir()?;
    let door = Door::open(&Folders::inside(around.path(), Build::Release))?;
    let invitation = door.invitation().clone();
    let introduction = Introduction {
        engine: "0.1.0".parse()?,
        bevy: "0.20.1".parse()?,
        abilities: Abilities::all(),
    };
    let link = thread::spawn(move || Link::join(invitation, introduction, LONG));
    let expected = Expected {
        app: "0.1.0".parse()?,
        bevy: "0.20.1".parse()?,
        // One that never disturbs the counting.
        pulse: Pulse {
            every: LONG,
            patience: LONG,
        },
    };
    let engine = door.wait(&expected, LONG)?;
    let link = link.join().map_err(|_panic| "the engine side panicked")??;
    Ok((engine, link))
}

/// Pixels that stay where they are, as the memory of a graphics card does.
struct Shared(Arc<Vec<u8>>);

impl AsRef<[u8]> for Shared {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

#[test]
#[expect(
    clippy::panic_in_result_fn,
    reason = "a test uses `?` for its setup and an assertion for its answer"
)]
fn an_input_takes_no_memory_and_a_picture_takes_its_own_size_once() -> Outcome {
    let (engine, link) = meet()?;
    // Everything has its buffers after some of them.
    round(&engine, &link, 100)?;
    let _profiler = Profiler::builder().testing().build();

    let before = HeapStats::get();
    round(&engine, &link, 1000)?;
    let after = HeapStats::get();
    let blocks = after.total_blocks - before.total_blocks;
    println!("1,000 inputs took {blocks} pieces of memory");
    assert!(blocks < 50, "{blocks} pieces for 1,000 inputs");

    let size = PixelSize::new(1280, 800).ok_or("a size")?;
    let bytes: u64 = 1280 * 800 * 4;
    let pixels = Arc::new(vec![7; usize::try_from(bytes)?]);
    let before = HeapStats::get();
    for _ in 0..20 {
        let pixels = Shared(Arc::clone(&pixels));
        let input = InputNumber::default();
        link.show(Drawing::new(
            size,
            PixelFormat::Bgra8Srgb,
            1280 * 4,
            pixels,
            input,
        )?);
        while engine.picture().is_none() {
            thread::yield_now();
        }
    }
    let after = HeapStats::get();
    let taken = after.total_bytes - before.total_bytes;
    let blocks = after.total_blocks - before.total_blocks;
    println!("20 pictures of {bytes} bytes took {taken} bytes in {blocks} pieces");
    assert!(taken < bytes * 21, "{taken} bytes");
    Ok(())
}

/// Sends inputs one by one, and waits for each at the other side.
fn round(engine: &Engine, link: &Link, many: u16) -> Outcome {
    for number in 0..many {
        let to = Point::new(f32::from(number), 1.0).ok_or("a place")?;
        engine.input(Input::PointerMoved { to });
        if !matches!(link.next_within(LONG), Some(FromApp::Input { .. })) {
            return Err("the input".into());
        }
    }
    Ok(())
}
