// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use gpui_kit::test::{TestQueryExt, TestWindowExt};
use gpui_kit::{AnyWindowHandle, AppContext, Role, TestAppContext, VisualTestContext};

use wrensmith_project::look::{FileProblem, FileProblemKind, Game, Look, look_while};
use wrensmith_project::trust::{OwnFolders, ProgramSetting, SettingKind, TrustFile, TrustQuestion};
use wrensmith_project::{Build, Folders, Foreign};

use super::look::{self, Answer, Asked, Because, Looked};
use super::refusal::Refusal;
use super::{Request, SHOWS_AFTER, Stage, dialog, open_all, the};
use crate::MainWindow;
use crate::messages::tests::{click, has, settle};
use crate::tools::Own;

/// Longer than this test may take, and it ends when something is wrong.
const LIMIT: Duration = Duration::from_secs(20);

/// Only the look itself waits for the disk. The app goes on, and the person can leave.
#[gpui_kit::test]
fn a_folder_on_a_disk_that_does_not_answer_holds_up_nothing(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (lets_go, waits) = mpsc::channel::<()>();
    let waits = Mutex::new(waits);
    cx.update(crate::start);
    cx.update(|cx| cx.set_reduce_motion(true));
    cx.update(MainWindow::open).detach();
    cx.run_until_parked();
    let window = cx.windows()[0];
    let begun = Instant::now();
    let opening = cx.update(the);
    opening.update(cx, |opening, _| {
        opening.looks = Arc::new(move |_, _, _, _| {
            // It ends when the test lets go.
            assert!(waits.lock().unwrap().recv_timeout(LIMIT).is_err());
            None
        });
    });
    cx.update(|cx| open_all(vec![PathBuf::from("/far/game")], cx));
    cx.run_until_parked();
    cx.executor().advance_clock(SHOWS_AFTER);
    assert!(has("cancel", window, cx), "the dialog says that it looks");
    click("cancel", window, cx);
    assert!(opening.read_with(cx, |opening, _| opening.now.is_none()));
    assert!(begun.elapsed() < LIMIT, "something waited for the disk");
    drop(lets_go);
}

/// Starts the app and lets no folder answer, so that each one shows that the app looks.
fn start(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    cx.update(crate::start);
    cx.update(the).update(cx, |opening, _| {
        // No answer is what a look gives that was stopped, so the dialog stays as it is.
        opening.looks = Arc::new(|_, _, _, _| None);
    });
}

/// Draws a window for a screen reader, which hears of one part that it has the focus. GPUI
/// refuses a second one.
fn dialogs(window: AnyWindowHandle, cx: &mut TestAppContext) -> usize {
    VisualTestContext::from_window(window, cx).simulate_accessibility_activation();
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.find_all_by_role(Role::Dialog).len()
    })
    .unwrap()
}

/// The answer about a folder can come while the start screen still opens for the question.
#[gpui_kit::test]
fn a_question_that_waits_for_its_window_comes_once(cx: &mut TestAppContext) {
    start(cx);
    let opening = cx.update(the);
    opening.update(cx, |opening, cx| {
        opening.add(Request::new(PathBuf::from("/far/game")), cx);
        // The app says that it looks, and then the answer is there.
        dialog::open(cx.entity(), 1, cx);
        dialog::open(cx.entity(), 1, cx);
    });
    cx.run_until_parked();
    assert_eq!(dialogs(cx.windows()[0], cx), 1);
}

/// The start screen only came to say that the app looks, so it goes again. That can be while its
/// window still opens.
#[gpui_kit::test]
fn a_look_that_ends_before_its_window_came_leaves_no_window(cx: &mut TestAppContext) {
    start(cx);
    let opening = cx.update(the);
    opening.update(cx, |opening, cx| {
        opening.add(Request::new(PathBuf::from("/far/game")), cx);
        dialog::open(cx.entity(), 1, cx);
    });
    assert!(cx.windows().is_empty(), "the window did not come yet");
    opening.update(cx, |opening, cx| {
        // As it is while a project has a window.
        opening.closes_home = true;
        opening.finish(cx);
    });
    cx.run_until_parked();
    assert!(cx.windows().is_empty(), "the start screen stayed");
}

