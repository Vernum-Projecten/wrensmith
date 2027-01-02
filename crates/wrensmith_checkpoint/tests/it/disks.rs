// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Disks of other kinds. The tests make them, which needs the rights of an administrator on Linux and
//! Windows, so only `cargo nextest run -p wrensmith_checkpoint --run-ignored only disks` runs them.

use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

use wrensmith_checkpoint::{Choice, Found, InUse, Progress, Rule, Step, StoreError, WhyKept, Work};

use wrensmith_test_disks::{Disk, Kind, copy_whole};

use crate::support::{Answer, World, asked, differences, quiet, times_are_coarse};

/// Makes a disk, and notes for the helpers of the tests that its times are coarse.
fn make_disk(kind: Kind, image: &Path, at: &Path) -> Result<Disk, Box<dyn std::error::Error>> {
    times_are_coarse();
    // FAT32 on Windows needs more than 32.
    Disk::make(kind, 40, image, at)
}

/// A project on a disk of this kind. Everything else of the test lies there too.
struct OnADisk {
    world: World,
    _disk: Disk,
    _around: tempfile::TempDir,
}

fn on_a_disk(kind: Kind) -> Result<OnADisk, Box<dyn std::error::Error>> {
    let around = tempfile::tempdir()?;
    let at = around.path().join("disk");
    let disk = make_disk(kind, &around.path().join("disk.dmg"), &at)?;
    let world = World::of(at.join("world"));
    fs::create_dir_all(world.game())?;
    Ok(OnADisk {
        world,
        _disk: disk,
        _around: around,
    })
}

/// Both contents are as long as each other, and written in the same moment for such a disk.
#[test]
#[ignore = "it makes a disk"]
fn a_change_in_the_same_moment_is_not_lost() -> Answer {
    for kind in Kind::COARSE {
        let on = on_a_disk(*kind)?;
        let world = &on.world;
        let checkpoints = world.open()?;
        for round in 0..10 {
            for name in ["replaced", "removed"] {
                world.write(name, format!("{round:03} old"))?;
            }
            fs::remove_file(world.game().join("removed"))?;
            let made = checkpoints.record(asked("one"), &quiet())?.checkpoint;
            for name in ["replaced", "removed"] {
                world.write(name, format!("{round:03} now"))?;
            }
            let game = world.game();
            let late = format!("{round:03} new");
            let progress = |progress: Progress| {
                if progress.step == Step::Preparing {
                    for name in ["replaced", "removed"] {
                        let _written = fs::write(game.join(name), &late);
                    }
                }
            };
            let work = Work::new(&progress, &|| true);
            let restored = checkpoints.restore(made.id, SystemTime::now(), &work)?;
            for name in ["replaced", "removed"] {
                let now = fs::read_to_string(world.game().join(name))?;
                assert_eq!(now, late, "{kind:?} {round} {name}");
            }
            let is_late = |(_, why): &(_, WhyKept)| *why == WhyKept::ChangedMeanwhile;
            assert!(restored.kept.len() >= 2 && restored.kept.iter().all(is_late));
        }
    }
    Ok(())
}

/// The write comes after the file moved, and leaves its size and its time as they were.
#[test]
#[ignore = "it makes a disk"]
fn a_write_to_an_open_file_in_the_same_moment_is_not_lost() -> Answer {
    use std::io::Write as _;
    for kind in Kind::COARSE {
        let on = on_a_disk(*kind)?;
        let world = &on.world;
        let checkpoints = world.open()?;
        for round in 0..8 {
            for name in ["a", "z"] {
                world.write(name, format!("{round:03} old"))?;
            }
            let made = checkpoints.record(asked("one"), &quiet())?.checkpoint;
            for name in ["a", "z"] {
                world.write(name, format!("{round:03} now"))?;
            }
            let open = fs::File::options()
                .write(true)
                .open(world.game().join("a"))?;
            let open = std::sync::Mutex::new(Some(open));
            let late = format!("{round:03} new");
            let progress = |progress: Progress| {
                if progress.step == Step::Changing
                    && progress.done == 2
                    && let Ok(mut open) = open.lock()
                    && let Some(mut file) = open.take()
                {
                    let _written = file.write_all(late.as_bytes());
                }
            };
            let work = Work::new(&progress, &|| true);
            checkpoints.restore(made.id, SystemTime::now(), &work)?;
            let now = fs::read_to_string(world.game().join("a"))?;
            assert_eq!(now, late, "{kind:?} {round}");
        }
    }
    Ok(())
}

