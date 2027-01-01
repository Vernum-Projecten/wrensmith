// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The start and the end of the app with real files in a temporary folder.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use gpui_kit::test::{TestQueryExt, TestWindowExt};
use gpui_kit::{AnyWindowHandle, App, AppContext, Role, TestAppContext};
use wrensmith_desk::kept_scenes;
use wrensmith_desktop::start::{self, Request, Start, Wish};
use wrensmith_project::layout::LayoutOwner;
use wrensmith_project::{Build, Folders, ProjectRoot};
use wrensmith_scene::file::Recovery;

use super::end::{fail, quit};
use super::{AlreadyOpen, Beginning, begin, begin_when};
use crate::MainWindow;
use crate::messages::Topic;
use crate::messages::tests::{click, open_topics, words_of};
use crate::panels;
use crate::scenes::open::OpenScenes;
use crate::scenes::open::tests::{game, load, lose, path, wait_for_the_desks};
use crate::tools::{self, Outside};

/// How long a test waits for another thread.
const LIMIT: Duration = Duration::from_secs(20);

pub(crate) fn folders(around: &Path) -> Folders {
    Folders::inside(around, Build::Release)
}

/// Starts the app as `run` does, with its files in a folder of the test.
pub(crate) fn start_app(around: &Path, cx: &mut TestAppContext) -> AnyWindowHandle {
    start_with(around, &[], |_| {}, cx)
}

/// Starts it after `prepare`, which can add what a later feature brings.
pub(crate) fn start_app_with(
    around: &Path,
    prepare: impl FnOnce(&mut App),
    cx: &mut TestAppContext,
) -> AnyWindowHandle {
    start_with(around, &[], prepare, cx)
}

/// Starts it with its window in front, as it is for a person. Only that window tells the menus
/// what it can do.
pub(crate) fn start_in_front(
    around: &Path,
    prepare: impl FnOnce(&mut App),
    cx: &mut TestAppContext,
) -> AnyWindowHandle {
    let window = start_with(around, &[], prepare, cx);
    cx.update_window(window, |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();
    window
}

fn start_with(
    around: &Path,
    arguments: &[&str],
    prepare: impl FnOnce(&mut App),
    cx: &mut TestAppContext,
) -> AnyWindowHandle {
    // A second start and the log work on threads of their own.
    cx.executor().allow_parking();
    // GPUI draws by chance how many steps the end of the app waits, and a few are too short for a save.
    cx.executor().set_block_on_ticks(1000..=1000);
    let arguments = arguments.iter().map(OsString::from);
    let Beginning::First(begun) = begin(Some(&folders(around)), arguments) else {
        panic!("another app has this folder");
    };
    cx.update(crate::start);
    cx.update(prepare);
    if cx.read(|cx| panels::kinds(cx).is_empty()) {
        // In one step, as `run` does, so that what waits for a window finds this one on its way.
        cx.update(|cx| {
            begun.connect(cx);
            MainWindow::open(cx).detach();
        });
        cx.run_until_parked();
    } else {
        cx.update(|cx| begun.connect(cx));
        open_window(&project(around), cx);
    }
    cx.windows()[0]
}

/// The folder of the project that has the panels.
pub(crate) fn project(around: &Path) -> PathBuf {
    around.join("my-game")
}

/// Opens the start screen. With panels, which belong to a project, it opens this project.
pub(crate) fn open_window(project: &Path, cx: &mut TestAppContext) {
    if cx.read(|cx| panels::kinds(cx).is_empty()) {
        cx.update(MainWindow::open).detach();
    } else {
        std::fs::create_dir_all(project).unwrap();
        let owner = LayoutOwner::Project(ProjectRoot::open(project).unwrap());
        cx.update(|cx| MainWindow::open_for(owner, cx)).detach();
    }
    cx.run_until_parked();
}

/// Returns the title of the question that a window asks.
fn asks_about(window: AnyWindowHandle, cx: &mut TestAppContext) -> String {
    let end = Instant::now() + LIMIT;
    loop {
        cx.run_until_parked();
        let title = cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            let dialogs = window.find_all_by_role(Role::Dialog);
            Some(dialogs.first()?.label()?.to_owned())
        });
        if let Some(title) = title.unwrap() {
            return title;
        }
        assert!(Instant::now() < end, "it asks nothing");
        thread::yield_now();
    }
}