/// A dialog fades out while the next one is there already.
#[gpui_kit::test]
fn the_focus_is_in_the_next_question_while_the_last_one_leaves(cx: &mut TestAppContext) {
    start(cx);
    cx.update(MainWindow::open).detach();
    cx.run_until_parked();
    let window = cx.windows()[0];
    let folders = ["/far/one", "/far/two"].map(PathBuf::from);
    cx.update(|cx| open_all(folders.to_vec(), cx));
    cx.run_until_parked();
    cx.executor().advance_clock(SHOWS_AFTER);
    cx.run_until_parked();
    // It has to be there as a whole before it can fade out.
    for _ in 0..10 {
        assert_eq!(dialogs(window, cx), 1);
        cx.executor().advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
    }
    cx.update(the).update(cx, |opening, cx| {
        opening.finish(cx);
        dialog::open(cx.entity(), 2, cx);
    });
    cx.run_until_parked();
    assert_eq!(dialogs(window, cx), 2, "one of them leaves");
}

/// The person opens a second folder from somewhere else, and has to see what it waits for.
#[gpui_kit::test]
fn the_window_with_the_question_comes_forward_for_a_second_folder(cx: &mut TestAppContext) {
    start(cx);
    cx.update(MainWindow::open).detach();
    cx.run_until_parked();
    let home = cx.windows()[0];
    cx.update(|cx| open_all(vec![PathBuf::from("/far/one")], cx));
    cx.run_until_parked();
    cx.executor().advance_clock(SHOWS_AFTER);
    cx.run_until_parked();
    cx.update(|cx| cx.dispatch_action(&crate::EditorSettings));
    cx.run_until_parked();
    let settings = cx.windows()[1];
    cx.update_window(settings, |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();
    assert_eq!(cx.update(|cx| cx.active_window()), Some(settings));
    cx.update(|cx| open_all(vec![PathBuf::from("/far/two")], cx));
    cx.run_until_parked();
    assert_eq!(cx.update(|cx| cx.active_window()), Some(home));
}

/// A folder with a small game.
fn a_game() -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(
        folder.path().join("Cargo.toml"),
        "[package]\nname = \"herd\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[dependencies]\nbevy = \"0.20\"\n",
    )
    .unwrap();
    std::fs::create_dir_all(folder.path().join("src")).unwrap();
    std::fs::write(folder.path().join("src/main.rs"), "fn main() {}").unwrap();
    folder
}

/// A look that a busy computer cannot cut off.
fn looked(folder: &Path) -> Looked {
    let goes_on = AtomicBool::new(false);
    look::look(folder, None, Duration::MAX, &goes_on)
        .unwrap()
        .unwrap()
}

/// A mistake in another package is only the reason when nothing else can be.
#[test]
fn a_broken_package_is_the_reason_only_when_it_can_be() {
    let folder = tempfile::tempdir().unwrap();
    let write = |path: &str, text: &str| {
        let file = folder.path().join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    };
    let package = |name: &str| {
        format!(
            "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n[dependencies]\nbevy = \"0.20\"\n"
        )
    };
    write("Cargo.toml", "[workspace]\nmembers = [\"*\"]\n");
    write("herd/Cargo.toml", "[package\n");
    let look = || {
        look_while(folder.path(), Duration::MAX, &|| true)
            .unwrap()
            .unwrap()
    };
    let games = |look: &Look, last| look::games(look, folder.path(), last);
    let is_named = |answer: &Result<Vec<Game>, Refusal>| matches!(answer, Err(Refusal::Broken(_)));

    let mut none = look();
    assert!(is_named(&games(&none, None)));
    none.incomplete = true;
    assert!(matches!(games(&none, None), Err(Refusal::TooMuch)));
    none.late = true;
    assert!(matches!(games(&none, None), Err(Refusal::TookTooLong)));

    // The game of the last time does not become another one without a word.
    for other in ["farm", "town"] {
        write(&format!("{other}/Cargo.toml"), &package(other));
        write(&format!("{other}/src/main.rs"), "fn main() {}");
        let some = look();
        assert!(is_named(&games(&some, Some("herd"))), "{other}");
        assert_eq!(games(&some, Some(other)).unwrap().len(), 1);
        assert!(games(&some, None).is_ok());
    }
}

