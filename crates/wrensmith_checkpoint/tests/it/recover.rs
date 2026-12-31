// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The note about a restore is damaged, so nobody knows any more what the restore was about.

use std::fs;
#[cfg(unix)]
use std::path::Path;
use std::time::SystemTime;

use wrensmith_checkpoint::{
    Checkpoints, Choice, Recovered, RestoreError, Rule, StoreError, Way, WhyStays,
};

use crate::stopped::{is_somewhere, with_a_held_file};
#[cfg(unix)]
use crate::support::asked;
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
    assert_eq!(stays.why, WhyStays::HasMore);
    let there = fs::read(world.game().join(stays.folder.raw()).join("notes.txt"))?;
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

/// The user said that this is another project, so the earlier store knows the folder and does not look any more.
#[test]
fn a_text_comes_back_after_a_new_start() -> Answer {
    let world = with_a_held_file(HELD)?;
    let new = world.choose(&world.game(), Choice::StartNew)?;
    let recovered = new.recover(&quiet())?;
    has_come_back(&world, &recovered)
}

/// Another project has a copy of the checkpoints, and its note is whole.
#[test]
fn a_note_in_a_copy_hides_no_text() -> Answer {
    let world = with_a_held_file(HELD)?;
    let castle = world.path("castle");
    fs::create_dir_all(&castle)?;
    let note = world.store()?.join("restoring.json");
    let stores = world.stores().list()?.stores;
    let store = stores.first().ok_or("no store")?;
    let copied = world.choose(&castle, Choice::ByHand(store))?;
    // The question there names the project in which the restore began.
    let unfinished = copied.unfinished(&quiet())?.ok_or("no restore")?;
    let began_in = unfinished.began_in.ok_or("it does not say where")?;
    assert_eq!(began_in.raw().canonicalize()?, world.game().canonicalize()?);
    let checkpoints = world.open()?;
    let unfinished = checkpoints.unfinished(&quiet())?.ok_or("no restore")?;
    assert_eq!(unfinished.began_in, None);
    fs::write(note, "{")?;
    let recovered = checkpoints.recover(&quiet())?;
    has_come_back(&world, &recovered)
}

fn has_come_back(world: &World, recovered: &Recovered) -> Answer {
    // A store without a checkpoint knows no text, so an earlier one can come with it.
    let texts = recovered.given_back.iter();
    let texts = texts.map(|back| fs::read(world.game().join(back.raw())));
    let texts = texts.collect::<Result<Vec<_>, _>>()?;
    let count = texts.iter().filter(|text| text.starts_with(HELD)).count();
    assert_eq!(count, 1, "{recovered:?}");
    assert!(recovered.stays.is_empty(), "{recovered:?}");
    assert_eq!(ours(world)?, Vec::<String>::new());
    Ok(())
}

/// Nobody knows whether the project of that restore still needs the folder, so it is only told.
#[test]
fn the_folder_of_a_project_that_moved_is_told() -> Answer {
    is_told_after_a_move(false)?;
    // A new folder in the old place is not that project.
    is_told_after_a_move(true)
}

fn is_told_after_a_move(is_place_taken: bool) -> Answer {
    let world = with_a_held_file(HELD)?;
    let before = ours(&world)?;
    let around = world.open_at(world.around())?;
    fs::rename(world.game(), world.path("moved"))?;
    if is_place_taken {
        fs::create_dir_all(world.game())?;
    }
    let recovered = around.recover(&quiet())?;
    assert!(recovered.given_back.is_empty(), "{recovered:?}");
    let whys: Vec<_> = recovered.stays.iter().map(|stays| stays.why).collect();
    assert_eq!(whys, [WhyStays::OfAnotherProject], "{recovered:?}");
    if is_place_taken {
        fs::remove_dir(world.game())?;
    }
    fs::rename(world.path("moved"), world.game())?;
    assert_eq!(ours(&world)?, before);
    Ok(())
}

/// Nobody may look into the folder that ours lies in. The next checkpoint after that finds it.
#[cfg(unix)]
#[test]
fn a_closed_folder_is_told_and_looked_into_the_next_time() -> Answer {
    use std::os::unix::fs::PermissionsExt as _;
    let world = crate::moved::stopped(false)?;
    fs::write(world.store()?.join("restoring.json"), "{")?;
    let folder = world.game().join("folder");
    let set = |mode| fs::set_permissions(&folder, fs::Permissions::from_mode(mode));
    let checkpoints = world.open()?;
    set(0o000)?;
    let recovered = checkpoints.recover(&quiet());
    set(0o755)?;
    let recovered = recovered?;
    assert!(recovered.given_back.is_empty(), "{recovered:?}");
    let [stays] = &recovered.stays[..] else {
        return Err(format!("{recovered:?}").into());
    };
    assert_eq!(stays.why, WhyStays::Closed);
    assert_eq!(stays.folder.raw().as_path(), Path::new("folder"));
    let made = checkpoints.record(asked("one"), &quiet())?.checkpoint.id;
    let left_out = checkpoints.left_out(made, &quiet())?;
    let mut names = left_out.iter().map(|one| one.path.raw().to_string_lossy());
    assert!(
        names.any(|name| name.contains(".wrensmith-")),
        "{left_out:?}"
    );
    has_come_back(&world, &checkpoints.recover(&quiet())?)
}

/// Our own folder is closed, for writing or for everything but the names in it.
#[cfg(unix)]
#[test]
fn a_text_that_nobody_may_take_out_is_told_and_stops_nothing() -> Answer {
    use std::os::unix::fs::PermissionsExt as _;
    for mode in [0o444, 0o555] {
        let world = with_a_held_file(HELD)?;
        fs::write(world.store()?.join("restoring.json"), "{")?;
        let there = world.there()?;
        let folder = there.keys().find(|name| name.contains(".wrensmith-"));
        let folder = folder.ok_or("no folder of ours")?;
        let full = world.game().join(folder);
        let set = |mode| fs::set_permissions(&full, fs::Permissions::from_mode(mode));
        let checkpoints = world.open()?;
        set(mode)?;
        let recovered = checkpoints.recover(&quiet());
        let unfinished = checkpoints.unfinished(&quiet());
        set(0o755)?;
        let recovered = recovered?;
        let [stays] = &recovered.stays[..] else {
            return Err(format!("{mode:o}: {recovered:?}").into());
        };
        assert_eq!(stays.why, WhyStays::Closed, "{mode:o}");
        assert_eq!(stays.folder.raw().as_path(), Path::new(folder));
        assert!(recovered.given_back.is_empty(), "{recovered:?}");
        assert_eq!(unfinished?, None, "{mode:o}");
        has_come_back(&world, &checkpoints.recover(&quiet())?)?;
    }
    Ok(())
}
