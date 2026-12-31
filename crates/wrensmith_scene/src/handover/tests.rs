// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the random edits of the list of undo do not reach: large scenes and damaged data.

use super::*;
use crate::command::{Author, Command, Edit};
use crate::history::OpenScene;

fn large() -> OpenScene {
    let label = "x".repeat(1000);
    let things: Vec<String> = (0..3000)
        .map(|thing| format!("#Thing{thing} Label(\"{label}\") Children [ #In{thing} ]"))
        .collect();
    OpenScene::from_file(&things.join("\n--\n")).unwrap()
}

#[test]
fn a_large_scene_goes_in_pieces() {
    let scene = large();
    let pieces = scene.document().hand_over();
    assert!(pieces.len() > 2, "{}", pieces.len());
    let largest = pieces.iter().map(|piece| piece.0.len()).max().unwrap();
    assert!(largest < PIECE * 2, "{largest}");
    let copy = Document::copy_of(&pieces).unwrap();
    assert_eq!(copy.write(), scene.document().write());
    assert_eq!(copy.all_things(), scene.document().all_things());
    // Without the first piece, the things of the others have nowhere to go.
    assert!(Document::copy_of(&pieces[1..]).is_err());
}

#[test]
fn a_change_for_another_state_is_refused() {
    let mut scene = OpenScene::from_file("#A -- #B").unwrap();
    let mut copy = Document::copy_of(&scene.document().hand_over()).unwrap();
    let mut remove = |at: usize| {
        let things = vec![scene.document().all_things()[at]];
        let command = Command::new(Author::Person, vec![Edit::Duplicate { things }]);
        let done = scene.run(&command).unwrap();
        scene.document().hand_over_change(&done)
    };
    let (_lost, second) = (remove(1), remove(2));
    // The place of the second is beside a thing that never came.
    assert!(copy.follow(&second).is_err() || copy.write() != scene.document().write());
}

#[test]
fn damaged_bytes_are_refused() {
    let scene = OpenScene::from_file("#A B [ #C ]").unwrap();
    let whole = scene.document().hand_over().remove(0).into_bytes();
    for end in 0..whole.len() {
        let cut = Handover::from_bytes(whole[..end].to_vec());
        assert!(Document::copy_of(&[cut]).is_err(), "{end}");
    }
    assert!(Document::copy_of(&[]).is_err());
    for at in 0..whole.len() {
        let mut other = whole.clone();
        other[at] ^= 0x15;
        // It may still be a scene, but nothing panics or goes on for ever.
        if let Ok(copy) = Document::copy_of(&[Handover::from_bytes(other)]) {
            drop(copy.write());
        }
    }
}

/// Other programs put a byte order mark at the start of a file, or take it away.
#[test]
fn a_copy_follows_the_mark_at_the_start_of_the_file() {
    let mut scene = OpenScene::from_file("#A").unwrap();
    let mut copy = Document::copy_of(&scene.document().hand_over()).unwrap();
    for text in ["\u{feff}#A\n--\n#B", "#A\n--\n#B", "\u{feff}#A"] {
        let done = scene.read_again(text).unwrap();
        copy.follow(&scene.document().hand_over_change(&done))
            .unwrap();
        assert_eq!(scene.document().write(), text);
        assert_eq!(copy.write(), text);
        let whole = Document::copy_of(&scene.document().hand_over()).unwrap();
        assert_eq!(whole.write(), text);
    }
}