/// Everything that we write goes through these two. A disk that forgets the flag of the system would let
/// a file replace another one, and nobody would know.
#[test]
#[ignore = "it makes a disk"]
fn a_move_never_replaces_a_file_on_any_disk() -> Answer {
    use wrensmith_project::{move_to_free_place, swap};
    for kind in Kind::COARSE.iter().chain(&[Kind::Usual]) {
        let on = on_a_disk(*kind)?;
        let world = &on.world;
        let game = world.game();
        let there = || -> Result<Vec<String>, Box<dyn std::error::Error>> {
            let all = world.there()?;
            let texts = all.iter().filter(|(name, _)| !name.contains("._"));
            Ok(texts.map(|one| format!("{one:?}")).collect())
        };
        world.write("new", "the new one")?;
        world.write("old", "the old one")?;
        let swapped = swap(&game.join("new"), &game.join("old"), &game.join("aside")).old;
        let after = there()?;
        let at = swapped.map_err(|error| format!("{kind:?}: {error:?} {after:?}"))?;
        assert_eq!(fs::read(game.join("old"))?, b"the new one", "{kind:?}");
        let old = fs::read(&at).map_err(|error| format!("{kind:?}: {error:?} {after:?}"))?;
        assert_eq!(old, b"the old one", "{kind:?}");

        world.write("taken", "somebody else's")?;
        let moved = move_to_free_place(&game.join("old"), &game.join("taken"));
        let error = moved.err().map(|error| error.kind());
        let exists = Some(std::io::ErrorKind::AlreadyExists);
        assert_eq!(error, exists, "{kind:?}: {:?}", there()?);
        let taken = fs::read(game.join("taken"))?;
        assert_eq!(taken, b"somebody else's", "{kind:?}");
    }
    Ok(())
}

/// Such a disk cannot exchange two files in one step, so everything goes the longer way.
#[test]
#[ignore = "it makes a disk"]
fn a_project_on_another_kind_of_disk_comes_back() -> Answer {
    for kind in Kind::COARSE {
        let on = on_a_disk(*kind)?;
        let world = &on.world;
        world.write("folder/a", "1")?;
        world.write("large", vec![1; 400_000])?;
        world.write("gone", "1")?;
        // Linux makes up the numbers on such a disk, so each opening there asks. Here one is enough.
        let checkpoints = world.open()?;
        let made = checkpoints.record(asked("one"), &quiet())?.checkpoint;
        let mut then = world.there()?;
        then.retain(|name, _| !name.contains("._"));
        world.write("folder/a", "2")?;
        world.write("large", vec![2; 400_000])?;
        world.write("new", "2")?;
        fs::remove_file(world.game().join("gone"))?;
        let mut now = world.there()?;
        now.retain(|name, _| !name.contains("._"));
        let restored = checkpoints.restore(made.id, SystemTime::now(), &quiet())?;
        // macOS keeps attributes in files of its own there, and makes them whenever it likes.
        let there = || -> Result<_, Box<dyn std::error::Error>> {
            let mut there = world.there()?;
            there.retain(|name, _| !name.contains("._"));
            Ok(there)
        };
        assert_eq!(
            differences(&then, &there()?),
            Vec::<String>::new(),
            "{kind:?}"
        );
        checkpoints.restore(restored.before, SystemTime::now(), &quiet())?;
        assert_eq!(
            differences(&now, &there()?),
            Vec::<String>::new(),
            "{kind:?}"
        );
    }
    Ok(())
}

