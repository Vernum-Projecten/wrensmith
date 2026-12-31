// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Which checkpoints belong to a project, when the app cannot know it by itself.

use std::fs;
use std::path::Path;

use wrensmith_checkpoint::{
    CheckpointId, Checkpoints, Choice, Found, OldPlace, RestoreError, StoreError, StoreOf,
};

use crate::support::{Answer, World, asked, later, quiet};

fn ids(checkpoints: &Checkpoints) -> Result<Vec<CheckpointId>, StoreError> {
    Ok(checkpoints.list()?.0.iter().map(|one| one.id).collect())
}

/// Makes a project at a place of the world, with a checkpoint.
fn project(
    world: &World,
    at: &str,
    has_id: bool,
) -> Result<CheckpointId, Box<dyn std::error::Error>> {
    let folder = world.path(at);
    fs::create_dir_all(&folder)?;
    fs::write(folder.join("scene"), "work of weeks")?;
    if has_id {
        let id = "a".repeat(32);
        let text = format!("version = 1\n\n[project]\nid = \"{id}\"\n");
        fs::write(folder.join("wrensmith.toml"), text)?;
    }
    let made = world.open_at(&folder)?.record(asked("one"), &quiet())?;
    Ok(made.checkpoint.id)
}

fn copy(from: &Path, to: &Path) -> Answer {
    fs::create_dir_all(to)?;
    for entry in from.read_dir()? {
        let entry = entry?;
        fs::copy(entry.path(), to.join(entry.file_name()))?;
    }
    Ok(())
}

/// Somebody opens a backup once to look whether it is good, and later the first one is gone.
#[test]
fn an_empty_store_hides_no_question() -> Answer {
    for is_same in [true, false] {
        let world = World::new()?;
        let made = project(&world, "game", true)?;
        let backup = world.path("backup");
        copy(&world.game(), &backup)?;
        assert_eq!(ids(&world.open_at(&backup)?)?, []);
        fs::remove_dir_all(world.game())?;
        let Found::Choose(found) = world.look_for(&backup)?.found else {
            return Err("it did not ask".into());
        };
        assert_eq!((found.len(), found[0].checkpoints), (1, 1));
        assert_eq!(found[0].old_place, OldPlace::Gone);
        let (choice, expected) = if is_same {
            (Choice::Use(&found[0]), vec![made])
        } else {
            (Choice::StartNew, vec![])
        };
        assert_eq!(ids(&world.choose(&backup, choice)?)?, expected);
        // The answer counts from now on.
        for _ in 0..2 {
            assert_eq!(ids(&world.open_at(&backup)?)?, expected);
        }
    }
    Ok(())
}

/// A new computer with another name of the user, or a copy whose first one is deleted. It has no id.
#[test]
fn a_copy_without_an_id_is_known_by_its_name() -> Answer {
    let world = World::new()?;
    let made = project(&world, "users/one/game", false)?;
    let new = world.path("users/two/game");
    copy(&world.path("users/one/game"), &new)?;
    // Beside the first one it is a project of its own.
    assert_eq!(ids(&world.open_at(&new)?)?, []);
    fs::remove_dir_all(world.path("users/one"))?;
    let Found::Choose(found) = world.look_for(&new)?.found else {
        return Err("it did not ask".into());
    };
    let chosen = world.choose(&new, Choice::Use(&found[0]))?;
    assert_eq!(ids(&chosen)?, [made]);
    assert_eq!(ids(&world.open_at(&new)?)?, [made]);
    Ok(())
}

fn only(stores: Vec<StoreOf>, checkpoints: usize) -> Result<StoreOf, Box<dyn std::error::Error>> {
    let mut found = stores
        .into_iter()
        .filter(|one| one.checkpoints == checkpoints);
    Ok(found.next().ok_or("not in the list")?)
}

