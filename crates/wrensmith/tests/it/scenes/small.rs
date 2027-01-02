// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Small pictures of the files of a project. The program that stands for the engine draws a red square.

use std::sync::Arc;
use std::time::SystemTime;

use gpui_kit::{RenderImage, Task};
use wrensmith_link::message::PathInProject;
use wrensmith_project::Stamp;

use super::*;

type Asked = Task<Result<Arc<RenderImage>, String>>;

/// Opens a project in which nobody looks at a scene, with these files. A file that changed just now is drawn and not
/// kept, because nobody knows whether it is whole. So this waits until they are old enough.
fn open_with(files: &[&str], cx: &mut TestAppContext) -> (Desk, PathBuf, AnyWindowHandle) {
    let (desk, folder) = prepare(&["island.bsn"]);
    let files = files.iter().map(|file| folder.join("assets").join(file));
    let files: Vec<_> = files.collect();
    for file in &files {
        write(file, "a model").unwrap();
    }
    let is_old = |file: &PathBuf| {
        let found = fs::metadata(file).unwrap();
        Stamp::at(file, &found).is_settled(SystemTime::now())
    };
    assert!(wait_until(SOON, || (), || files.iter().all(is_old)));
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    (desk, folder, window)
}

fn ask(window: AnyWindowHandle, file: &str, cx: &mut TestAppContext) -> Asked {
    let file = PathInProject::try_from(format!("assets/{file}")).unwrap();
    cx.update(|cx| wrensmith::small_picture(window, file, cx))
}

/// Waits for the answer without letting the clock of the app run ahead of the engine.
fn answer(mut asked: Asked, cx: &mut TestAppContext) -> Result<Arc<RenderImage>, String> {
    let told = std::rc::Rc::new(std::cell::RefCell::new(None));
    let to = std::rc::Rc::clone(&told);
    let asked = std::mem::replace(&mut asked, Task::ready(Err(String::new())));
    let _waits = cx.update(|cx| {
        cx.spawn(async move |_| {
            *to.borrow_mut() = Some(asked.await);
        })
    });
    wait_for_the_disk("the small picture", cx, |_| told.borrow().is_some());
    told.borrow_mut().take().unwrap()
}

/// A scene in front asks whether the person trusts the project.
fn trust_again(window: AnyWindowHandle, cx: &mut TestAppContext) {
    choose("island.bsn", window, cx);
    click("decide", cx);
    click("trust", cx);
    wait_for("the picture", cx, draws("island.bsn"));
}

fn lines(desk: &Desk, name: &str) -> Vec<String> {
    let text = fs::read_to_string(desk.path("programs").join(name)).unwrap_or_default();
    text.lines().map(ToOwned::to_owned).collect()
}

#[gpui_kit::test]
fn a_picture_is_drawn_once_and_then_kept(cx: &mut TestAppContext) {
    let (desk, folder, window) = open_with(&["hut.glb"], cx);
    for _ in 0..3 {
        let asked = ask(window, "hut.glb", cx);
        let picture = answer(asked, cx).unwrap();
        // Blue comes first.
        assert_eq!(&picture.as_bytes(0).unwrap()[..4], [20, 10, 200, 255]);
    }
    assert_eq!(lines(&desk, "small"), ["assets/hut.glb"]);
    write(&folder.join("assets/hut.glb"), "another model").unwrap();
    let asked = ask(window, "hut.glb", cx);
    answer(asked, cx).unwrap();
    assert_eq!(lines(&desk, "small").len(), 2, "the file changed");
}

/// A new engine says whether it was the file. After that nobody tries it again, and the view hears of none of it.
#[gpui_kit::test]
fn a_file_that_ends_the_engine_is_left_alone(cx: &mut TestAppContext) {
    let (desk, _, window) = open_with(&["ends.glb", "hut.glb", "nothing.glb"], cx);
    for _ in 0..2 {
        let asked = ask(window, "ends.glb", cx);
        assert_eq!(answer(asked, cx).unwrap_err(), "EndedTheEngine");
    }
    assert_eq!(lines(&desk, "small"), ["assets/ends.glb"; 2]);
    let asked = ask(window, "hut.glb", cx);
    answer(asked, cx).unwrap();
    let asked = ask(window, "nothing.glb", cx);
    assert!(answer(asked, cx).unwrap_err().contains("NothingToSee"));
    assert_eq!(lines(&desk, "starts").len(), 3);
}

/// The driver of the graphics card starts again, and then it is the same once more.
#[gpui_kit::test]
fn a_file_that_breaks_the_graphics_card_is_left_alone(cx: &mut TestAppContext) {
    let (desk, _, window) = open_with(&["lost.glb"], cx);
    for _ in 0..2 {
        let asked = ask(window, "lost.glb", cx);
        assert_eq!(answer(asked, cx).unwrap_err(), "EndedTheEngine");
    }
    assert_eq!(lines(&desk, "small").len(), 2);
}

/// The list closes while the engine is busy with a file, and that file ends it. The next one has no part in it.
#[gpui_kit::test]
fn the_file_after_one_that_ended_the_engine_is_not_blamed(cx: &mut TestAppContext) {
    let (desk, _, window) = open_with(&["slow-ends.glb", "hut.glb"], cx);
    let first = ask(window, "slow-ends.glb", cx);
    wait_for_the_disk("the first file", cx, |_| lines(&desk, "small").len() == 1);
    drop(first);
    let second = ask(window, "hut.glb", cx);
    write(&desk.path("programs/goes-on"), "").unwrap();
    answer(second, cx).unwrap();
    let all = lines(&desk, "small");
    assert_eq!(all, ["assets/slow-ends.glb", "assets/hut.glb"]);
}

