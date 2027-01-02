// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs::{self, File};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use async_channel::Sender;
use gpui_kit::{AppContext as _, Entity, TestAppContext};
use tempfile::TempDir;
use wrensmith_desk::kept_scenes;
use wrensmith_link::message::{
    PathInProject, ProjectFolder, Refusal, SceneFile, SceneState, UnixMillis,
};
use wrensmith_project::trust::FolderMark;
use wrensmith_project::{Build, Folders, ProjectRoot};
use wrensmith_scene::file::Recovery;

use super::{Desks, NotSaved, OpenScenes, Opened};
use crate::tools::{self, Outside};

const LONG: Duration = Duration::from_secs(60);

/// A folder with the scenes of a game.
pub(crate) fn game(scenes: &[&str]) -> TempDir {
    let folder = tempfile::tempdir().unwrap();
    for name in scenes {
        fs::write(folder.path().join(name), "#Hut\n").unwrap();
    }
    folder
}

pub(crate) fn marked(folder: &Path) -> ProjectFolder {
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

/// Begins a save whose answer the test gives.
pub(crate) fn save(
    scenes: &Entity<OpenScenes>,
    name: &str,
    cx: &mut TestAppContext,
) -> Sender<Result<(), NotSaved>> {
    let (answer, comes) = async_channel::bounded::<Result<(), NotSaved>>(1);
    let state = SceneState::new(0);
    scenes.update(cx, |scenes, cx| {
        let saved = cx.spawn(async move |_, _| {
            let saved = comes.recv().await.unwrap_or(Err(NotSaved::TookTooLong));
            saved.map(|()| state)
        });
        scenes.follow_the_save(&path(name), saved, cx);
    });
    answer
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

/// The same program can write it again, such as Git when it goes to another branch and back.
#[gpui_kit::test]
fn a_scene_without_a_tab_goes_when_its_file_comes_back(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let folder = game(&["a.bsn"]);
    let scenes = cx.new(OpenScenes::new);
    load(&scenes, &folder, "a.bsn", cx).unwrap();
    lose(&scenes, &folder, "a.bsn", cx);
    scenes.update(cx, |scenes, cx| scenes.close(&path("a.bsn"), cx));
    let is_there = |cx: &mut TestAppContext| {
        cx.run_until_parked();
        scenes.read_with(cx, |scenes, _| scenes.get(&path("a.bsn")).is_some())
    };
    assert!(is_there(cx), "nobody else has it");
    fs::write(folder.path().join("a.bsn"), "#Hut\n").unwrap();
    let start = Instant::now();
    while is_there(cx) {
        assert!(start.elapsed() < LONG, "it stays");
        thread::sleep(Duration::from_millis(20));
    }
}

/// Waits until no desk that closed writes any more.
pub(crate) fn wait_for_the_desks(cx: &mut TestAppContext) {
    let start = Instant::now();
    let writes = |cx: &mut TestAppContext| {
        cx.run_until_parked();
        let desks = cx.update(Desks::writes);
        desks.iter().any(|writes| !writes.ends.is_closed())
    };
    while writes(cx) {
        assert!(start.elapsed() < LONG, "a desk never ends");
        thread::sleep(Duration::from_millis(5));
    }
}

/// Looks for kept edits again, and returns what the list gets.
fn kept(
    scenes: &Entity<OpenScenes>,
    folder: &TempDir,
    cx: &mut TestAppContext,
) -> Vec<PathInProject> {
    let folder = folder.path().to_owned();
    scenes.update(cx, |scenes, cx| scenes.look_for_kept(folder, cx));
    let start = Instant::now();
    let looks = |cx: &mut TestAppContext| {
        cx.run_until_parked();
        scenes.read_with(cx, |scenes, _| {
            scenes.looks.as_ref().is_some_and(|look| !look.is_ready())
        })
    };
    while looks(cx) {
        assert!(start.elapsed() < LONG, "the look never ends");
        thread::sleep(Duration::from_millis(5));
    }
    scenes.read_with(cx, |scenes, _| {
        scenes.kept().map(|kept| kept.scene.clone()).collect()
    })
}

/// The open scene has its unsaved edits in the folder for a crash too, and those are its own.
#[gpui_kit::test]
fn a_scene_that_is_open_is_never_one_of_an_earlier_time(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let around = tempfile::tempdir().unwrap();
    let folders = Folders::inside(around.path(), Build::Release);
    let outside = Outside::usual(&folders).unwrap();
    cx.update(|cx| tools::connect(&folders, outside, cx));
    let folder = game(&["a.bsn"]);
    let scenes = cx.new(OpenScenes::new);
    load(&scenes, &folder, "a.bsn", cx).unwrap();
    lose(&scenes, &folder, "a.bsn", cx);
    let root = ProjectRoot::open(folder.path()).unwrap();
    let recovery = Recovery::folder(&folders);
    let start = Instant::now();
    while kept_scenes(&recovery, &root).unwrap().is_empty() {
        assert!(start.elapsed() < LONG, "nobody keeps it");
        thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(kept(&scenes, &folder, cx), []);
    let saving = scenes.update(cx, |scenes, cx| scenes.save(&path("a.bsn"), cx));
    cx.foreground_executor().block_test(saving).unwrap();
    scenes.update(cx, |scenes, cx| scenes.close(&path("a.bsn"), cx));
    let start = Instant::now();
    while scenes.read_with(cx, |scenes, _| scenes.all_open().next().is_some()) {
        assert!(start.elapsed() < LONG, "it never closes");
        cx.run_until_parked();
    }
    scenes.read_with(cx, |scenes, _| {
        assert_eq!(scenes.kept().next(), None, "it is saved");
    });
}