/// The folder has a new name too, so nothing is left to know it by.
#[test]
fn checkpoints_can_be_chosen_by_hand() -> Answer {
    let world = World::new()?;
    let made = project(&world, "game", false)?;
    let new = world.path("new name");
    copy(&world.game(), &new)?;
    let first = only(world.stores().list()?, 1)?;
    assert!(first.is_in_use && first.newest.is_some());
    let refused = world.choose(&new, Choice::ByHand(&first));
    assert!(matches!(refused, Err(StoreError::Taken)), "{refused:?}");
    fs::remove_dir_all(world.game())?;
    assert_eq!(ids(&world.open_at(&new)?)?, [], "nobody can know it");
    let first = only(world.stores().list()?, 1)?;
    assert!(!first.is_in_use);
    let place = first.project.as_ref().ok_or("no place")?;
    assert!(place.raw().ends_with("game"));
    assert_eq!(ids(&world.choose(&new, Choice::ByHand(&first))?)?, [made]);
    assert_eq!(ids(&world.open_at(&new)?)?, [made]);
    // The list is old by now.
    let late = world.choose(&world.path("users"), Choice::ByHand(&first));
    assert!(late.is_err(), "{late:?}");
    Ok(())
}

/// The file that says whose it is can be damaged, with every checkpoint still there.
#[test]
fn a_store_that_does_not_say_whose_it_is_can_be_chosen() -> Answer {
    for is_gone in [true, false] {
        let world = World::new()?;
        let made = project(&world, "game", false)?;
        let note = world.store()?.join("project.json");
        if is_gone {
            fs::remove_file(&note)?;
        } else {
            let text = fs::read_to_string(&note)?;
            fs::write(&note, text.replacen("game", "gate", 1))?;
        }
        let opened = world.look_for(&world.game())?;
        assert_eq!(opened.unread.len(), 1);
        let damaged = only(world.stores().list()?, 1)?;
        assert_eq!(damaged.project, None);
        let chosen = world.choose(&world.game(), Choice::ByHand(&damaged))?;
        assert_eq!(ids(&chosen)?, [made]);
        let opened = world.look_for(&world.game())?;
        assert!(opened.unread.is_empty());
        assert_eq!(ids(&world.open()?)?, [made]);
        assert!(chosen.record(asked("two"), &quiet())?.checkpoint.id > made);
    }
    Ok(())
}

/// Its files would get into the checkpoints of the first one, and a restore would change them.
#[test]
fn another_project_in_the_place_of_an_open_one_stays_as_it_is() -> Answer {
    let world = World::new()?;
    let made = project(&world, "game", false)?;
    let checkpoints = world.open()?;
    let first = world.path("first");
    fs::rename(world.game(), &first)?;
    world.write("scene", "another game")?;
    world.write("own", "of its own")?;
    let there = world.there()?;
    let recorded = checkpoints.record(asked("two"), &quiet());
    assert!(
        matches!(recorded, Err(StoreError::ProjectMoved)),
        "{recorded:?}"
    );
    let restored = checkpoints.restore(made, later(), &quiet());
    let is_refused = matches!(
        restored,
        Err(RestoreError::Before(StoreError::ProjectMoved))
    );
    assert!(is_refused, "{restored:?}");
    assert_eq!(world.there()?, there);
    assert_eq!(ids(&checkpoints)?, [made]);
    // The first one works on as soon as it is back.
    fs::rename(world.game(), world.path("second"))?;
    fs::rename(&first, world.game())?;
    checkpoints.record(asked("two"), &quiet())?;
    Ok(())
}

/// Another window gave them to another project in the meantime.
#[test]
fn checkpoints_that_went_to_another_project_are_not_used() -> Answer {
    let world = World::new()?;
    project(&world, "game", false)?;
    let checkpoints = world.open()?;
    fs::rename(world.game(), world.path("first"))?;
    let new = world.path("new name");
    copy(&world.path("first"), &new)?;
    let store = only(world.stores().list()?, 1)?;
    world.choose(&new, Choice::ByHand(&store))?;
    fs::rename(world.path("first"), world.game())?;
    let recorded = checkpoints.record(asked("two"), &quiet());
    assert!(matches!(recorded, Err(StoreError::Taken)), "{recorded:?}");
    Ok(())
}