/// With a broken driver every engine ends, and no file is to blame. They all get a picture once it is repaired.
#[gpui_kit::test]
fn a_computer_that_ends_every_engine_blames_no_file(cx: &mut TestAppContext) {
    let (desk, _, window) = open_with(&["one.glb", "two.glb", "three.glb"], cx);
    write(&desk.path("programs/no-driver"), "").unwrap();
    let asked = ["one.glb", "two.glb", "three.glb"].map(|file| ask(window, file, cx));
    for asked in asked {
        answer(asked, cx).unwrap_err();
    }
    assert_eq!(starts(&desk).len(), 4, "the third one starts no engine");
    fs::remove_file(desk.path("programs/no-driver")).unwrap();
    act(window, "wrensmith::StopTrusting", cx);
    trust_again(window, cx);
    for file in ["one.glb", "two.glb", "three.glb"] {
        let asked = ask(window, file, cx);
        answer(asked, cx).unwrap();
    }
}

#[gpui_kit::test]
fn a_file_that_waits_twice_is_tried_once(cx: &mut TestAppContext) {
    let (desk, _, window) = open_with(&["ends.glb", "hut.glb"], cx);
    let asked = ["hut.glb", "hut.glb", "ends.glb", "ends.glb"].map(|file| ask(window, file, cx));
    let answers = asked.map(|asked| answer(asked, cx).is_ok());
    assert_eq!(answers, [true, true, false, false]);
    // All of them are looked up at once, so either file can be first.
    let mut all = lines(&desk, "small");
    all.sort();
    let [bad, good] = ["assets/ends.glb", "assets/hut.glb"];
    assert_eq!(all, [bad, bad, good]);
}

#[gpui_kit::test]
fn an_engine_that_ended_in_between_blames_no_file(cx: &mut TestAppContext) {
    let (desk, _, window) = open_with(&["hut.glb", "barn.glb"], cx);
    let asked = ask(window, "hut.glb", cx);
    answer(asked, cx).unwrap();
    let first = starts(&desk).remove(0);
    first.end();
    wait_for_the_disk("the end of the engine", cx, |_| !first.is_running());
    let asked = ask(window, "barn.glb", cx);
    answer(asked, cx).unwrap();
}

/// A busy computer can be the reason, so the file gets another chance when the project opens again.
#[gpui_kit::test]
fn a_file_that_takes_too_long_waits_until_the_project_opens_again(cx: &mut TestAppContext) {
    let (desk, _, window) = open_with(&["never.glb"], cx);
    let asked = ask(window, "never.glb", cx);
    wait_for_the_disk("the file", cx, |_| lines(&desk, "small").len() == 1);
    cx.executor().advance_clock(Duration::from_secs(61));
    assert_eq!(answer(asked, cx).unwrap_err(), "EndedTheEngine");
    let asked = ask(window, "never.glb", cx);
    assert_eq!(answer(asked, cx).unwrap_err(), "EndedTheEngine");
    assert_eq!(lines(&desk, "small").len(), 1);
    act(window, "wrensmith::StopTrusting", cx);
    trust_again(window, cx);
    let _asked = ask(window, "never.glb", cx);
    wait_for_the_disk("another try", cx, |_| lines(&desk, "small").len() == 2);
}

/// Nobody has to open the project again for a file that they repaired.
#[gpui_kit::test]
fn a_file_that_took_too_long_is_tried_again_when_it_changes(cx: &mut TestAppContext) {
    let (desk, folder, window) = open_with(&["never.glb"], cx);
    let asked = ask(window, "never.glb", cx);
    wait_for_the_disk("the file", cx, |_| lines(&desk, "small").len() == 1);
    cx.executor().advance_clock(Duration::from_secs(61));
    assert_eq!(answer(asked, cx).unwrap_err(), "EndedTheEngine");
    write(&folder.join("assets/never.glb"), "a smaller model").unwrap();
    let _asked = ask(window, "never.glb", cx);
    wait_for_the_disk("another try", cx, |_| lines(&desk, "small").len() == 2);
}

/// What was asked before does not count any more, and pictures come when the person trusts the project again.
#[gpui_kit::test]
fn the_end_of_the_trust_ends_the_pictures(cx: &mut TestAppContext) {
    let (desk, _, window) = open_with(&["slow.glb", "hut.glb", "barn.glb"], cx);
    let drawn = ask(window, "slow.glb", cx);
    wait_for_the_disk("the file", cx, |_| lines(&desk, "small").len() == 1);
    // These two are still looked up when the trust ends.
    let looked_up = ["hut.glb", "barn.glb"].map(|file| ask(window, file, cx));
    act(window, "wrensmith::StopTrusting", cx);
    assert_eq!(answer(drawn, cx).unwrap_err(), "NotNow");
    for asked in looked_up {
        assert_eq!(answer(asked, cx).unwrap_err(), "NotNow");
    }
    let first = starts(&desk).remove(0);
    wait_for_the_disk("the end of the engine", cx, |_| !first.is_running());
    assert_eq!(starts(&desk).len(), 1);
    trust_again(window, cx);
    let asked = ask(window, "hut.glb", cx);
    answer(asked, cx).unwrap();
}

/// Nothing of a project is read before the person trusts it.
#[gpui_kit::test]
fn a_project_without_trust_has_no_pictures(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&[]);
    write(&folder.join("assets/hut.glb"), "a model").unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    let window = wait_id("trust", cx);
    let asked = ask(window, "hut.glb", cx);
    answer(asked, cx).unwrap_err();
    assert_eq!(lines(&desk, "starts"), Vec::<String>::new());
}