/// A question about Git in which the look reached none of its files.
fn late(kinds: &[SettingKind]) -> (tempfile::TempDir, Asked) {
    let folder = a_game();
    let mut looked = looked(folder.path());
    let folders = Folders::inside(folder.path(), Build::current());
    let own = OwnFolders::of(&folders, None);
    let question = TrustQuestion::about_while(&looked.look, &own, Duration::MAX, &|| true);
    let mut question = question.unwrap();
    question.git_settings = kinds
        .iter()
        .map(|kind| ProgramSetting {
            file: PathBuf::from(".git/config").into(),
            key: Foreign::default(),
            value: Foreign::default(),
            kind: *kind,
        })
        .collect();
    let asked = Asked {
        game: looked.games.remove(0),
        question: Arc::new(question),
        because: Because::NoAnswers,
        git_is_known: true,
        trusted: None,
        adapters: Vec::new(),
    };
    (folder, asked)
}

/// Nothing is broken when only the time was over, so the person repairs nothing.
#[gpui_kit::test]
fn a_look_that_ran_out_of_time_names_no_broken_file(cx: &mut TestAppContext) {
    use SettingKind::{NotReached, Unreadable};
    start(cx);
    cx.update(MainWindow::open).detach();
    cx.run_until_parked();
    let window = cx.windows()[0];
    cx.update(|cx| open_all(vec![PathBuf::from("/far/one")], cx));
    cx.run_until_parked();
    for (kinds, says, hides) in [
        (
            &[NotReached][..],
            ["could not check Git here yet", "did not finish its look"],
            ["May Wrensmith use Git", ".git/config"],
        ),
        (
            &[NotReached, Unreadable],
            ["May Wrensmith use Git", "Cannot be read, in .git/config"],
            ["did not finish its look", "did not get to this in time"],
        ),
    ] {
        let (_folder, asked) = late(kinds);
        cx.update(the).update(cx, |opening, cx| {
            opening.show(1, Stage::AskGit(Box::new(asked)), cx);
        });
        settle(cx);
        assert_eq!(dialogs(window, cx), 1);
        let words = cx.update_window(window, |_, window, _| window.debug_a11y_tree_json());
        let words = words.unwrap().unwrap();
        for said in says {
            assert!(words.contains(said), "{said}: {words}");
        }
        for hidden in hides {
            assert!(!words.contains(hidden), "{hidden}: {words}");
        }
        assert!(has("look-again", window, cx) && !has("allow-git", window, cx));
    }
}