/// A file gets another name only on its own disk, and nothing outside the project may change.
#[test]
#[cfg(unix)]
#[ignore = "it makes a disk"]
fn a_second_disk_in_a_project_comes_back() -> Answer {
    let world = World::new()?;
    let _disk = in_project(&world, "disk", Kind::Usual)?;
    fs::write(world.path("victim"), "outside")?;
    for name in ["scene", "folder/a", "gone"] {
        world.write(&format!("disk/{name}"), "1")?;
    }
    world.write("beside", "1")?;
    let made = world.record()?;
    for name in ["disk/scene", "disk/folder/a", "disk/new", "beside"] {
        world.write(name, "2")?;
    }
    fs::remove_file(world.game().join("disk/gone"))?;
    let trap = world.game().join("disk/.scene.wrensmith-tmp");
    crate::support::link(&world.path("victim"), &trap)?;
    let restored = world.restore(made.id)?;
    assert_eq!(restored.kept, []);
    for name in ["disk/scene", "disk/folder/a", "disk/gone", "beside"] {
        assert_eq!(fs::read(world.game().join(name))?, b"1", "{name}");
    }
    assert!(!world.game().join("disk/new").exists());
    assert_eq!(fs::read(world.path("victim"))?, b"outside");
    for folder in [world.game(), world.game().join("disk")] {
        for entry in folder.read_dir()? {
            let name = entry?.file_name().to_string_lossy().into_owned();
            assert!(!name.starts_with(".wrensmith-restoring"), "{name}");
        }
    }
    fs::remove_file(trap)?;
    Ok(())
}

#[test]
#[ignore = "it makes a disk"]
fn a_full_disk_does_not_stay_full() -> Answer {
    let on = on_a_disk(Kind::Usual)?;
    let world = &on.world;
    world.write("small", "small")?;
    let checkpoints = world.open()?;
    checkpoints.record(asked("one"), &quiet())?;
    let before = checkpoints.bytes()?;
    // The project lies on a disk with room, so nothing is shared.
    let far = World::new()?;
    far.write("large", vec![3; 60_000_000])?;
    let far_game = far.game();
    let far = world.open_at(&far_game)?;
    for _ in 0..3 {
        let full = far.record(asked("too large"), &quiet());
        assert!(matches!(full, Err(StoreError::DiskFull)), "{full:?}");
    }
    assert!(far.bytes()? < 100_000);
    far.clean_up(Rule::default(), SystemTime::now(), &quiet())?;
    assert_eq!(checkpoints.bytes()?, before);
    checkpoints.record(asked("two"), &quiet())?;
    Ok(())
}

/// Connects a new disk in the folder `disk` of the project.
#[cfg(unix)]
fn in_project(world: &World, name: &str, kind: Kind) -> Result<Disk, Box<dyn std::error::Error>> {
    let image = world.path(name).with_extension("dmg");
    make_disk(kind, &image, &world.game().join("disk"))
}

/// A restore that ended in the middle, with a text that somebody wrote to an open file after it. Keep both in this order:
/// the last one goes first, and a folder with a disk in it stays.
#[cfg(unix)]
fn stopped_with_a_held_file(kind: Kind) -> Result<(World, Disk), Box<dyn std::error::Error>> {
    use std::io::Write as _;
    let world = World::new()?;
    let disk = in_project(&world, "disk", kind)?;
    for text in ["first", "second"] {
        world.write("disk/a", text)?;
        world.write("disk/z", text)?;
        if text == "first" {
            world.record()?;
        }
    }
    let mut held = fs::File::options().write(true).open(disk.at.join("a"))?;
    assert!(!crate::stopped::restore_and_end(
        world.around(),
        "changing 1"
    )?);
    held.write_all(b"held text")?;
    Ok((world, disk))
}

/// Our folder lies on the disk, and no other folder there may take a file.
#[cfg(unix)]
#[test]
#[ignore = "it makes a disk"]
fn disk_of_its_own_that_becomes_a_repository() -> Answer {
    for way in [
        wrensmith_checkpoint::Way::On,
        wrensmith_checkpoint::Way::Back,
    ] {
        let (world, disk) = stopped_with_a_held_file(Kind::Usual)?;
        world.write("disk/.git/HEAD", "ref: refs/heads/main\n")?;
        world.write("disk/a", "written since")?;
        let checkpoints = world.open()?;
        checkpoints.finish(way, SystemTime::now(), &quiet())?;
        assert_eq!(checkpoints.unfinished(&quiet())?, None);
        assert_eq!(fs::read(disk.at.join("a"))?, b"written since");
        let newest = checkpoints.list()?.0.first().ok_or("none")?.id;
        let held = checkpoints.file(newest, "a 1".as_ref(), 99, &quiet())?;
        assert_eq!(held.as_deref(), Some(&b"held text"[..]), "{way:?}");
    }
    Ok(())
}

