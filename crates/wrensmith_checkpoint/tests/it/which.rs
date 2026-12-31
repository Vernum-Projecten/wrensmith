// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Which checkpoints belong to a project, when the app cannot know it by itself.

use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use wrensmith_checkpoint::{
    CheckpointId, Checkpoints, Choice, Found, InUse, OldPlace, RestoreError, Rule, StoreError,
    StoreOf, Work,
};

use wrensmith_project::ProjectRoot;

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
    let first = only(world.stores().list()?.stores, 1)?;
    assert!(first.is_in_use == InUse::Yes && first.newest.is_some());
    fs::remove_dir_all(world.game())?;
    assert_eq!(ids(&world.open_at(&new)?)?, [], "nobody can know it");
    let first = only(world.stores().list()?.stores, 1)?;
    assert_eq!(first.is_in_use, InUse::No);
    let place = first.project.as_ref().ok_or("no place")?;
    assert!(place.raw().ends_with("game"));
    assert_eq!(ids(&world.choose(&new, Choice::ByHand(&first))?)?, [made]);
    assert_eq!(ids(&world.open_at(&new)?)?, [made]);
    // The list is old when somebody deleted one in the meantime.
    world.stores().delete(&first, &quiet())?;
    assert!(world.choose(&new, Choice::ByHand(&first)).is_err());
    assert_eq!(ids(&world.open_at(&new)?)?, [made]);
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
        let damaged = only(world.stores().list()?.stores, 1)?;
        assert_eq!(damaged.project, None);
        let chosen = world.choose(&world.game(), Choice::ByHand(&damaged))?;
        assert_eq!(ids(&chosen)?, [made]);
        assert_eq!(ids(&world.open()?)?, [made]);
        // The first one can be of another project, so only a person deletes it.
        assert_eq!(world.look_for(&world.game())?.unread.len(), 1);
        world.stores().delete(&damaged, &quiet())?;
        assert!(world.look_for(&world.game())?.unread.is_empty());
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

/// Another window said that this folder is another project, so it uses another store now.
#[test]
fn checkpoints_that_went_away_in_another_window_are_not_used() -> Answer {
    let world = World::new()?;
    let made = project(&world, "game", false)?;
    let checkpoints = world.open()?;
    assert_eq!(ids(&world.choose(&world.game(), Choice::StartNew)?)?, []);
    let recorded = checkpoints.record(asked("two"), &quiet());
    assert!(matches!(recorded, Err(StoreError::Taken)), "{recorded:?}");
    // It was a mistake, and the list has the way back.
    let first = only(world.stores().list()?.stores, 1)?;
    assert_eq!(first.is_in_use, InUse::No);
    let chosen = world.choose(&world.game(), Choice::ByHand(&first))?;
    assert_eq!(ids(&chosen)?, [made]);
    assert_eq!(ids(&world.open()?)?, [made]);
    Ok(())
}

/// Records so often that nothing from before stays, and cleans up.
fn use_for_months(checkpoints: &Checkpoints, world: &World, folder: &Path) -> Answer {
    for number in 0..3 {
        fs::write(folder.join("scene"), format!("castle {number}"))?;
        checkpoints.record(asked("castle"), &quiet())?;
    }
    let rule = Rule { days: 0, newest: 1 };
    checkpoints.clean_up(rule, later(), &quiet())?;
    assert_eq!(ids(checkpoints)?.len(), 1);
    assert!(world.stores_folder()?.is_dir());
    Ok(())
}

/// How somebody picks the checkpoints of a project whose disk is away.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Mistake {
    /// From the list of all.
    ByHand,
    /// From that list, where the store no longer says whose it is.
    Damaged,
    /// As the answer to a question of the app, for a folder with the same name.
    Asked,
}

/// The rule: no answer that a person gives by mistake may lose a checkpoint.
#[test]
fn a_wrong_answer_takes_no_checkpoint_from_another_project() -> Answer {
    for mistake in [Mistake::ByHand, Mistake::Damaged, Mistake::Asked] {
        for has_ids in [true, false] {
            let world = World::new()?;
            let made = project(&world, "disk/island", has_ids)?;
            if mistake == Mistake::Damaged {
                fs::write(world.store()?.join("project.json"), "{")?;
            }
            fs::rename(world.path("disk"), world.path("away"))?;
            let castle = world.path(if mistake == Mistake::Asked {
                "other/island"
            } else {
                "castle"
            });
            copy(&world.path("away/island"), &castle)?;
            let chosen = if mistake == Mistake::Asked {
                let Found::Choose(found) = world.look_for(&castle)?.found else {
                    return Err("it did not ask".into());
                };
                world.choose(&castle, Choice::Use(&found[0]))?
            } else {
                let first = only(world.stores().list()?.stores, 1)?;
                assert_eq!(first.is_in_use, InUse::Unknown);
                world.choose(&castle, Choice::ByHand(&first))?
            };
            let case = format!("{mistake:?} {has_ids}");
            assert_eq!(ids(&chosen)?, [made], "{case}");
            use_for_months(&chosen, &world, &castle)?;

            fs::rename(world.path("away"), world.path("disk"))?;
            let island = world.path("disk/island");
            let back = if mistake == Mistake::Damaged {
                assert_eq!(world.look_for(&island)?.unread.len(), 1, "{case}");
                let stores = world.stores().list()?.stores;
                let damaged = stores.into_iter().find(|one| one.project.is_none());
                let damaged = damaged.ok_or("the damaged store is gone")?;
                world.choose(&island, Choice::ByHand(&damaged))?
            } else {
                world.open_at(&island)?
            };
            assert_eq!(ids(&back)?, [made], "{case}");
            assert_eq!(back.check(&quiet())?, [], "{case}");
            let scene = back.file(made, "scene".as_ref(), 99, &quiet())?;
            assert_eq!(scene.as_deref(), Some(&b"work of weeks"[..]), "{case}");
        }
    }
    Ok(())
}

