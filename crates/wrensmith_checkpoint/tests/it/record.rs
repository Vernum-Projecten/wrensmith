// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use wrensmith_checkpoint::{StoreError, Why, Work};

use crate::support::{Answer, World, asked, link, quiet};

const CACHE: &str = "Signature: 8a477f597d28d172789f06886806bc55\n# made by cargo\n";

#[test]
fn a_checkpoint_says_what_it_leaves_out() -> Answer {
    let world = World::new()?;
    world.write("src/main.rs", "fn main() {}")?;
    world.write("target/CACHEDIR.TAG", CACHE)?;
    world.write("target/debug/game", "large")?;
    world.write(".gitignore", "*.log\n/notes/\n")?;
    world.write("a.log", "")?;
    world.write("notes/idea.txt", "")?;
    world.write(".env", "KEY=1")?;
    world.write(".env.example", "KEY=")?;
    world.write("keys/release.keystore", "")?;
    world.write("engine/.git/HEAD", "ref: refs/heads/main\n")?;
    world.write("engine/lib.rs", "")?;
    // A submodule has a file instead of the folder.
    world.write("module/.git", "gitdir: ../.git/modules/module\n")?;
    world.write("module/lib.rs", "")?;
    world.write("bare/HEAD", "")?;
    world.write("bare/objects/a", "")?;
    world.write("bare/refs/a", "")?;
    world.write(".git/HEAD", "ref: refs/heads/main\n")?;
    world.write(".git/objects/a", "")?;
    world.write(".git/refs/a", "")?;
    world.write(".wrensmith/cache", "")?;
    let checkpoints = world.open()?;
    let expected = [
        (".env", Why::Secret),
        (".git", Why::History),
        (".wrensmith", Why::OfTheApp),
        ("a.log", Why::Ignored),
        ("bare", Why::AnotherRepository),
        ("engine", Why::AnotherRepository),
        ("keys/release.keystore", Why::Secret),
        ("module", Why::AnotherRepository),
        ("notes", Why::Ignored),
        ("target", Why::Cache),
    ];
    let before = checkpoints.would_leave_out(&quiet())?;
    let made = checkpoints.record(asked("first"), &quiet())?.checkpoint;
    let left_out = checkpoints.left_out(made.id, &quiet())?;
    assert_eq!(before, left_out);
    let found: Vec<(String, Why)> = left_out
        .iter()
        .map(|one| (one.path.to_string().replace('\\', "/"), one.why))
        .collect();
    let expected = expected.map(|(path, why)| (path.to_owned(), why));
    assert_eq!(found, expected);
    assert_eq!((made.files, made.left_out), (3, 10));
    Ok(())
}

#[cfg(unix)]
#[test]
fn what_cannot_be_read_is_told_and_the_rest_is_recorded() -> Answer {
    use std::os::unix::fs::PermissionsExt as _;
    use std::os::unix::net::UnixListener;
    let world = World::new()?;
    world.write("closed", "secret")?;
    world.write("open", "text")?;
    // A path of a socket has to be short, so it gets its name from inside.
    let short = tempfile::Builder::new().tempdir_in("/tmp")?;
    let _socket = UnixListener::bind(short.path().join("s"))?;
    fs::rename(short.path().join("s"), world.game().join("socket"))?;
    fs::set_permissions(
        world.game().join("closed"),
        fs::Permissions::from_mode(0o000),
    )?;
    if fs::read(world.game().join("closed")).is_ok() {
        // The administrator reads everything.
        return Ok(());
    }
    let checkpoints = world.open()?;
    let made = checkpoints.record(asked("first"), &quiet())?.checkpoint;
    let left_out = checkpoints.left_out(made.id, &quiet())?;
    let found: Vec<_> = left_out
        .iter()
        .map(|one| (one.path.to_string(), one.why))
        .collect();
    let expected = [
        ("closed".to_owned(), Why::Unreadable),
        ("socket".to_owned(), Why::NotAFile),
    ];
    assert_eq!(found, expected);
    // It was there and nobody knows how, so going back must not take it for a new file.
    fs::set_permissions(
        world.game().join("closed"),
        fs::Permissions::from_mode(0o600),
    )?;
    let restored = world.restore(made.id)?;
    assert!(restored.removed.is_empty(), "{restored:?}");
    assert_eq!(fs::read(world.game().join("closed"))?, b"secret");
    Ok(())
}

#[test]
fn the_changes_since_a_checkpoint_are_shown() -> Answer {
    let world = World::new()?;
    for name in ["same", "changed", "gone", "old name", "empty"] {
        world.write(name, if name == "empty" { "" } else { name })?;
    }
    let checkpoints = world.open()?;
    let made = checkpoints.record(asked("first"), &quiet())?.checkpoint;
    assert!(checkpoints.changes_since(made.id, &quiet())?.is_empty());
    let game = world.game();
    // The same size, so only a look at more than that notices it.
    world.write("changed", "CHANGED")?;
    world.write("added", "added")?;
    fs::remove_file(game.join("gone"))?;
    fs::rename(game.join("old name"), game.join("new name"))?;
    let changes = checkpoints.changes_since(made.id, &quiet())?;
    let shown = |paths: &[wrensmith_project::Foreign<std::path::PathBuf>]| {
        paths.iter().map(ToString::to_string).collect::<Vec<_>>()
    };
    assert_eq!(shown(&changes.added), ["added"]);
    assert_eq!(shown(&changes.changed), ["changed"]);
    assert_eq!(shown(&changes.gone), ["gone"]);
    let (old, new) = changes.moved.first().ok_or("nothing moved")?;
    assert_eq!(
        (old.to_string(), new.to_string()),
        ("old name".into(), "new name".into())
    );
    // Both sides can be shown.
    let file = |name: &str, limit| checkpoints.file(made.id, name.as_ref(), limit, &quiet());
    assert_eq!(file("changed", 100)?.as_deref(), Some(&b"changed"[..]));
    assert_eq!(file("changed", 3)?.as_deref(), Some(&b"cha"[..]));
    assert_eq!(file("added", 100)?, None);
    // Looking keeps nothing.
    assert_eq!(checkpoints.list()?.0.len(), 1);
    Ok(())
}