#[cfg(unix)]
#[test]
#[ignore = "it makes a disk"]
fn disk_of_its_own_that_is_away_while_a_restore_ends() -> Answer {
    for way in [
        wrensmith_checkpoint::Way::On,
        wrensmith_checkpoint::Way::Back,
    ] {
        let (world, disk) = stopped_with_a_held_file(Kind::Usual)?;
        disk.take_away()?;
        let checkpoints = world.open()?;
        let finished = checkpoints.finish(way, SystemTime::now(), &quiet())?;
        assert_eq!(finished.ok_or("nothing")?.not_connected.len(), 1);
        assert_eq!(checkpoints.fetch_from_disks(&quiet())?, []);
        disk.connect()?;
        let back = checkpoints.fetch_from_disks(&quiet())?;
        let [one] = back.as_slice() else {
            return Err(format!("{way:?}: {back:?}").into());
        };
        assert_eq!(fs::read(world.game().join(one.now.raw()))?, b"held text");
    }
    Ok(())
}

/// Two games, each the first folder of a disk of its own. A disk with FAT has the same mark as another one.
#[test]
#[ignore = "it makes a disk"]
fn disk_of_its_own_for_each_of_two_games() -> Answer {
    for kind in Kind::UNSURE {
        for has_ids in [true, false] {
            let world = World::new()?;
            let make = |name: &str| {
                make_disk(
                    *kind,
                    &world.path(name).with_extension("dmg"),
                    &world.path(name),
                )
            };
            let (one, two) = (make("one")?, make("two")?);
            let long_ago = SystemTime::now() - Duration::from_hours(1);
            for (disk, text) in [(&one, "work of one"), (&two, "work of two")] {
                fs::write(disk.at.join("scene"), text)?;
                let file = fs::File::options()
                    .write(true)
                    .open(disk.at.join("scene"))?;
                file.set_modified(long_ago)?;
                if has_ids {
                    let id = if text.ends_with("one") { "1" } else { "2" }.repeat(32);
                    let text = format!("version = 1\n[project]\nid = \"{id}\"\n");
                    fs::write(disk.at.join("wrensmith.toml"), text)?;
                }
            }
            let first = world.open_at(&one.at)?;
            first.record(asked("one"), &quiet())?;
            let second = match world.look_for(&two.at)?.found {
                // Linux takes the moment of connecting for the mark on exFAT, and Windows tells the number of
                // the disk. So the two never look alike there.
                Found::Ready(checkpoints) if has_ids || !cfg!(target_os = "macos") => *checkpoints,
                Found::Choose(_) if !has_ids => world.choose(&two.at, Choice::StartNew)?,
                found => return Err(format!("{kind:?} {has_ids}: {found:?}").into()),
            };
            assert_eq!(second.list()?.0, []);
            // Even in the place of the first one nothing is taken for unchanged.
            one.take_away()?;
            two.take_away()?;
            let moved = Disk::connected(*kind, two.image(), &one.at)?;
            let recorded = first.record(asked("the other one"), &quiet());
            if cfg!(windows) {
                assert!(
                    matches!(recorded, Err(StoreError::ProjectMoved)),
                    "{kind:?}"
                );
                continue;
            }
            let id = recorded?.checkpoint.id;
            let text = first.file(id, "scene".as_ref(), 99, &quiet())?;
            assert_eq!(text.as_deref(), Some(&b"work of two"[..]), "{kind:?}");
            drop(moved);
        }
    }
    Ok(())
}

/// The first folder of such a disk has the same mark on each of them.
#[cfg(unix)]
#[test]
#[ignore = "it makes a disk"]
fn disk_of_its_own_with_another_one_in_its_place() -> Answer {
    for kind in Kind::UNSURE {
        let (world, disk) = stopped_with_a_held_file(*kind)?;
        disk.take_away()?;
        let checkpoints = world.open()?;
        {
            let _other = in_project(&world, "other", *kind)?;
            let way = wrensmith_checkpoint::Way::Back;
            let finished = checkpoints.finish(way, SystemTime::now(), &quiet())?;
            assert_eq!(finished.ok_or("nothing")?.not_connected.len(), 1);
            assert_eq!(checkpoints.fetch_from_disks(&quiet())?, []);
        }
        disk.connect()?;
        let back = checkpoints.fetch_from_disks(&quiet())?;
        let [one] = back.as_slice() else {
            return Err(format!("{kind:?}: {back:?}").into());
        };
        let text = fs::read(world.game().join(one.now.raw()))?;
        assert!(text.starts_with(b"held text"), "{kind:?}");
        assert_eq!(checkpoints.fetch_from_disks(&quiet())?, []);
    }
    Ok(())
}

