// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs::{self, File};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use async_channel::Sender;
use futures_lite::future::block_on;
use gpui_kit::{AppContext as _, Entity, TestAppContext};
use tempfile::TempDir;
use wrensmith_desk::kept_scenes;
use wrensmith_link::message::{
    EditScene, PathInProject, ProjectFolder, Refusal, SceneAuthor, SceneCommand, SceneEdit,
    SceneFile, SceneState, ThingHolder, ThingPlace, UnixMillis,
};
use wrensmith_project::trust::FolderMark;
use wrensmith_project::{Build, Folders, ProjectRoot};
use wrensmith_scene::file::Recovery;

use super::{Desks, NotSaved, OpenScenes, Opened, write_the_rest};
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

/// Returns the project as an agent has it.
pub(crate) fn agent(scenes: &Entity<OpenScenes>, cx: &TestAppContext) -> wrensmith_desk::Project {
    scenes.read_with(cx, |scenes, _| {
        let held = scenes.held.as_ref().unwrap();
        held.project.as_ref().unwrap().for_agent()
    })
}

/// Does something in a scene that nobody saves.
pub(crate) fn work(scenes: &Entity<OpenScenes>, scene: &str, cx: &TestAppContext) {
    let edit = EditScene {
        scene: path(scene),
        command: SceneCommand {
            name: None,
            author: SceneAuthor::Person,
            edits: vec![SceneEdit::Add {
                place: ThingPlace::LastIn(ThingHolder::Top),
                things: "#New".into(),
            }],
            gesture: None,
        },
    };
    let edited = scenes.read_with(cx, |scenes, _| scenes.ask(edit)).unwrap();
    edited.wait().unwrap();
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

/// The session of the system ends without a question. The next start names the scene then.
#[gpui_kit::test]
fn a_change_that_waits_for_its_file_at_the_end_is_named(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let folder = game(&["a.bsn", "b.bsn"]);
    let scenes = cx.new(OpenScenes::new);
    for name in ["a.bsn", "b.bsn"] {
        load(&scenes, &folder, name, cx).unwrap();
    }
    let until = scenes.update(cx, |scenes, _| {
        drop(scenes.comes_later(path("b.bsn"), "It came.".into()));
        scenes.comes_later(path("a.bsn"), "It waits.".into())
    });
    let rest = cx.update(super::write_the_rest);
    cx.foreground_executor().block_test(rest.done());
    let lost = rest.lost();
    assert_eq!(lost.len(), 1, "{lost:?}");
    assert!(lost[0].file.ends_with("a.bsn") && lost[0].is_sure);
    drop(until);
}

/// An edit can come while the desk still says how the scene stood before. Nobody may read then that everything is saved.
#[gpui_kit::test]
fn an_old_answer_hides_no_newer_edit(cx: &mut TestAppContext) {
    let scenes = cx.new(OpenScenes::new);
    scenes.update(cx, |scenes, _| {
        let mut edited = SceneState::new(2);
        edited.is_unsaved = true;
        for state in [SceneState::new(0), edited, SceneState::new(1)] {
            scenes.stands(&path("a.bsn"), state);
        }
        assert_eq!(scenes.unsaved_now().count(), 1);
        // A save changes nothing in the scene, so its number stays.
        scenes.stands(&path("a.bsn"), SceneState::new(2));
        assert_eq!(scenes.unsaved_now().count(), 0);
    });
}

/// The numbers of a scene begin again when it opens again.
#[gpui_kit::test]
fn a_scene_that_opens_again_shows_how_it_stands(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let folder = game(&["a.bsn"]);
    let scenes = cx.new(OpenScenes::new);
    load(&scenes, &folder, "a.bsn", cx).unwrap();
    scenes.update(cx, |scenes, _| {
        scenes.stands(&path("a.bsn"), SceneState::new(9));
    });
    scenes.update(cx, |scenes, cx| scenes.close(&path("a.bsn"), cx));
    let again = load(&scenes, &folder, "a.bsn", cx).unwrap();
    assert!(again.revision < 9, "{again:?}");
}

/// A failure in one scene holds no other one.
#[gpui_kit::test]
fn a_change_that_failed_is_told_for_its_own_scene(cx: &mut TestAppContext) {
    let scenes = cx.new(OpenScenes::new);
    scenes.update(cx, |scenes, _| {
        for _ in 0..2 {
            scenes.did_not_take(path("a.bsn"), "It failed.".into());
        }
        let about = |scenes: &mut OpenScenes, name| {
            let name = path(name);
            scenes.take_not_taken(|scene| *scene == name)
        };
        assert_eq!(about(scenes, "b.bsn").len(), 0);
        assert_eq!(about(scenes, "a.bsn"), ["It failed."]);
    });
}

/// The disk of the app took nothing, and the person saved a copy. The next start must not call that work lost.
#[gpui_kit::test]
fn work_with_a_copy_is_not_lost(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let folder = game(&["a.bsn"]);
    let scenes = cx.update(|cx| cx.new(OpenScenes::new));
    load(&scenes, &folder, "a.bsn", cx).unwrap();
    work(&scenes, "a.bsn", cx);
    let left = scenes.update(cx, OpenScenes::let_go).unwrap();
    assert_eq!(block_on(left.copies()).len(), 1);
    assert_eq!(block_on(left.not_kept()), Some(vec![path("a.bsn")]));
    let lost = |cx: &mut TestAppContext| cx.update(|cx| write_the_rest(cx).lost().len());
    assert_eq!(lost(cx), 1);
    left.is_settled(path("a.bsn"));
    assert_eq!(lost(cx), 0);
}