fn markers(around: &Path) -> usize {
    std::fs::read_dir(around.join("data/runs")).unwrap().count()
}

/// Three starts of a slow app are one app that opens, and not two that showed no window.
#[test]
fn only_the_first_start_is_counted() {
    let around = tempfile::tempdir().unwrap();
    let folders = folders(around.path());
    let mut counted = 0;
    let mut start = || {
        begin_when(Some(&folders), [], || {
            counted += 1;
            true
        })
    };
    let first = start();
    assert!(matches!(first, Beginning::First(_)));
    // Nothing takes over here, because the interface of the first one does not run.
    assert!(matches!(start(), Beginning::AlreadyOpen(_)));
    assert_eq!(counted, 1);
    drop(first);
    // Who looks for another version leaves the place to the next start.
    let not_wanted = begin_when(Some(&folders), [], || false);
    assert!(matches!(not_wanted, Beginning::NotWanted));
    let next = begin(Some(&folders), []);
    assert!(matches!(next, Beginning::First(_)));
}

/// At the end of a session there is no time to install a new version.
#[cfg(unix)]
#[gpui_kit::test]
fn a_signal_of_the_system_is_not_a_person(cx: &mut TestAppContext) {
    let by_a_person = |cx: &mut TestAppContext| {
        cx.read(|cx| matches!(cx.try_global(), Some(super::end::Quitting::Person)))
    };
    cx.update(super::end::quit_for_the_system);
    assert!(!by_a_person(cx));
    cx.update(super::quit);
    assert!(by_a_person(cx));
}

#[gpui_kit::test]
fn an_orderly_end_leaves_no_trace_of_a_crash(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    start_app(around.path(), cx);
    assert_eq!(markers(around.path()), 1);
    cx.quit();
    assert_eq!(markers(around.path()), 0);
    // The place is free again, although this process still runs.
    let Beginning::First(_) = begin(Some(&folders(around.path())), []) else {
        panic!("the first app still has its place");
    };
}

#[gpui_kit::test]
fn a_later_start_brings_the_window_forward_and_opens_its_project(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    start_app(around.path(), cx);
    assert_eq!(cx.update(|cx| cx.active_window()), None);
    start_again_with(&around.path().join("my game"), around.path(), cx);
    assert_eq!(cx.update(|cx| cx.active_window()), Some(cx.windows()[0]));
    // Nothing is in that folder, and the person hears it in the window that came forward.
    assert_eq!(
        asks_about(cx.windows()[0], cx),
        "“my game” cannot be opened"
    );
}

/// Starts the app a second time with a folder, and waits until the first one took it.
fn start_again_with(folder: &Path, around: &Path, cx: &mut TestAppContext) {
    hand_over(&Request::open([folder.to_owned()]).unwrap(), around, cx);
}

fn hand_over(request: &Request, around: &Path, cx: &mut TestAppContext) {
    let (folders, request) = (folders(around), request.clone());
    let second =
        thread::spawn(move || start::start(&folders, &request, LIMIT, |_| {}, |_| {}).unwrap());
    let end = Instant::now() + LIMIT;
    while !second.is_finished() && Instant::now() < end {
        cx.run_until_parked();
        thread::yield_now();
    }
    let second = second.join().unwrap();
    assert!(matches!(second, Start::HandedOver { .. }), "{second:?}");
}