/// Writes a file with this text and an old time, so that only its content tells it apart.
fn fill(folder: &Path, text: &str) -> Answer {
    fs::create_dir_all(folder)?;
    fs::write(folder.join("scene"), text)?;
    let file = fs::File::options().write(true).open(folder.join("scene"))?;
    let long_ago = SystemTime::UNIX_EPOCH + Duration::from_hours(400_000);
    Ok(file.set_modified(long_ago)?)
}

/// Opens both before one has a checkpoint, and asks for a store for each with the text of its own.
fn have_their_own_stores(world: &World, games: [&Path; 2], case: &str) -> Answer {
    let first = world.open_at(games[0])?;
    let second = world.open_at(games[1])?;
    for (checkpoints, text) in [(&first, "work of one"), (&second, "work of two")] {
        let made = checkpoints.record(asked("a test"), &quiet())?.checkpoint;
        let file = checkpoints.file(made.id, "scene".as_ref(), 99, &quiet())?;
        assert_eq!(file.as_deref(), Some(text.as_bytes()), "{case}");
        assert_eq!(checkpoints.list()?.0.len(), 1, "{case}");
    }
    assert_eq!(world.stores().list()?.stores.len(), 2, "{case}");
    Ok(())
}

/// Both projects are open before anybody records, and both can come from one copy in the same second.
#[test]
#[ignore = "it makes a disk"]
fn two_open_projects_on_two_disks_never_share_a_store() -> Answer {
    for kind in Kind::COARSE {
        for folder in ["", "game"] {
            let world = World::new()?;
            let make = |name: &str| {
                make_disk(
                    *kind,
                    &world.path(name).with_extension("dmg"),
                    &world.path(name),
                )
            };
            let (one, two) = (make("one")?, make("two")?);
            let games = [one.at.join(folder), two.at.join(folder)];
            for (game, text) in games.iter().zip(["work of one", "work of two"]) {
                fill(game, text)?;
            }
            let case = format!("{kind:?} {folder:?}");
            have_their_own_stores(&world, [&games[0], &games[1]], &case)?;
        }
    }
    Ok(())
}

/// The first folders of two disks with FAT look the same, and both projects are open.
#[test]
#[ignore = "it makes a disk"]
fn a_choice_by_hand_takes_nothing_from_an_open_project() -> Answer {
    for kind in Kind::COARSE {
        let world = World::new()?;
        let make = |name: &str| {
            let image = world.path(name).with_extension("dmg");
            make_disk(*kind, &image, &world.path(name))
        };
        let (island, castle) = (make("island")?, make("castle")?);
        fill(&island.at, "work of island")?;
        fill(&castle.at, "work of castle")?;
        let first = world.open_at(&island.at)?;
        let one = first.record(asked("one"), &quiet())?.checkpoint.id;
        let stores = world.stores().list()?.stores;
        let [store] = &stores[..] else {
            return Err(format!("{kind:?}: {stores:?}").into());
        };
        assert_ne!(store.is_in_use, InUse::No, "{kind:?}");
        let second = world.choose(&castle.at, Choice::ByHand(store))?;
        for (checkpoints, text) in [(&second, "work of castle"), (&first, "work of island")] {
            let id = checkpoints.record(asked("two"), &quiet())?.checkpoint.id;
            let file = checkpoints.file(id, "scene".as_ref(), 99, &quiet())?;
            assert_eq!(file.as_deref(), Some(text.as_bytes()), "{kind:?}");
            assert_eq!(checkpoints.list()?.0.len(), 2, "{kind:?}");
        }
        let all = Rule { days: 0, newest: 1 };
        let later = SystemTime::now() + Duration::from_hours(48);
        assert_eq!(second.clean_up(all, later, &quiet())?, [one]);
        let file = first.file(one, "scene".as_ref(), 99, &quiet())?;
        assert_eq!(file.as_deref(), Some(&b"work of island"[..]), "{kind:?}");
    }
    Ok(())
}