/// A busy computer is no broken project, and the next look gets more time.
#[gpui_kit::test]
fn a_look_at_a_folder_that_took_too_long_says_so(cx: &mut TestAppContext) {
    start(cx);
    cx.update(MainWindow::open).detach();
    cx.run_until_parked();
    let (window, folder) = (cx.windows()[0], a_game());
    let (tells, limits) = mpsc::channel();
    cx.update(the).update(cx, |opening, _| {
        opening.limit = Duration::from_secs(3);
        opening.looks = Arc::new(move |folder, game, limit, stop| {
            tells.send(limit.as_secs()).unwrap();
            look::look(folder, game, Duration::ZERO, stop)
        });
    });
    cx.update(|cx| open_all(vec![folder.path().to_owned()], cx));
    let begun = Instant::now();
    while !has("way", window, cx) {
        assert!(begun.elapsed() < LIMIT, "the dialog never said what it is");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(dialogs(window, cx), 1);
    let words = cx.update_window(window, |_, window, _| window.debug_a11y_tree_json());
    let words = words.unwrap().unwrap();
    for said in ["could not look at all of", "took too long", "Look again"] {
        assert!(words.contains(said), "{said}: {words}");
    }
    for hidden in [
        "There is no Bevy game",
        "does not use Bevy",
        "cannot be read",
    ] {
        assert!(!words.contains(hidden), "{hidden}: {words}");
    }
    assert_eq!(limits.try_recv(), Ok(3));
    click("way", window, cx);
    assert_eq!(limits.recv_timeout(LIMIT), Ok(6));
}

#[test]
fn a_question_that_took_too_long_ends_no_answer() {
    let (folder, around) = (a_game(), tempfile::tempdir().unwrap());
    let folders = Folders::inside(around.path(), Build::current());
    let file = TrustFile::new(&folders);
    let own = Own {
        folders: OwnFolders::of(&folders, None),
        git_is_known: true,
    };
    let goes_on = AtomicBool::new(false);
    let ask = |limit| {
        let looked = looked(folder.path());
        look::ask(looked, 0, &own, &file, None, limit, &goes_on).unwrap()
    };
    let is_late = || matches!(ask(Duration::ZERO), Err(Refusal::TookTooLong));
    assert!(is_late(), "nobody can judge what was not seen");
    let Ok(Answer::Ask(asked)) = ask(Duration::MAX) else {
        panic!("nobody was asked");
    };
    file.user_trusts(&asked.question).unwrap();
    assert!(is_late(), "nothing runs before a whole look agrees");
    assert!(matches!(ask(Duration::MAX), Ok(Answer::Trusted(..))));
    // A file that is broken is still told as such.
    std::fs::create_dir_all(folder.path().join(".cargo")).unwrap();
    std::fs::write(folder.path().join(".cargo/config.toml"), "[build").unwrap();
    let Ok(Answer::Ask(asked)) = ask(Duration::MAX) else {
        panic!("nobody was asked");
    };
    assert_eq!(asked.question.unreadable.len(), 1);
}

/// A slow disk gets the time for a new project too, and more the next time.
#[test]
fn a_new_project_on_a_slow_disk_opens_when_it_gets_more_time() {
    let around = tempfile::tempdir().unwrap();
    let templates = wrensmith_project::create::templates().unwrap();
    let created = wrensmith_project::create::NewProject {
        title: "First",
        name: wrensmith_project::create::ProjectName::new("first").unwrap(),
        parent: around.path(),
        template: &templates[0],
        instructions_for_ai: true,
    }
    .create()
    .unwrap();
    let folders = Folders::inside(around.path(), Build::current());
    let (file, goes_on) = (TrustFile::new(&folders), AtomicBool::new(false));
    let own = Own {
        folders: OwnFolders::of(&folders, None),
        git_is_known: true,
    };
    let ask = |limit| {
        let looked = looked(created.root().folder());
        look::ask(looked, 0, &own, &file, Some(&created), limit, &goes_on).unwrap()
    };
    assert!(matches!(ask(Duration::ZERO), Err(Refusal::TookTooLong)));
    assert!(matches!(ask(Duration::MAX), Ok(Answer::Trusted(_, None))));
}

/// More time does not help here, so nobody hears that it does.
#[test]
fn a_folder_with_too_much_in_it_has_words_of_its_own() {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(
        folder.path().join("Cargo.toml"),
        "[workspace]\nmembers = [\"parts/*\"]\n",
    )
    .unwrap();
    for number in 0..2_001 {
        let part = folder.path().join(format!("parts/p{number}"));
        std::fs::create_dir_all(&part).unwrap();
        let text = format!("[package]\nname = \"p{number}\"\n");
        std::fs::write(part.join("Cargo.toml"), text).unwrap();
    }
    let goes_on = AtomicBool::new(false);
    let looked = look::look(folder.path(), None, Duration::MAX, &goes_on).unwrap();
    assert!(matches!(looked, Err(Refusal::TooMuch)), "{looked:?}");
}

/// Opens folders while the start screen is there, and waits for the dialog of the first one.
fn opens(folders: &[&str], cx: &mut TestAppContext) -> AnyWindowHandle {
    start(cx);
    cx.update(MainWindow::open).detach();
    cx.run_until_parked();
    let window = cx.windows()[0];
    cx.update_window(window, |_, window, _| window.activate_window())
        .unwrap();
    for folder in folders {
        cx.update(|cx| open_all(vec![PathBuf::from(folder)], cx));
    }
    cx.run_until_parked();
    window
}

fn lets_it_show(cx: &mut TestAppContext) {
    cx.executor().advance_clock(SHOWS_AFTER);
    cx.run_until_parked();
}

/// The folder that is being opened, and those behind it.
fn folders(cx: &mut TestAppContext) -> Vec<PathBuf> {
    cx.update(the).read_with(cx, |opening, _| {
        let now = opening.now.iter().map(|now| &now.request);
        let all = now.chain(&opening.waiting);
        all.map(|request| request.folder.clone()).collect()
    })
}

#[gpui_kit::test]
fn a_folder_that_is_asked_for_twice_has_one_question(cx: &mut TestAppContext) {
    let window = opens(&["/far/one", "/far/two", "/far/one", "/far/two"], cx);
    lets_it_show(cx);
    assert_eq!(folders(cx), ["/far/one", "/far/two"].map(PathBuf::from));
    click("cancel", window, cx);
    settle(cx);
    assert_eq!(folders(cx), [PathBuf::from("/far/two")]);
    click("cancel", window, cx);
    settle(cx);
    assert_eq!(folders(cx), Vec::<PathBuf>::new());
}

/// The person went on in another app while the disk was slow.
#[gpui_kit::test]
fn a_dialog_that_comes_late_stays_behind_the_other_app(cx: &mut TestAppContext) {
    let window = opens(&["/far/one"], cx);
    VisualTestContext::from_window(window, cx).deactivate_window();
    lets_it_show(cx);
    assert!(has("cancel", window, cx));
    assert_eq!(cx.update(|cx| cx.active_window()), None);
}

/// Someone opens a folder from the file manager, and has the question before them.
#[gpui_kit::test]
fn a_dialog_for_a_folder_from_outside_comes_to_the_front(cx: &mut TestAppContext) {
    let window = opens(&[], cx);
    VisualTestContext::from_window(window, cx).deactivate_window();
    cx.update(|cx| open_all(vec![PathBuf::from("/far/one")], cx));
    lets_it_show(cx);
    assert_eq!(cx.update(|cx| cx.active_window()), Some(window));
}

/// A virus scanner can hold a file for a moment. Then the project is not one without Bevy.
#[gpui_kit::test]
fn a_file_that_cannot_be_read_is_named_with_the_reason(cx: &mut TestAppContext) {
    start(cx);
    cx.update(MainWindow::open).detach();
    cx.run_until_parked();
    let window = cx.windows()[0];
    let problem = |file: &str, kind| {
        let file = PathBuf::from(file).into();
        Refusal::of_a_manifest(FileProblem { file, kind })
    };
    let syntax = || FileProblemKind::Syntax {
        line: 2,
        message: "a mistake".into(),
    };
    for (refusal, says) in [
        (
            problem(
                "rules/Cargo.toml",
                FileProblemKind::Unreadable(ErrorKind::ResourceBusy),
            ),
            ["could not read a file of", "another program has it open"],
        ),
        (
            problem(
                "Cargo.toml",
                FileProblemKind::Unreadable(ErrorKind::PermissionDenied),
            ),
            [
                "could not read a file of",
                "Cargo.toml: it cannot be read (permission denied)",
            ],
        ),
        (
            problem("rules/Cargo.toml", syntax()),
            ["A Cargo.toml in", "mistake in line 2"],
        ),
        (
            problem("Cargo.toml", syntax()),
            ["The Cargo.toml of", "look again: mistake in line 2"],
        ),
    ] {
        cx.update(|cx| open_all(vec![PathBuf::from("/far/one")], cx));
        cx.update(the).update(cx, |opening, cx| {
            let number = opening.now.as_ref().unwrap().number;
            opening.show(number, Stage::Refused(refusal), cx);
        });
        settle(cx);
        assert_eq!(dialogs(window, cx), 1);
        let words = cx.update_window(window, |_, window, _| window.debug_a11y_tree_json());
        let words = words.unwrap().unwrap();
        for said in says.into_iter().chain(["Look again"]) {
            assert!(words.contains(said), "{said}: {words}");
        }
        assert!(!words.contains("does not use Bevy"), "{words}");
        click("cancel", window, cx);
    }
}