/// A second folder never takes the place of the dialog that a person has to answer.
#[gpui_kit::test]
fn a_later_start_waits_behind_an_open_dialog(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start_app(around.path(), cx);
    start_again_with(&around.path().join("one"), around.path(), cx);
    assert_eq!(asks_about(window, cx), "“one” cannot be opened");
    cx.update(|cx| cx.dispatch_action(&crate::EditorSettings));
    cx.run_until_parked();
    let settings = cx.windows()[1];
    cx.update_window(settings, |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();
    assert_eq!(cx.update(|cx| cx.active_window()), Some(settings));

    start_again_with(&around.path().join("two"), around.path(), cx);
    assert_eq!(cx.update(|cx| cx.active_window()), Some(window));
    assert_eq!(asks_about(window, cx), "“one” cannot be opened");
    let on_cancel = cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.find("cancel").focused()
    });
    // The keyboard is on the button that changes nothing.
    assert_eq!(on_cancel.unwrap(), Some(true));

    click("cancel", window, cx);
    let end = Instant::now() + LIMIT;
    while asks_about(window, cx) != "“two” cannot be opened" {
        assert!(Instant::now() < end, "the second folder got lost");
    }
}

/// The list in the taskbar starts the app once more, and the app that runs does what it says.
#[gpui_kit::test]
fn a_start_from_the_jump_list_begins_in_the_open_window(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start_app(around.path(), cx);
    hand_over(&asked(&["--dock-action", "0"]), around.path(), cx);
    assert_eq!(cx.update(|cx| cx.active_window()), Some(window));
    assert_eq!(cx.windows(), [window]);
    assert!(is_naming_a_project(window, cx));
    hand_over(&asked(&["--dock-action", "1"]), around.path(), cx);
    assert!(cx.did_prompt_for_paths());
}

/// The list is also there while no app runs.
#[gpui_kit::test]
fn a_first_start_can_begin_with_a_new_project(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start_with(around.path(), &["--dock-action", "0"], |_| {}, cx);
    cx.run_until_parked();
    assert_eq!(cx.windows(), [window]);
    assert!(is_naming_a_project(window, cx));
}

#[gpui_kit::test]
fn a_first_start_asks_for_a_folder_when_its_window_is_there(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start_with(around.path(), &["--dock-action", "1"], |_| {}, cx);
    cx.run_until_parked();
    assert_eq!(cx.windows(), [window]);
    assert!(cx.did_prompt_for_paths());
}

/// An item of a later version, and words that are none of ours.
#[test]
fn a_start_knows_what_it_was_asked_to_begin_with() {
    for (arguments, wish) in [
        (&["--dock-action", "0"][..], Some(Wish::NewProject)),
        (&["--dock-action", "1"], Some(Wish::OpenProject)),
        (&["--dock-action", "9"], Some(Wish::Unknown)),
        (&["--dock-action", "-1"], Some(Wish::Unknown)),
        (&["--dock-action", "x"], Some(Wish::Unknown)),
        (&["--dock-action"], Some(Wish::Unknown)),
        (&["--dock-action", "0", "game"], Some(Wish::Unknown)),
    ] {
        let request = asked(arguments);
        assert_eq!(request.wish(), wish, "{arguments:?}");
        assert_eq!(request.paths().count(), 0, "{arguments:?}");
    }
    for paths in [&["0"][..], &["game", "--dock-action"]] {
        let request = asked(paths);
        assert_eq!(
            (request.wish(), request.paths().count()),
            (None, paths.len())
        );
    }
}

/// The question keeps the keyboard, and the page behind it gets it after the answer.
#[gpui_kit::test]
fn a_start_from_the_jump_list_leaves_an_open_question(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start_app(around.path(), cx);
    start_again_with(&around.path().join("one"), around.path(), cx);
    assert_eq!(asks_about(window, cx), "“one” cannot be opened");
    hand_over(&asked(&["--dock-action", "0"]), around.path(), cx);
    assert_eq!(asks_about(window, cx), "“one” cannot be opened");
    assert!(has_keyboard("cancel", window, cx));
    click("cancel", window, cx);
    cx.run_until_parked();
    assert!(is_naming_a_project(window, cx));
}

fn asked(arguments: &[&str]) -> Request {
    super::asked::request(arguments.iter().map(PathBuf::from))
}

/// Whether the keyboard is in the first field of the page for a new project.
fn is_naming_a_project(window: AnyWindowHandle, cx: &mut TestAppContext) -> bool {
    let has_it = cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.render_frame(cx);
        let fields = window.find_all_by_role(Role::TextInput);
        fields
            .first()
            .is_some_and(|field| field.label() == Some("Name") && field.focused() == Some(true))
    });
    has_it.unwrap()
}

