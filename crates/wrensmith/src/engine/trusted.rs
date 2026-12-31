// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The game that the person trusts, and its folder for the engine. Nothing else gives it one.

use std::io;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

use gpui_kit::{App, AppContext as _, BackgroundExecutor, FutureExt as _, Task};
use semver::Version;
use wrensmith_link::message::ProjectFolder;
use wrensmith_project::bevy::SUPPORTED;
use wrensmith_project::look::{BevyVersion, Game};
use wrensmith_project::trust::{TrustEnded, TrustedProject};

use super::Why;
use crate::tasks;

/// How long the disk may take to say whether the folder of the game is there.
const DISK: Duration = Duration::from_secs(60);

/// How long to wait before each new look at a folder that the system does not open now.
const LOOKS: [Duration; 4] = [
    Duration::from_millis(100),
    Duration::from_millis(200),
    Duration::from_millis(400),
    Duration::from_millis(800),
];

/// The game, as long as the person trusts it.
#[derive(Clone, Eq, PartialEq)]
pub(super) struct Trusted {
    pub(super) project: TrustedProject,
    /// The folder of the game, as `cargo run` has it.
    pub(super) place: PathBuf,
    pub(super) bevy: Version,
}

impl Trusted {
    /// Returns nothing when the manifest has no folder, which no look finds.
    pub(super) fn new(project: &TrustedProject, game: &Game) -> Option<Self> {
        // As `cargo run` does it, the files of a game are beside its `Cargo.toml`.
        let place = game.manifest.absolute().parent()?;
        Some(Self {
            project: project.clone(),
            place: place.to_owned(),
            bevy: match &game.bevy.version {
                BevyVersion::Exact(version) => version.clone(),
                // Without a lock file Cargo takes the newest one that fits, and the engine too.
                BevyVersion::Wanted(_) | BevyVersion::Unknown => SUPPORTED,
            },
        })
    }

    /// Returns the folder with the mark that it has now, or says why the engine cannot have it. Another folder
    /// can take its place at any moment, so ask each time.
    pub(super) fn folder(&self, cx: &App) -> Task<Result<ProjectFolder, Why>> {
        let game = self.clone();
        ask(move || look_again(|| game.mark(), thread::sleep), cx)
    }

    fn mark(&self) -> Result<ProjectFolder, Why> {
        // It knows best what is wrong with the folder, and a path says only that it does not work.
        self.project.still_holds().map_err(Why::Trust)?;
        let place = self.project.root().resolve(&self.place);
        let place = place.map_err(|error| Why::project(&error))?;
        if let Err(error) = place.about()
            && error.kind() == io::ErrorKind::NotFound
        {
            return Err(Why::project(&error));
        }
        let mark = self.project.mark_of(&place).map_err(Why::Trust)?;
        ProjectFolder::new(&self.place, mark).map_err(|error| Why::project(&error))
    }
}

/// Looks again after a pause while the system does not open the folder. It can know more in a moment, such
/// as the name of a disk that just came.
fn look_again<T>(
    mut look: impl FnMut() -> Result<T, Why>,
    mut pause: impl FnMut(Duration),
) -> Result<T, Why> {
    for wait in LOOKS {
        match look() {
            Err(Why::Trust(TrustEnded::Closed)) => pause(wait),
            seen => return seen,
        }
    }
    look()
}

/// Asks the disk on a thread of its own.
fn ask(
    look: impl FnOnce() -> Result<ProjectFolder, Why> + Send + 'static,
    cx: &App,
) -> Task<Result<ProjectFolder, Why>> {
    let folder = tasks::on_own_thread("folder", look, cx);
    let clock = cx.background_executor().clone();
    cx.background_spawn(async move { asked(folder, &clock).await })
}

