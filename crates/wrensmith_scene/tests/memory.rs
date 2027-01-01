// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Counts how much memory a scene file can ask for. The limits of the reader decide it, so a file from somebody
//! else cannot fill the computer.
//!
//! It is a test program of its own, because it counts everything that its process does.

use dhat::{HeapStats, Profiler};
use wrensmith_bsn::Limits;
use wrensmith_scene::{Author, Command, Edit, OpenScene};

#[global_allocator]
static MEMORY: dhat::Alloc = dhat::Alloc;

/// Returns the most bytes that were there at once.
fn most_bytes(work: impl FnOnce()) -> usize {
    let profiler = Profiler::builder().testing().build();
    work();
    let most = HeapStats::get().max_bytes;
    drop(profiler);
    most
}

#[test]
fn a_scene_file_asks_for_no_more_memory_than_its_limits_allow() {
    // A part of the limits, because this is slow with a count of all memory. So the most for a whole file is 500 MiB.
    const PART: usize = 50;
    const MOST: usize = (500_usize << 20).div_euclid(PART);
    let limits = Limits::default();
    let some = |limit: usize| limit.div_euclid(PART);
    let values = format!("A({})", "1,".repeat(some(limits.values)));
    let several = [values.as_str(); 8].join("\n");
    let parts = "A ".repeat(some(limits.parts) - 1);
    let things = "-- ".repeat(some(limits.parts));
    let texts = format!("A(\"{}\")", "a".repeat(some(limits.bytes) - 10));
    for (what, text) in [
        ("values", values),
        ("several parts with values", several),
        ("parts", parts),
        ("things", things),
        ("one text", texts),
    ] {
        let mut scene = None;
        let open = most_bytes(|| scene = OpenScene::from_file(&text).ok());
        assert!(scene.is_some(), "{what}");
        println!("{what}: {} bytes take {open}", text.len());
        assert!(open <= MOST, "{what} take {open} bytes");
        if what == "values" {
            let mut scene = OpenScene::from_file(&text).unwrap();
            let edit = Edit::SetValue {
                things: scene.document().all_things(),
                part: "A".to_owned(),
                field: "7".parse().unwrap(),
                value: "2".to_owned(),
            };
            let command = Command::new(Author::Person, vec![edit]);
            let change = most_bytes(|| drop(scene.run(&command).unwrap()));
            println!("a change of one of them takes {change} bytes");
            assert!(change <= MOST, "{change}");
        }
    }
}