fn has_keyboard(id: &'static str, window: AnyWindowHandle, cx: &mut TestAppContext) -> bool {
    let has_it = cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.find(id).focused()
    });
    has_it.unwrap() == Some(true)
}

/// GPUI ends the app a moment after it is asked to. The person who starts it then gets a new one.
#[gpui_kit::test]
fn a_start_between_quit_and_the_end_becomes_the_first(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    start_app(around.path(), cx);
    cx.update(quit);
    let second = {
        let folders = folders(around.path());
        thread::spawn(move || {
            let request = Request::default();
            start::start(&folders, &request, LIMIT, |_| {}, |_| {}).unwrap()
        })
    };
    // The interface still works all this time.
    let end = Instant::now() + Duration::from_millis(500);
    while !second.is_finished() && Instant::now() < end {
        cx.run_until_parked();
        thread::yield_now();
    }
    cx.quit();
    let second = second.join().unwrap();
    assert!(matches!(second, Start::First(_)), "{second:?}");
}

/// GPUI ends the app itself for most panics, and a thread of our own only ends itself.
#[gpui_kit::test]
fn a_part_that_stopped_is_told_at_once_or_at_the_next_start(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    for closes in [false, true] {
        let mut cx = cx.new_app();
        cx.executor().allow_parking();
        let Beginning::First(begun) = begin(Some(&folders(around.path())), []) else {
            panic!("another app has this folder");
        };
        let panics = begun.panics.clone();
        cx.update(crate::start);
        cx.update(|cx| begun.connect(cx));
        cx.update(MainWindow::open).detach();
        cx.run_until_parked();
        let window = cx.windows()[0];
        thread::spawn(move || panics.note(Some(Path::new("report.txt"))))
            .join()
            .unwrap();
        assert_eq!(
            words_of(window, &mut cx),
            [
                "A part of Wrensmith stopped working",
                "Save your work, and start Wrensmith again.",
                "A report was saved on this computer. Nothing was sent."
            ]
        );
        if closes {
            click("close-message", window, &mut cx);
            // The one that the first round left.
            click("close-message", window, &mut cx);
        }
        cx.quit();
        assert_eq!(markers(around.path()), usize::from(!closes));
    }
}

/// A thread of ours can still stop while the app goes.
#[gpui_kit::test]
fn nothing_is_told_after_the_app_is_gone(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let first = cx.new_app();
    let Beginning::First(begun) = begin(Some(&folders(around.path())), []) else {
        panic!("another app has this folder");
    };
    first.executor().allow_parking();
    let panics = begun.panics.clone();
    first.update(crate::start);
    first.update(|cx| begun.connect(cx));
    first.run_until_parked();
    first.quit();
    drop(first);
    panics.note(None);
    // The apps of one test share what runs their tasks.
    cx.run_until_parked();
}

#[gpui_kit::test]
fn a_start_that_failed_is_told_at_the_next_start(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    start_app(around.path(), cx);
    // No line went to the log of this test, so the message may not name one.
    assert!(!cx.update(fail));
    // Someone can still quit while the message box is open.
    cx.quit();
    assert_eq!(markers(around.path()), 1);
    let mut next = cx.new_app();
    let window = start_app(around.path(), &mut next);
    assert_eq!(
        words_of(window, &mut next)[0],
        "Wrensmith stopped unexpectedly"
    );
}

/// An interface that hangs does not take the request, so the second start can say so.
#[gpui_kit::test]
fn a_start_is_only_taken_on_the_interface_thread(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    start_app(around.path(), cx);
    let limit = Duration::from_millis(300);
    let request = Request::default();
    let second = start::start(&folders(around.path()), &request, limit, |_| {}, |_| {}).unwrap();
    assert!(matches!(second, Start::NoAnswer { .. }), "{second:?}");
}