/// Waits for the folder, and gives up on a disk that says nothing. The thread that asks it goes on, and
/// nobody hears of it.
async fn asked(
    folder: Task<Result<ProjectFolder, Why>>,
    clock: &BackgroundExecutor,
) -> Result<ProjectFolder, Why> {
    let folder = folder.with_timeout(DISK, clock).await;
    folder.unwrap_or(Err(Why::SilentDisk))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::sync::mpsc;

    use gpui_kit::TestAppContext;
    use tempfile::TempDir;
    use wrensmith_project::look::look_at;
    use wrensmith_project::trust::{OwnFolders, TrustFile, TrustQuestion};
    use wrensmith_project::{Build, Folders, move_folder};

    use super::*;

    /// A trusted project with its game in a subfolder.
    fn trusted(around: &TempDir) -> Trusted {
        let project = around.path().join("project");
        fs::create_dir_all(project.join("game")).unwrap();
        let (workspace, game) = (
            "[workspace]\nmembers = [\"game\"]\n",
            "[package]\nname = \"game\"\n",
        );
        fs::write(project.join("Cargo.toml"), workspace).unwrap();
        fs::write(project.join("game/Cargo.toml"), game).unwrap();
        let file = TrustFile::new(&Folders::inside(around.path(), Build::Release));
        let question = TrustQuestion::about(&look_at(&project).unwrap(), &OwnFolders::default());
        let project = file.user_trusts(&question).unwrap().project;
        let place = project.root().folder().join("game");
        Trusted {
            project,
            place,
            bevy: Version::new(0, 20, 0),
        }
    }

    fn why(game: &Trusted) -> Option<Why> {
        look_again(|| game.mark(), |_| ()).err()
    }

    fn moved(folder: &Path) -> PathBuf {
        let away = folder.with_file_name("away");
        move_folder(folder, &away).unwrap();
        away
    }

    #[test]
    fn the_reason_says_what_is_wrong_with_the_folder() {
        let around = tempfile::tempdir().unwrap();
        let game = trusted(&around);
        let folder = game.project.root().folder().to_owned();
        assert_eq!(why(&game), None);
        let away = moved(&folder);
        assert_eq!(why(&game), Some(Why::Trust(TrustEnded::Away)));
        fs::write(&folder, "a file").unwrap();
        assert_eq!(why(&game), Some(Why::Trust(TrustEnded::AnotherFolder)));
        fs::remove_file(&folder).unwrap();
        fs::create_dir_all(folder.join("game")).unwrap();
        fs::write(folder.join("Cargo.toml"), "").unwrap();
        assert_eq!(why(&game), Some(Why::Trust(TrustEnded::AnotherFolder)));
        fs::remove_dir_all(&folder).unwrap();
        move_folder(&away, &folder).unwrap();
        assert_eq!(why(&game), None, "it is the same one again");
        moved(&folder.join("game"));
        assert_eq!(why(&game), Some(Why::Project), "only the game is gone");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_that_a_moved_project_left_is_another_folder() {
        let around = tempfile::tempdir().unwrap();
        let game = trusted(&around);
        let folder = game.project.root().folder().to_owned();
        let away = moved(&folder);
        std::os::unix::fs::symlink(&away, &folder).unwrap();
        assert_eq!(why(&game), Some(Why::Trust(TrustEnded::AnotherFolder)));
    }

    #[test]
    fn a_folder_that_is_closed_for_a_moment_gets_more_looks() {
        for opens_after in [0, 1, 4, 5] {
            let (mut looks, mut pauses) = (0, Vec::new());
            let look = || {
                looks += 1;
                if looks > opens_after {
                    Ok(looks)
                } else {
                    Err(Why::Trust(TrustEnded::Closed))
                }
            };
            let seen = look_again(look, |pause| pauses.push(pause));
            let is_too_late = opens_after == 5;
            let closed = Err(Why::Trust(TrustEnded::Closed));
            let wanted = if is_too_late {
                closed
            } else {
                Ok(opens_after + 1)
            };
            assert_eq!(seen, wanted);
            assert_eq!(pauses, LOOKS[..opens_after.min(4)]);
        }
        let mut looks = 0;
        let look = || {
            looks += 1;
            Err::<(), _>(Why::Trust(TrustEnded::Away))
        };
        let seen = look_again(look, |_| panic!("nothing changes that"));
        assert_eq!(seen, Err(Why::Trust(TrustEnded::Away)));
        assert_eq!(looks, 1);
    }

    #[gpui_kit::test]
    async fn a_disk_that_never_answers_ends_the_start(cx: &mut TestAppContext) {
        let clock = cx.executor();
        let never = clock.spawn(std::future::pending());
        assert_eq!(asked(never, &clock).await.err(), Some(Why::SilentDisk));
        let refused = Task::ready(Err(Why::Trust(TrustEnded::Away)));
        let why = asked(refused, &clock).await.err();
        assert_eq!(why, Some(Why::Trust(TrustEnded::Away)));
    }

    /// The disk answers only when the test ends.
    #[gpui_kit::test]
    fn the_engine_waits_a_minute_for_a_disk(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let (ends, waits) = mpsc::channel::<()>();
        let folder = cx.update(|cx| {
            let look = move || {
                assert!(waits.recv().is_err(), "the test ends");
                Err(Why::Project)
            };
            ask(look, cx)
        });
        cx.executor().advance_clock(Duration::from_secs(59));
        cx.run_until_parked();
        assert!(!folder.is_ready());
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        let why = cx.foreground_executor().block_test(folder).err();
        assert_eq!(why, Some(Why::SilentDisk));
        drop(ends);
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn the_engine_gets_a_folder_that_was_closed_for_a_moment(cx: &mut TestAppContext) {
        use std::os::unix::fs::PermissionsExt as _;

        cx.executor().allow_parking();
        let around = tempfile::tempdir().unwrap();
        let game = trusted(&around);
        let folder = game.project.root().folder().to_owned();
        let give = |mode| fs::set_permissions(&folder, fs::Permissions::from_mode(mode)).unwrap();
        give(0o000);
        let looks = cx.update(|cx| game.folder(cx));
        thread::sleep(Duration::from_millis(200));
        give(0o755);
        let found = cx.foreground_executor().block_test(looks);
        assert_eq!(found.err(), None);
    }
}