/// The numbers of files say less on such a disk, and on Windows it has none.
#[test]
#[ignore = "it makes a disk"]
fn a_like_file_on_such_a_disk_is_noticed() -> Answer {
    for kind in Kind::COARSE {
        let on = on_a_disk(*kind)?;
        crate::record::notices_a_like_file(&on.world)
            .map_err(|error| format!("{kind:?}: {error}"))?;
    }
    Ok(())
}

/// Such a disk keeps no moment for a change of its own and no number. After it was away, a file that was
/// replaced with the old time looks like the one before.
#[cfg(unix)]
#[test]
#[ignore = "it makes a disk"]
fn a_like_file_is_noticed_after_the_disk_was_away() -> Answer {
    let moment = SystemTime::now() - Duration::from_hours(1);
    let put = |path: &Path, text: &str| {
        fs::write(path, text)?;
        let file = fs::File::options().write(true).open(path)?;
        file.set_modified(moment)
    };
    let ways = [
        "rm game/a && cp -p like/a game/a",
        "cp -p like/a game/a",
        "tar -cf like.tar -C like a && tar -xf like.tar -C game",
        "",
    ];
    for kind in Kind::COARSE {
        for way in ways {
            let case = format!("{kind:?} {way}");
            let world = World::new()?;
            let disk = make_disk(*kind, &world.path("disk.dmg"), &world.path("disk"))?;
            let (game, like) = (disk.at.join("game"), disk.at.join("like"));
            fs::create_dir_all(&game)?;
            fs::create_dir_all(&like)?;
            put(&game.join("a"), "first")?;
            put(&like.join("a"), "other")?;
            // The project stays open, because the app asks each time that it opens one on such a disk.
            let checkpoints = world.open_at(&game)?;
            let again = || disk.take_away().and_then(|()| disk.connect());
            again()?;
            checkpoints.record(asked("one"), &quiet())?;
            if way.is_empty() {
                put(&game.join("a"), "other")?;
            } else {
                run_there(&disk.at, way)?;
            }
            again()?;
            assert_eq!(fs::read(game.join("a"))?, b"other", "{case}");
            let made = checkpoints.record(asked("two"), &quiet())?.checkpoint;
            let recorded = checkpoints.file(made.id, "a".as_ref(), 99, &quiet())?;
            assert_eq!(recorded.as_deref(), Some(&b"other"[..]), "{case}");
        }
    }
    Ok(())
}

/// Runs a line as a person types it. A tool can complain that such a disk has no owners.
#[cfg(unix)]
#[expect(
    clippy::disallowed_types,
    reason = "the test waits for a small tool of the system"
)]
fn run_there(folder: &Path, line: &str) -> Answer {
    let mut shell = std::process::Command::new("sh");
    shell.arg("-c").arg(line).current_dir(folder);
    let _complained = shell.output()?;
    Ok(())
}

/// Such a disk knows no second name for a file, so the copy is a real one.
#[test]
#[ignore = "it makes a disk"]
fn checkpoints_on_such_a_disk_can_be_copied() -> Answer {
    for kind in Kind::COARSE {
        let on = on_a_disk(*kind)?;
        let world = &on.world;
        fill(&world.game(), "work of weeks")?;
        world.write("large", vec![7; 400_000])?;
        let first = world.open()?;
        let made = first.record(asked("one"), &quiet())?.checkpoint.id;
        let castle = world.path("castle");
        fs::create_dir_all(&castle)?;
        let stores = world.stores().list()?.stores;
        let store = stores.first().ok_or("no store")?;
        let copy = world.choose(&castle, Choice::ByHand(store))?;
        world.stores().delete(store, &quiet())?;
        let large = copy.file(made, "large".as_ref(), 500_000, &quiet())?;
        assert_eq!(large, Some(vec![7; 400_000]), "{kind:?}");
        assert_eq!(copy.check(&quiet())?, [], "{kind:?}");
    }
    Ok(())
}

