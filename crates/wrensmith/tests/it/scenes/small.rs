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
    let (desk, folder) = prepare(&[]);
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

/// The view does not hear of it, and nobody tries that file again.
#[gpui_kit::test]
fn a_file_that_ends_the_engine_is_tried_once(cx: &mut TestAppContext) {
    let (desk, _, window) = open_with(&["ends.glb", "hut.glb", "nothing.glb"], cx);
    for _ in 0..2 {
        let asked = ask(window, "ends.glb", cx);
        assert_eq!(answer(asked, cx).unwrap_err(), "EndedTheEngine");
    }
    assert_eq!(lines(&desk, "small"), ["assets/ends.glb"]);
    let asked = ask(window, "hut.glb", cx);
    answer(asked, cx).unwrap();
    let asked = ask(window, "nothing.glb", cx);
    assert!(answer(asked, cx).unwrap_err().contains("NothingToSee"));
    assert_eq!(lines(&desk, "starts").len(), 2);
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