#[test]
fn stopping_leaves_no_checkpoint() -> Answer {
    let world = World::new()?;
    for number in 0..200 {
        world.write(&format!("{number}"), format!("{number}"))?;
    }
    world.write("large", vec![1; 1024 * 1024])?;
    let checkpoints = world.open()?;
    for most in [0, 50, 250, 300] {
        let asked_for = AtomicU64::new(0);
        let goes_on = || asked_for.fetch_add(1, Ordering::Relaxed) < most;
        let stopped = checkpoints.record(asked("stopped"), &Work::new(&|_| {}, &goes_on));
        assert!(
            matches!(stopped, Err(StoreError::Stopped)),
            "{most}: {stopped:?}"
        );
        assert_eq!(checkpoints.list()?.0, []);
    }
    let made = checkpoints.record(asked("whole"), &quiet())?.checkpoint;
    assert_eq!(made.files, 201);
    Ok(())
}

#[test]
fn a_content_is_kept_once() -> Answer {
    let world = World::new()?;
    let large = vec![7; 1024 * 1024];
    world.write("one", &large)?;
    world.write("two", &large)?;
    let checkpoints = world.open()?;
    checkpoints.record(asked("first"), &quiet())?;
    let first = checkpoints.bytes()?;
    assert!(first < 1_100_000, "{first}");
    fs::rename(world.game().join("two"), world.game().join("three"))?;
    checkpoints.record(asked("second"), &quiet())?;
    let second = checkpoints.bytes()?;
    assert!(second - first < 10_000, "{second}");
    Ok(())
}

/// The contents of the app itself can lie in a project that is somebody's whole home folder.
#[test]
fn a_checkpoint_does_not_record_the_checkpoints() -> Answer {
    let world = World::new()?;
    world.write("a", "a")?;
    let checkpoints = world.open_at(world.around())?;
    let made = checkpoints.record(asked("first"), &quiet())?.checkpoint;
    let left_out = checkpoints.left_out(made.id, &quiet())?;
    assert!(
        left_out.iter().any(|one| one.why == Why::OfTheApp),
        "{left_out:?}"
    );
    assert!(made.files <= 3, "{made:?}");
    Ok(())
}

#[test]
fn a_link_out_of_the_project_is_recorded_and_not_followed() -> Answer {
    let world = World::new()?;
    fs::create_dir_all(world.path("elsewhere"))?;
    fs::write(world.path("elsewhere/private"), "private")?;
    link(&world.path("elsewhere"), &world.game().join("link"))?;
    let made = world.record()?;
    assert_eq!((made.files, made.bytes), (1, 0));
    fs::remove_file(world.game().join("link"))
        .or_else(|_| fs::remove_dir(world.game().join("link")))?;
    world.restore(made.id)?;
    assert_eq!(
        world.game().join("link").read_link()?,
        world.path("elsewhere")
    );
    // Something in a folder that is a link now is not removed or written through it.
    world.write("folder/private", "ours")?;
    let made = world.record()?;
    fs::remove_dir_all(world.game().join("folder"))?;
    link(&world.path("elsewhere"), &world.game().join("folder"))?;
    world.restore(made.id)?;
    assert_eq!(fs::read(world.path("elsewhere/private"))?, b"private");
    assert_eq!(fs::read(world.game().join("folder/private"))?, b"ours");
    Ok(())
}

/// Git and archives make many files in one moment. On Windows the number of a file is then the only thing
/// that tells two of the same size apart.
#[test]
fn a_file_that_takes_the_name_of_a_like_one_is_noticed() -> Answer {
    notices_a_like_file(&World::new()?)
}

pub(crate) fn notices_a_like_file(world: &World) -> Answer {
    world.write(".gitignore", "/ignored/\n")?;
    let moment = SystemTime::now() - Duration::from_hours(1);
    let times = fs::FileTimes::new().set_modified(moment);
    #[cfg(windows)]
    let times = std::os::windows::fs::FileTimesExt::set_created(times, moment);
    let places = ["a", "beside", "ignored/one"].map(|name| world.game().join(name));
    for (path, text) in places.iter().zip(["first", "other", "third"]) {
        fs::create_dir_all(path.parent().ok_or("no folder")?)?;
        fs::write(path, text)?;
        fs::File::options()
            .write(true)
            .open(path)?
            .set_times(times)?;
    }
    let checkpoints = world.open()?;
    checkpoints.record(asked("one"), &quiet())?;
    let [at, beside, ignored] = &places;
    for (from, text) in [(beside, "other"), (ignored, "third")] {
        fs::rename(from, at)?;
        let made = checkpoints.record(asked(text), &quiet())?.checkpoint.id;
        let recorded = checkpoints.file(made, "a".as_ref(), 99, &quiet())?;
        assert_eq!(recorded.as_deref(), Some(text.as_bytes()));
    }
    Ok(())
}
