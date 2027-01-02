// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::{TestAppContext, WeakEntity};
use wrensmith_project::create::{CreateError, PlaceProblem, ProjectName, templates};

use super::{follow, project};
use crate::work::{LATE, the};

/// Returns the titles of what runs, and of what ended.
fn titles(cx: &mut TestAppContext) -> (Vec<String>, Vec<String>) {
    cx.run_until_parked();
    cx.update(|cx| {
        let work = the(cx).read(cx);
        let running = work.running();
        let running = running.map(|job| (job.read(cx).begin().title)().to_string());
        let finished = work.finished().map(|one| (one.title)().to_string());
        (running.collect(), finished.collect())
    })
}

/// A slow disk holds the files, and the person has left the page.
#[gpui_kit::test]
fn a_new_project_that_takes_long_stands_in_the_list(cx: &mut TestAppContext) {
    let opened = Rc::new(Cell::new(0));
    let begin = |cx: &mut TestAppContext| {
        let (answer, comes) = async_channel::bounded(1);
        let making = cx.spawn(async move |_| comes.recv().await.unwrap());
        let opened = Rc::clone(&opened);
        let opens = move |_: &_, _, _: &mut _| opened.set(opened.get() + 1);
        cx.update(|cx| {
            follow(
                WeakEntity::new_invalid(),
                "My Game".into(),
                making,
                opens,
                cx,
            );
        });
        answer
    };
    let first = begin(cx);
    assert_eq!(titles(cx), (Vec::new(), Vec::new()));
    cx.executor().advance_clock(LATE * 2);
    assert_eq!(titles(cx), (vec!["Making My Game".into()], Vec::new()));

    let folder = tempfile::tempdir().unwrap();
    let template = templates().unwrap().remove(0);
    let name = ProjectName::suggested("My Game").unwrap();
    let created = project("My Game", name, folder.path(), &template, true).create();
    first.try_send(created).unwrap();
    let made = "My Game is made";
    assert_eq!(titles(cx), (Vec::new(), vec![made.into()]));
    assert_eq!(opened.get(), 1);

    let second = begin(cx);
    let taken = PlaceProblem::Taken(folder.path().into());
    second.try_send(Err(CreateError::Place(taken))).unwrap();
    let failed = "My Game was not made";
    assert_eq!(titles(cx), (Vec::new(), vec![failed.into(), made.into()]));
    assert_eq!(opened.get(), 1);
}