#[gpui_kit::test]
fn the_first_start_opens_its_project_too(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let project = around.path().join("game");
    start_with(around.path(), &[project.to_str().unwrap()], |_| {}, cx);
    assert_eq!(asks_about(cx.windows()[0], cx), "“game” cannot be opened");
}

/// macOS hands a folder to the app that runs, and also to one that still starts.
#[gpui_kit::test]
fn a_folder_that_macos_hands_over_is_opened(cx: &mut TestAppContext) {
    for is_early in [true, false] {
        let mut cx = cx.new_app();
        let around = tempfile::tempdir().unwrap();
        cx.executor().allow_parking();
        let Beginning::First(begun) = begin(Some(&folders(around.path())), []) else {
            panic!("another app has this folder");
        };
        let hand = begun.hand.clone();
        let game = url::Url::from_file_path(around.path().join("my game")).unwrap();
        let urls = vec!["https://example.org/".to_owned(), game.to_string()];
        if is_early {
            hand.try_send(urls.clone()).unwrap();
        }
        cx.update(crate::start);
        cx.update(|cx| begun.connect(cx));
        cx.update(MainWindow::open).detach();
        cx.run_until_parked();
        let window = cx.windows()[0];
        if !is_early {
            hand.try_send(urls).unwrap();
            cx.run_until_parked();
            assert_eq!(cx.update(|cx| cx.active_window()), Some(window));
        }
        assert_eq!(asks_about(window, &mut cx), "“my game” cannot be opened");
        cx.quit();
    }
}

/// The end can wait seconds for the last work, and a project that opens then would be lost.
#[gpui_kit::test]
fn a_folder_that_macos_hands_over_at_the_end_opens_nothing(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    cx.executor().allow_parking();
    let Beginning::First(begun) = begin(Some(&folders(around.path())), []) else {
        panic!("another app has this folder");
    };
    let hand = begun.hand.clone();
    cx.update(crate::start);
    cx.update(|cx| begun.connect(cx));
    cx.update(MainWindow::open).detach();
    cx.run_until_parked();
    let game = url::Url::from_file_path(around.path().join("my game")).unwrap();
    hand.try_send(vec![game.to_string()]).unwrap();
    // GPUI ends the app a moment later, and the folder comes in between.
    cx.update(|cx| cx.set_global(super::end::Quitting::Person));
    cx.run_until_parked();
    assert_eq!(
        cx.update(|cx| cx.active_window()),
        None,
        "nothing came forward"
    );
    assert!(hand.is_closed());
}

#[gpui_kit::test]
fn without_a_home_folder_a_person_can_still_work(cx: &mut TestAppContext) {
    let Beginning::First(begun) = begin(None, []) else {
        panic!("nobody else can have this place");
    };
    cx.update(crate::start);
    cx.update(|cx| begun.connect(cx));
    cx.update(MainWindow::open).detach();
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 1);
    assert_eq!(open_topics(cx), [Topic::Start]);
}

/// A file stands where each folder has to come, so every part of the start fails.
#[gpui_kit::test]
fn one_message_tells_about_every_part_that_failed(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    for name in ["data", "logs"] {
        std::fs::write(around.path().join(name), "in the way").unwrap();
    }
    let window = start_app(around.path(), cx);
    let end = Instant::now() + LIMIT;
    while open_topics(cx).is_empty() && Instant::now() < end {
        cx.run_until_parked();
        thread::yield_now();
    }
    assert_eq!(open_topics(cx), [Topic::Start]);
    let told = crate::messages::tests::words_of(window, cx);
    for line in [
        "Not everything works",
        "Starting Wrensmith a second time opens a second app.",
        "The next start will not notice a crash of this one.",
        "Windows do not open where they were.",
    ] {
        assert!(told.iter().any(|text| text == line), "{line}: {told:?}");
    }
}

#[test]
fn an_app_that_does_not_answer_is_no_reason_to_open_a_second_one() {
    let around = tempfile::tempdir().unwrap();
    let folders = folders(around.path());
    let hangs = |incoming| {
        thread::park_timeout(LIMIT);
        drop(incoming);
    };
    let first = start::start(&folders, &Request::default(), LIMIT, |_| {}, hangs).unwrap();
    let Beginning::AlreadyOpen(why) = begin(Some(&folders), []) else {
        panic!("this process did not see the first one");
    };
    assert_eq!(why, AlreadyOpen::NoAnswer);
    drop(first);
}

