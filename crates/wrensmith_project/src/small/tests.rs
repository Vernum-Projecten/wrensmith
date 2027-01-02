// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs::{self, File};
use std::time::{Duration, SystemTime};

use tempfile::TempDir;
use wrensmith_place::ProjectRoot;

use super::{Small, SmallPictures};
use crate::{Build, Folders};

const HUT: (&str, u32) = ("assets/hut.glb", 112);

fn project() -> (TempDir, ProjectRoot, SmallPictures) {
    let around = tempfile::tempdir().unwrap();
    let game = around.path().join("game");
    fs::create_dir_all(game.join("assets")).unwrap();
    fs::write(game.join("assets/hut.glb"), "hut").unwrap();
    let root = ProjectRoot::open(&game).unwrap();
    let small = SmallPictures::new(&Folders::inside(around.path(), Build::Release));
    (around, root, small)
}

/// The moment of a question that somebody asks long after the last change.
fn later() -> SystemTime {
    SystemTime::now() + Duration::from_secs(10)
}

#[test]
fn a_picture_is_there_until_its_file_or_its_texture_changes() {
    let (_around, root, small) = project();
    let files = ["assets/hut.glb", "assets/wood.png"];
    let picture = Small::Picture(b"png\n\nmore".to_vec());
    let keep = || small.keep(&root, HUT, &files, later(), &picture).unwrap();
    let find = || small.find(&root, HUT.0, HUT.1);
    assert_eq!(find(), None);
    assert!(keep());
    assert_eq!(find(), Some(picture.clone()));
    assert_eq!(small.find(&root, HUT.0, 64), None, "another size");

    fs::write(root.folder().join("assets/wood.png"), "wood").unwrap();
    assert_eq!(find(), None, "the texture came");
    assert!(keep());
    fs::write(root.folder().join("assets/hut.glb"), "house").unwrap();
    assert_eq!(find(), None, "the model changed");
    let ended = Small::EndedTheEngine;
    assert!(
        small
            .keep(&root, HUT, &files[..1], later(), &ended)
            .unwrap()
    );
    assert_eq!(find(), Some(ended));
    fs::write(root.folder().join("assets/wood.png"), "better wood").unwrap();
    assert_eq!(
        find(),
        None,
        "its texture is another one, so it can work now"
    );
    let late = Small::TookTooLong { run: 7 };
    assert!(small.keep(&root, HUT, &files[..1], later(), &late).unwrap());
    assert_eq!(find(), Some(late));
}

/// Nobody knows which content the engine read then.
#[test]
fn a_file_that_changes_meanwhile_leaves_no_picture() {
    let (_around, root, small) = project();
    let picture = Small::Picture(Vec::new());
    let asked = SystemTime::now() - Duration::from_secs(60);
    assert!(!small.keep(&root, HUT, &[HUT.0], asked, &picture).unwrap());
    assert_eq!(small.find(&root, HUT.0, HUT.1), None);
}

#[test]
fn the_ones_that_nobody_needed_go_first() {
    let (_around, root, mut small) = project();
    small.most = 4000;
    let picture = Small::Picture(vec![1; 900]);
    let sides = [1, 2, 3, 4, 5];
    for (side, age) in sides.into_iter().zip([10, 50, 40, 30, 0]) {
        assert!(
            small
                .keep(&root, (HUT.0, side), &[HUT.0], later(), &picture)
                .unwrap()
        );
        let place = small.place(&root, HUT.0, side);
        if let Ok(file) = File::options().write(true).open(place) {
            file.set_modified(SystemTime::now() - Duration::from_secs(age))
                .unwrap();
        }
    }
    let left = sides.map(|side| small.find(&root, HUT.0, side).is_some());
    assert_eq!(left, [true, false, false, true, true]);
}
