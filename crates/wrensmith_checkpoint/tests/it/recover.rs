// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The note about a restore is damaged, so nobody knows any more what the restore was about.

use std::fs;
use std::time::SystemTime;

use wrensmith_checkpoint::{Checkpoints, RestoreError, Rule, StoreError, Way};

use crate::stopped::{is_somewhere, with_a_held_file};
use crate::support::{Answer, World, later, quiet};

const HELD: &[u8] = b"held text";
const NOTES: [&str; 2] = ["restoring.json", "waiting.json"];

fn ours(world: &World) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let there = world.there()?.into_keys();
    Ok(there.filter(|name| name.contains(".wrensmith-")).collect())
}

/// Asks for the answer of everything that needs the note.
fn are_stopped(checkpoints: &Checkpoints, note: &str) -> Answer {
    let first = checkpoints.list()?.0.pop().ok_or("no checkpoint")?.id;
    let is_note = |error: Option<StoreError>| matches!(error, Some(StoreError::DamagedNote(_)));
    let cleaned = checkpoints.clean_up(Rule::default(), later(), &quiet());
    assert!(is_note(cleaned.err()), "{note}");
    assert!(is_note(checkpoints.delete(first, &quiet()).err()), "{note}");
    let error = if note == "restoring.json" {
        checkpoints.restore(first, later(), &quiet()).err()
    } else {
        checkpoints.fetch_from_disks(&quiet()).err()
    };
    assert!(
        matches!(
            error,
            Some(RestoreError::Before(StoreError::DamagedNote(_)))
        ),
        "{note}: {error:?}"
    );
    Ok(())
}

#[test]
fn a_damaged_note_stops_nothing_for_good_and_no_text_is_lost() -> Answer {
    for damage in ["{", "a changed number"] {
        for note in NOTES {
            let world = with_a_held_file(HELD)?;
            let path = world.store()?.join(note);
            if note == "waiting.json" {
                // The usual note goes too, so that nothing but the search finds our folder.
                fs::rename(world.store()?.join("restoring.json"), &path)?;
            }
            let text = if damage == "{" {
                damage.to_owned()
            } else {
                let text = fs::read_to_string(&path)?;
                let changed = text.replacen("\"before\": 2", "\"before\": 1", 1);
                assert_ne!(changed, text);
                changed
            };
            fs::write(&path, &text)?;
            let checkpoints = world.open()?;
            are_stopped(&checkpoints, note)?;

            let recovered = checkpoints.recover(&quiet())?;
            let [aside] = &recovered.notes[..] else {
                return Err(format!("{recovered:?}").into());
            };
            assert_eq!(fs::read_to_string(aside)?, text);
            let [back] = &recovered.given_back[..] else {
                return Err(format!("{recovered:?}").into());
            };
            assert!(fs::read(world.game().join(back.raw()))?.starts_with(HELD));
            assert!(recovered.stays.is_empty(), "{recovered:?}");
            assert_eq!(ours(&world)?, Vec::<String>::new());

            // From here on everything goes on as usual.
            assert_eq!(checkpoints.unfinished(&quiet())?, None);
            checkpoints.fetch_from_disks(&quiet())?;
            let first = checkpoints.list()?.0.pop().ok_or("no checkpoint")?.id;
            let restored = checkpoints.restore(first, later(), &quiet())?;
            assert_eq!(fs::read(world.game().join("folder/a"))?, b"first");
            checkpoints.clean_up(Rule::default(), later(), &quiet())?;
            let text = checkpoints.file(restored.before, back.raw(), 99, &quiet())?;
            assert!(text.is_some_and(|text| text.starts_with(HELD)));
            let again = checkpoints.recover(&quiet())?;
            assert_eq!((again.notes.len(), again.given_back.len()), (0, 0));
        }
    }
    Ok(())
}

#[test]
fn a_file_that_somebody_put_in_our_folder_is_told() -> Answer {
    let world = with_a_held_file(HELD)?;
    fs::write(world.store()?.join("restoring.json"), "{")?;
    let there = world.there()?;
    let folder = there.keys().find(|name| name.contains(".wrensmith-"));
    let folder = folder.ok_or("no folder of ours")?;
    world.write(&format!("{folder}/notes.txt"), "my own")?;
    let recovered = world.open()?.recover(&quiet())?;
    let [stays] = &recovered.stays[..] else {
        return Err(format!("{recovered:?}").into());
    };
    let there = fs::read(world.game().join(stays.raw()).join("notes.txt"))?;
    assert_eq!(there, b"my own");
    assert_eq!(recovered.given_back.len(), 1);
    Ok(())
}

/// The first project has another one in it, whose restore stopped and has a good note.
#[test]
fn the_folder_of_another_restore_stays_as_it_is() -> Answer {
    let world = with_a_held_file(HELD)?;
    let before = ours(&world)?;
    let around = world.open_at(world.around())?;
    let recovered = around.recover(&quiet())?;
    assert_eq!(recovered, wrensmith_checkpoint::Recovered::default());
    assert_eq!(ours(&world)?, before);
    let inner = world.open()?;
    inner.finish(Way::Back, SystemTime::now(), &quiet())?;
    assert!(is_somewhere(&world, HELD)?);
    Ok(())
}
