// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs::{self, File};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use gpui_kit::{AppContext as _, Entity, TestAppContext};
use tempfile::TempDir;
use wrensmith_link::message::{
    PathInProject, ProjectFolder, Refusal, SceneFile, SceneState, UnixMillis,
};
use wrensmith_project::ProjectRoot;
use wrensmith_project::trust::FolderMark;

use super::{OpenScenes, Opened};

const LONG: Duration = Duration::from_secs(60);

/// A folder with the scenes of a game.
pub(crate) fn game(scenes: &[&str]) -> TempDir {
    let folder = tempfile::tempdir().unwrap();
    for name in scenes {
        fs::write(folder.path().join(name), "#Hut\n").unwrap();
    }
    folder
}

fn marked(folder: &Path) -> ProjectFolder {
    let root = ProjectRoot::open(folder).unwrap();
    let mark = FolderMark::of(root.folder(), false).unwrap();
    ProjectFolder::new(root.folder(), mark).unwrap()
}

pub(crate) fn path(name: &str) -> PathInProject {
    PathInProject::try_from(name.to_owned()).unwrap()
}

/// Opens a scene, and returns how it stands when it is open.
pub(crate) fn load(
    scenes: &Entity<OpenScenes>,
    folder: &TempDir,
    name: &str,
    cx: &mut TestAppContext,
) -> Option<SceneState> {
    let folder = marked(folder.path());
    scenes.update(cx, |scenes, cx| scenes.load(folder, &path(name), cx));
    let start = Instant::now();
    loop {
        cx.run_until_parked();
        let found = scenes.read_with(cx, |scenes, _| match scenes.get(&path(name)) {
            None | Some(Opened::Opens) => None,
            Some(Opened::IsOpen(state)) => Some(Some(*state)),
            Some(_) => Some(None),
        });
        if let Some(found) = found {
            return found;
        }
        assert!(start.elapsed() < LONG, "{name} never opens");
        thread::sleep(Duration::from_millis(5));
    }
}

/// Takes the file of an open scene away, and waits until the app knows it.
pub(crate) fn lose(
    scenes: &Entity<OpenScenes>,
    folder: &TempDir,
    name: &str,
    cx: &mut TestAppContext,
) {
    fs::remove_file(folder.path().join(name)).unwrap();
    let start = Instant::now();
    let is_gone = |cx: &mut TestAppContext| {
        cx.run_until_parked();
        scenes.read_with(cx, |scenes, _| match scenes.get(&path(name)) {
            Some(Opened::IsOpen(state)) => state.file == SceneFile::Gone,
            _ => false,
        })
    };
    while !is_gone(cx) {
        assert!(start.elapsed() < LONG, "nobody notices it");
        thread::sleep(Duration::from_millis(20));
    }
}

#[gpui_kit::test]
fn an_open_scene_says_when_it_was_saved_before(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let folder = game(&["a.bsn"]);
    let before = SystemTime::now() - Duration::from_hours(48);
    let file = File::options()
        .write(true)
        .open(folder.path().join("a.bsn"));
    file.unwrap().set_modified(before).unwrap();
    let scenes = cx.new(OpenScenes::new);
    let state = load(&scenes, &folder, "a.bsn", cx).unwrap();
    assert!(!state.is_unsaved);
    let found = fs::metadata(folder.path().join("a.bsn")).unwrap();
    assert!(state.saved_at.is_some());
    assert_eq!(state.saved_at, UnixMillis::of(found.modified().unwrap()));
}

#[gpui_kit::test]
fn a_scene_of_another_folder_takes_nothing_of_the_old_one(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (old, new) = (game(&["a.bsn", "b.bsn"]), game(&["a.bsn"]));
    let scenes = cx.new(OpenScenes::new);
    for name in ["a.bsn", "b.bsn"] {
        assert!(load(&scenes, &old, name, cx).is_some());
    }
    assert!(load(&scenes, &new, "a.bsn", cx).is_some());
    scenes.read_with(cx, |scenes, _| {
        assert!(scenes.get(&path("b.bsn")).is_none());
    });
    assert!(load(&scenes, &new, "b.bsn", cx).is_none());
    scenes.read_with(cx, |scenes, _| {
        let why = scenes.get(&path("b.bsn"));
        assert!(
            matches!(why, Some(Opened::Refused(Refusal::SceneNotFound))),
            "{why:?}"
        );
    });
}

/// The app has the last copy then, whether anybody edited it or not.
#[gpui_kit::test]
fn a_scene_whose_file_is_gone_stays_and_can_be_saved_again(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let folder = game(&["a.bsn"]);
    let file = folder.path().join("a.bsn");
    let scenes = cx.new(OpenScenes::new);
    load(&scenes, &folder, "a.bsn", cx).unwrap();
    lose(&scenes, &folder, "a.bsn", cx);
    scenes.update(cx, |scenes, cx| scenes.close(&path("a.bsn"), cx));
    let again = load(&scenes, &folder, "a.bsn", cx).unwrap();
    assert!(
        again.is_unsaved && again.file == SceneFile::Gone,
        "{again:?}"
    );
    let saving = scenes.update(cx, |scenes, cx| scenes.save(&path("a.bsn"), cx));
    let saved = cx.foreground_executor().block_test(saving).unwrap();
    assert!(!saved.is_unsaved && saved.saved_at.is_some(), "{saved:?}");
    assert_eq!(fs::read_to_string(&file).unwrap(), "#Hut\n");
}