/// The same marks everywhere, because the whole disk is a copy.
#[cfg(unix)]
#[test]
#[ignore = "it makes a disk"]
fn a_copy_of_a_whole_disk_gets_a_store_of_its_own() -> Answer {
    for kind in Kind::COARSE {
        let world = World::new()?;
        let one = make_disk(*kind, &world.path("one.dmg"), &world.path("one"))?;
        fill(&one.at.join("game"), "work of one")?;
        one.take_away()?;
        let two = one.duplicate(&world.path("two.dmg"), &world.path("two"))?;
        one.connect()?;
        fill(&two.at.join("game"), "work of two")?;
        let games = [one.at.join("game"), two.at.join("game")];
        have_their_own_stores(&world, [&games[0], &games[1]], &format!("{kind:?}"))?;
        // Alone it can be the first one, connected elsewhere, and only a person knows.
        one.take_away()?;
        two.take_away()?;
        let three = Disk::connected(*kind, two.image(), &world.path("three"))?;
        let found = world.look_for(&three.at.join("game"))?.found;
        assert!(matches!(found, Found::Choose(_)), "{kind:?}: {found:?}");
        // So it is too when the app never saw the second one, and has only one store with these marks.
        three.take_away()?;
        let world = World::new()?;
        one.connect()?;
        world.open_at(&games[0])?.record(asked("one"), &quiet())?;
        one.take_away()?;
        let four = Disk::connected(*kind, two.image(), &world.path("four"))?;
        let found = world.look_for(&four.at.join("game"))?.found;
        assert!(matches!(found, Found::Choose(_)), "{kind:?}: {found:?}");
    }
    Ok(())
}

/// Another disk stands in the place of the first one, with a file of the same name, size and time.
#[cfg(unix)]
#[test]
#[ignore = "it makes a disk"]
fn a_file_on_another_disk_inside_a_project_is_read_again() -> Answer {
    for kind in Kind::UNSURE {
        let world = World::new()?;
        let checkpoints = world.open()?;
        for (name, text) in [("one", "work of one"), ("two", "work of two")] {
            let disk = in_project(&world, name, *kind)?;
            fill(&disk.at, text)?;
            let made = checkpoints.record(asked(name), &quiet())?.checkpoint;
            let file = checkpoints.file(made.id, "disk/scene".as_ref(), 99, &quiet())?;
            assert_eq!(file.as_deref(), Some(text.as_bytes()), "{kind:?}");
        }
    }
    Ok(())
}

/// Linux takes the moment of connecting for the birth of the first folder of exFAT, and counts the others
/// anew each time.
#[cfg(unix)]
#[test]
#[ignore = "it makes a disk"]
fn the_marks_of_a_disk_without_numbers_are_not_sure() -> Answer {
    use wrensmith_project::ProjectRoot;
    use wrensmith_project::trust::Marks;
    for kind in Kind::UNSURE {
        let on = on_a_disk(*kind)?;
        let is_sure = |folder: &Path| -> Result<bool, Box<dyn std::error::Error>> {
            Ok(Marks::of(&ProjectRoot::open(folder)?).is_sure)
        };
        assert!(!is_sure(on.world.around().parent().ok_or("no disk")?)?);
        assert!(!is_sure(&on.world.game())?, "{kind:?}");
    }
    Ok(())
}

/// A backup has the number and the moment of the first project, and on another disk it is another one.
#[test]
#[ignore = "it makes disks"]
fn a_backup_on_another_disk_does_not_take_the_checkpoints() -> Answer {
    let world = World::new()?;
    let source = world.path("source");
    fs::create_dir_all(&source)?;
    fs::write(source.join("Cargo.toml"), "work")?;
    let make = |name: &str| {
        let image = world.path(name).with_extension("dmg");
        make_disk(Kind::Usual, &image, &world.path(name))
    };
    let (one, two) = (make("one")?, make("two")?);
    for disk in [&one, &two] {
        copy_whole(&source, &disk.at.join("game"))?;
    }
    let first = world.open_at(&one.at.join("game"))?;
    first.record(asked("one"), &quiet())?;
    // Both are connected, and then only the backup is.
    for is_alone in [false, true] {
        if is_alone {
            one.take_away()?;
        }
        match world.look_for(&two.at.join("game"))?.found {
            Found::Ready(checkpoints) if !is_alone => assert_eq!(checkpoints.list()?.0, []),
            // It has the name of the first one, which is gone, so it can be the one that goes on.
            Found::Choose(_) if is_alone => {}
            _ => return Err(format!("the wrong answer, alone: {is_alone}").into()),
        }
    }
    // In the place of the first one only a person knows.
    two.take_away()?;
    let _moved = Disk::connected(Kind::Usual, two.image(), &one.at)?;
    let found = world.look_for(&one.at.join("game"))?.found;
    assert!(matches!(found, Found::Choose(_)), "{found:?}");
    Ok(())
}