/// Both sessions stay open, and each one records in a store of its own.
#[test]
fn a_store_in_use_can_be_chosen_and_stays_with_its_project() -> Answer {
    let world = World::new()?;
    let made = project(&world, "game", false)?;
    let game = world.open()?;
    // A large file and a small one lie in two kinds of places.
    world.write("large", vec![7; 400_000])?;
    let second = game.record(asked("two"), &quiet())?.checkpoint.id;
    let deleted = game.record(asked("deleted"), &quiet())?.checkpoint.id;
    game.delete(deleted, &quiet())?;
    let castle = world.path("castle");
    fs::create_dir_all(&castle)?;
    let first = only(world.stores().list()?.stores, 2)?;
    let chosen = world.choose(&castle, Choice::ByHand(&first))?;
    assert_eq!(ids(&chosen)?, [second, made]);
    // What the app remembers of the files of one project is wrong for another one.
    let stores = world.stores_folder()?.read_dir()?.flatten();
    let remembers = stores.filter(|store| store.path().join("seen").exists());
    assert_eq!(remembers.count(), 1);
    let next = chosen.record(asked("next"), &quiet())?.checkpoint.id;
    assert!(next > deleted, "no number is given twice");
    assert_eq!(chosen.check(&quiet())?, []);
    use_for_months(&chosen, &world, &castle)?;
    world.write("scene", "more work")?;
    let third = game.record(asked("three"), &quiet())?.checkpoint.id;
    assert_eq!(ids(&game)?, [third, second, made]);
    assert_eq!(game.check(&quiet())?, []);
    let large = game.file(second, "large".as_ref(), 500_000, &quiet())?;
    assert_eq!(large, Some(vec![7; 400_000]));
    // What was cleaned up there does not take a number here, and nothing follows the other one.
    assert_eq!(ids(&world.open_at(&castle)?)?.len(), 1);
    Ok(())
}

/// Nothing half is taken for a store, and the first one is as it was.
#[test]
fn a_copy_that_was_stopped_leaves_nothing() -> Answer {
    let world = World::new()?;
    let made = project(&world, "game", false)?;
    let castle = world.path("castle");
    fs::create_dir_all(&castle)?;
    let first = only(world.stores().list()?.stores, 1)?;
    let names = || -> std::io::Result<Vec<String>> {
        let entries = world.stores_folder()?.read_dir()?.flatten();
        let names = entries.map(|entry| entry.file_name().to_string_lossy().into_owned());
        let mut names: Vec<String> = names.collect();
        names.sort();
        Ok(names)
    };
    let before = names()?;
    let root = ProjectRoot::open(&castle)?;
    let mut has_ended = false;
    for steps in 0..100_u64 {
        let asked_for = AtomicU64::new(0);
        let goes_on = || asked_for.fetch_add(1, Ordering::Relaxed) < steps;
        let work = Work::new(&|_| {}, &goes_on);
        let choice = Choice::ByHand(&first);
        match world.stores().choose(&root, &world.own(), choice, &work) {
            Err(StoreError::Stopped) => assert_eq!(names()?, before, "{steps}"),
            chosen => {
                assert_eq!(ids(&chosen?)?, [made]);
                has_ended = true;
                break;
            }
        }
    }
    assert!(has_ended);
    // What a crash left goes with the next copy, and nobody takes it for a store.
    let rest = world.stores_folder()?.join("copy-of-a-crash");
    fs::create_dir_all(rest.join("store/checkpoints"))?;
    let listed = world.stores().list()?;
    assert_eq!((listed.stores.len(), listed.unread.len()), (2, 0));
    let first = only(listed.stores, 1)?;
    let other = world.path("other");
    fs::create_dir_all(&other)?;
    world.choose(&other, Choice::ByHand(&first))?;
    assert!(!rest.exists());
    Ok(())
}

/// The list is the only way back for a project that the app does not know again.
#[cfg(unix)]
#[test]
fn a_closed_folder_in_one_store_hides_no_other_one() -> Answer {
    use std::os::unix::fs::PermissionsExt as _;
    let world = World::new()?;
    project(&world, "one", false)?;
    let closed = world.store()?;
    project(&world, "two", false)?;
    let castle = world.path("castle");
    fs::create_dir_all(&castle)?;
    let set = |path: &Path, mode| fs::set_permissions(path, fs::Permissions::from_mode(mode));
    // Whether the store can still say whose it is.
    for (name, is_listed) in [("packs", true), ("checkpoints", false), ("", false)] {
        let folder = closed.join(name);
        set(&folder, 0o000)?;
        let listed = world.stores().list()?;
        let place = |one: &StoreOf| one.project.as_ref().map(|place| place.raw().to_owned());
        let find = |name: &str| {
            let mut stores = listed.stores.iter();
            stores.find(|one| place(one).is_some_and(|place| place.ends_with(name)))
        };
        let two = find("two").ok_or("the other one is hidden")?;
        assert!(two.bytes.is_some_and(|bytes| bytes > 0), "{name}");
        let one = find("one");
        assert_eq!(one.is_some(), is_listed, "{name}");
        assert_eq!(listed.unread.len(), usize::from(!is_listed), "{name}");
        if let Some(one) = one {
            assert_eq!(one.bytes, None);
            // Such a one cannot be copied, and nothing half stays.
            let refused = world.choose(&castle, Choice::ByHand(one));
            assert!(matches!(refused, Err(StoreError::Store { .. })));
            assert_eq!(world.stores_folder()?.read_dir()?.count(), 3);
        }
        set(&folder, 0o700)?;
    }
    Ok(())
}