/// The first start comes before the list of projects is read, and that knows the game.
#[gpui_kit::test]
fn a_start_with_a_known_workspace_does_not_ask_for_the_game_again(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| {
        let file = around.path().join("both").join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    };
    write("Cargo.toml", "[workspace]\nmembers = [\"one\", \"two\"]\n");
    for name in ["one", "two"] {
        let text = format!(
            "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n[dependencies]\nbevy = \"0.20\"\n"
        );
        write(&format!("{name}/Cargo.toml"), &text);
        write(&format!("{name}/src/main.rs"), "fn main() {}\n");
    }
    let folder = around.path().join("both");
    let recent = wrensmith_project::recent::RecentFile::new(&folders(around.path()));
    let root = ProjectRoot::open(&folder).unwrap();
    recent
        .opened(&root, "two", "two", jiff::Timestamp::now())
        .unwrap();
    let window = start_with(around.path(), &[folder.to_str().unwrap()], |_| {}, cx);
    // This app can start nothing, so it gets as far as that, and past the question.
    let title = asks_about(window, cx);
    assert_eq!(title, "The project cannot be opened");
}

/// Tells the app where its own folders are, as `run` does before the first window.
fn connect_tools(around: &Path, cx: &mut TestAppContext) {
    let folders = folders(around);
    let outside = Outside::usual(&folders).unwrap();
    cx.update(|cx| tools::connect(&folders, outside, cx));
}

/// The app has the last copy of a scene then, and the disk is asked right at the end.
#[gpui_kit::test]
fn the_end_of_the_app_waits_until_unsaved_scenes_are_kept(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    start_app(around.path(), cx);
    connect_tools(around.path(), cx);
    let folder = game(&["a.bsn"]);
    let scenes = cx.new(OpenScenes::new);
    load(&scenes, &folder, "a.bsn", cx).unwrap();
    lose(&scenes, &folder, "a.bsn", cx);
    cx.quit();
    let recovery = Recovery::folder(&folders(around.path()));
    let root = ProjectRoot::open(folder.path()).unwrap();
    let kept = kept_scenes(&recovery, &root).unwrap();
    let kept: Vec<_> = kept.into_iter().map(|kept| kept.scene).collect();
    assert_eq!(kept, [path("a.bsn")]);
    assert_eq!(markers(around.path()), 0);
}

/// The project closes first, and its desk is long gone when the app ends.
#[gpui_kit::test]
fn a_scene_that_could_not_be_kept_is_told_at_the_next_start(cx: &mut TestAppContext) {
    for closes_before in [false, true] {
        let around = tempfile::tempdir().unwrap();
        let mut app = cx.new_app();
        loses_a_scene(around.path(), closes_before, &mut app);
        let mut next = cx.new_app();
        let window = start_app(around.path(), &mut next);
        let told = words_of(window, &mut next);
        assert_eq!(told[0], "Some of your last changes were not kept");
        assert!(told[1].ends_with("before it ended: a.bsn."), "{told:?}");
        click("close-message", window, &mut next);
        next.quit();
        assert_eq!(markers(around.path()), 0);
    }
}

fn loses_a_scene(around: &Path, closes_before: bool, cx: &mut TestAppContext) {
    start_app(around, cx);
    connect_tools(around, cx);
    // Nothing can be written where a file has the name of the folder.
    std::fs::write(Recovery::folder(&folders(around)), "").unwrap();
    let folder = game(&["a.bsn"]);
    let scenes = cx.new(OpenScenes::new);
    load(&scenes, &folder, "a.bsn", cx).unwrap();
    lose(&scenes, &folder, "a.bsn", cx);
    if closes_before {
        scenes.update(cx, OpenScenes::let_go);
        wait_for_the_desks(cx);
    }
    cx.quit();
}
