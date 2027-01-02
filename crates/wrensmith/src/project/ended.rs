// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The question of an open project whose answer about trust does not hold any more, for example
//! because another folder is in its place.
//!
//! Everything has stopped before it comes. It agrees to nothing: looking leads to the normal
//! question about trust, and closing it leaves the window as it is.

use std::cell::Cell;
use std::time::Duration;

use async_channel::Receiver;
use gpui_kit::base::LogicalStyledExt;
use gpui_kit::component::button::ButtonVariants;
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::{ActiveTheme, WindowExt, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyWindowHandle, App, AppContext, AsyncApp, Entity, FocusHandle, FutureExt as _, IntoElement,
    ParentElement, ScrollHandle, SharedString, Styled, Window, div,
};
use wrensmith_project::trust::TrustEnded;

use super::{Project, close, words};
use crate::language::Text;
use crate::layouts::give_back;
use crate::pieces::{WithTip, button, text};
use crate::projects;
use crate::scenes::open::LeftWork;
use crate::scenes::unsaved::{Left, words_of_a_question};
use crate::tasks;
use crate::theme::scaled;
use crate::window::reading;

/// Why everything of the project stopped.
#[derive(Clone, Copy)]
pub(super) enum Why {
    /// `ran` says that a build or a game can have worked in the folder that is there now.
    Ended { why: TrustEnded, ran: bool },
    /// The person does not trust the project any more.
    Wanted,
    /// The person opened the same folder at its new place, and some work could not go along.
    Moved,
}

/// What the question says.
struct Says {
    title: Text,
    what: Vec<Text>,
    /// Nothing when there is no folder to look at.
    look: Option<Text>,
}

impl Says {
    fn of(why: Why, left: Option<&Left>) -> Self {
        let (why, ran) = match why {
            Why::Ended { why, ran } => (why, ran),
            Why::Wanted => {
                return Self {
                    title: Text::new("project.not_trusted_now"),
                    what: vec![Text::new("trust.ended.stopped")],
                    look: None,
                };
            }
            Why::Moved => {
                return Self {
                    title: Text::new("trust.ended.moved_title"),
                    what: moved(left).into_iter().collect(),
                    look: None,
                };
            }
        };
        if why == TrustEnded::AnotherFolder {
            return Self {
                title: Text::new("trust.ended.folder_title"),
                what: vec![
                    Text::new("trust.ended.folder_what"),
                    if ran {
                        Text::new("trust.ended.folder_ran")
                    } else {
                        Text::new("trust.ended.folder_unused")
                    },
                ],
                look: Some(Text::new("trust.ended.look_at_folder")),
            };
        }
        Self {
            title: Text::new("trust.ended.title"),
            what: vec![words::trust_ended(why), Text::new("trust.ended.stopped")],
            look: Some(Text::new("build.ask_about_trust")),
        }
    }
}

/// Says what became of the work of a project that moved. When nobody knows it, the list of the work says so.
fn moved(left: Option<&Left>) -> Option<Text> {
    match left {
        Some(left) if !left.is_known() => None,
        Some(left) if left.can_be_lost() => Some(Text::new("trust.ended.moved")),
        _ => Some(Text::new("trust.ended.moved_whole")),
    }
}

/// How long the question waits for the unsaved work. Later it still comes into the question.
const COMES: Duration = Duration::from_secs(2);

/// Says that everything has stopped, and asks what to do. `left` is the unsaved work of the folder that was here.
pub(super) fn ask(
    project: &Entity<Project>,
    why: Why,
    left: Option<LeftWork>,
    window: &mut Window,
    cx: &mut App,
) {
    let focus = cx.focus_handle();
    let Some(left) = left else {
        show(project, why, None, focus, window, cx);
        return;
    };
    let (left, is_known) = follow(project, left, focus.clone(), cx);
    let project = project.clone();
    window
        .spawn(cx, async move |cx| {
            if matches!(why, Why::Wanted) {
                // It is still their own folder. Work that is only late comes back with it, so nobody is asked about that.
                // The end of the channel is the sign.
                while is_known.recv().await.is_ok() {}
            } else {
                until_known(is_known, cx).await;
            }
            // Fails when the window closed in the meantime.
            drop(cx.update(|window, cx| {
                // In every other case it is still their own folder, and what was kept comes back with it.
                let is_another =
                    matches!(why, Why::Ended { why, .. } if why == TrustEnded::AnotherFolder);
                let left = Some(left).filter(|left| is_another || left.read(cx).can_be_lost());
                // Somebody who wanted to leave can have it in front of them already.
                let is_shown = left.as_ref().is_some_and(|left| left.read(cx).is_shown());
                if !is_shown && (left.is_some() || !matches!(why, Why::Wanted)) {
                    show(&project, why, left, focus, window, cx);
                }
            }));
        })
        .detach();
}

/// Follows the unsaved work of a project that stops. From now on the app does not end while that could be lost.
pub(super) fn follow(
    project: &Entity<Project>,
    work: LeftWork,
    goes_on: FocusHandle,
    cx: &mut App,
) -> (Entity<Left>, Receiver<()>) {
    let root = project.read(cx).root().folder().to_owned();
    let left = cx.new(|cx| Left::new(work, root, goes_on, cx));
    let is_known = left.read(cx).ends();
    project.update(cx, |project, _| project.left = left.downgrade());
    (left, is_known)
}

/// Helps somebody who wants to leave before it is known whether their work is kept. As soon as it is, `goes` does what
/// they want. Whoever wants something else meanwhile gets that, such as the end of the app. When the work is not kept,
/// or a slow disk does not say it in time, they see the question.
pub(crate) fn leave_when_known(
    project: &Entity<Project>,
    left: Entity<Left>,
    window: AnyWindowHandle,
    goes: impl FnOnce(&mut App) + 'static,
    cx: &mut App,
) {
    if !left.update(cx, |left, _| left.wants(Box::new(goes))) {
        return;
    }
    let (project, is_known) = (project.clone(), left.read(cx).ends());
    let work = cx.spawn(async move |cx| {
        until_known(is_known, cx).await;
        cx.update(|cx| {
            let goes = left.update(cx, |left, _| left.take_wish());
            if !left.read(cx).can_be_lost() {
                return goes.into_iter().for_each(|goes| goes(cx));
            }
            // Fails when the window closed in the meantime.
            drop(window.update(cx, |_, window, cx| {
                window.activate_window();
                if !left.read(cx).is_shown() {
                    let focus = left.read(cx).goes_on().clone();
                    show(&project, Why::Wanted, Some(left.clone()), focus, window, cx);
                }
                left.update(cx, Left::holds);
            }));
        });
    });
    tasks::keep(work, cx);
}

/// Waits until it is known what becomes of the work, and no longer than a person waits for a question.
pub(super) async fn until_known(is_known: Receiver<()>, cx: &AsyncApp) {
    let clock = cx.background_executor().clone();
    // The end of the channel is the sign.
    drop(is_known.recv().with_timeout(COMES, &clock).await);
}

pub(super) fn show(
    project: &Entity<Project>,
    why: Why,
    left: Option<Entity<Left>>,
    focus: FocusHandle,
    window: &mut Window,
    cx: &mut App,
) {
    if let Some(left) = &left {
        left.update(cx, |left, _| left.stands_in_a_question());
    }
    let before = window.focused(cx);
    let is_new = Cell::new(true);
    let project = project.clone();
    let scroll = left
        .as_ref()
        .map_or_else(ScrollHandle::new, |left| left.read(cx).scroll().clone());
    window.open_dialog(cx, move |dialog, window, cx| {
        if is_new.replace(false) {
            match &left {
                Some(left) => left.update(cx, |left, cx| left.focus_next(window, cx)),
                None => focus.focus(window, cx),
            }
        } else if let Some(left) = &left {
            left.update(cx, |left, cx| left.work_came(window, cx));
        }
        let work = left.as_ref().map(|left| left.read(cx));
        let has_work = work.is_some_and(Left::has_work);
        let off = work.and_then(Left::busy);
        let is_busy = off.is_some();
        let can_be_lost = work.is_some_and(Left::can_be_lost);
        let Says { title, what, look } = Says::of(why, work);
        let folder = projects::folder_words(project.read(cx).root().folder(), cx);
        let has_look = look.is_some();
        let look = look.map(|look| {
            let project = project.clone();
            let save_first = can_be_lost.then(|| Text::new("trust.ended.save_first"));
            button("look-at-folder", look)
                .when(!has_work, ButtonVariants::primary)
                .track_focus(&focus)
                .off_because(off.or(save_first))
                .on_click(move |_, window, cx| {
                    window.close_dialog(cx);
                    project.update(cx, |project, cx| project.ask_again(cx));
                })
        });
        let words = if can_be_lost {
            Text::new("unsaved.without")
        } else {
            Text::new("menu.file.close_project")
        };
        let leaves = left.clone();
        let closes = button("close-project", words)
            .when(can_be_lost, |it| it.danger().outline())
            .when(!has_look, |it| it.track_focus(&focus))
            .off_because(off)
            .on_click(move |_, window, cx| {
                // The words of the button say that the work goes.
                if let Some(left) = leaves.as_ref().filter(|_| can_be_lost) {
                    left.update(cx, Left::give_up);
                }
                window.close_dialog(cx);
                close(window, cx);
            });
        let stays = left.clone();
        let (work, place) = (left.clone(), scroll.clone());
        let reads = left.as_ref().map(|left| left.read(cx).words().clone());
        let words = move |cx: &App| {
            let what = what.iter().enumerate();
            let words = v_flex()
                .flex_shrink_0()
                .w_full()
                .gap_3()
                .children(what.map(|(place, words)| text(("what", place), *words)))
                .child(
                    text("folder", folder.clone()).font_family(cx.theme().mono_font_family.clone()),
                )
                .children(work.clone());
            let words = words.into_any_element();
            words_of_a_question("folder-question", &place, reads.as_ref(), words, cx)
        };
        dialog
            .title(SharedString::from(title))
            .width(scaled(560., cx))
            .content(move |content, _, cx| content.min_h_0().child(words(cx)))
            .footer(
                reading::scrolls_with_keys(div(), &scroll).child(
                    DialogFooter::new()
                        .flex_row_dir(cx)
                        .flex_wrap()
                        .justify_between()
                        .child(closes)
                        .children(look),
                ),
            )
            // It comes by itself, and then a click that was meant for the window lies beside it.
            .overlay_closable(false)
            // The buttons say what they do. Enter elsewhere in the dialog does nothing.
            .on_ok(|_, _, _| false)
            .on_cancel(move |_, _, cx| {
                // One key must not cost work that nobody else has.
                if let Some(left) = stays.as_ref().filter(|_| can_be_lost) {
                    left.update(cx, Left::holds);
                }
                !is_busy && !can_be_lost
            })
            .on_close(give_back(before.clone()))
    });
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    use gpui_kit::component::WindowExt as _;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, SharedString, TestAppContext};
    use wrensmith_project::ProjectRoot;
    use wrensmith_project::trust::TrustEnded;

    use super::{COMES, Why, ask, follow, moved, show};
    use crate::MainWindow;
    use crate::messages::tests::{has, settle};
    use crate::project::Project;
    use crate::scenes::open::tests::{game, load, work};
    use crate::scenes::open::{LeftWork, OpenScenes};
    use crate::scenes::unsaved::tests::{begin, work_in};
    use crate::scenes::unsaved::{self, Closes};
    use crate::window::questions::READABLE;
    use crate::window::questions::tests::activate;

    fn press_enter(window: AnyWindowHandle, cx: &mut TestAppContext) {
        cx.executor().advance_clock(READABLE);
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.press("enter", cx);
        })
        .unwrap();
        settle(cx);
    }

    /// Brings the question before its work, lets the work come, and presses Enter.
    fn press_enter_on_late_work(why: Why, cx: &mut TestAppContext) {
        let folder = game(&["a.bsn"]);
        let (window, project, scenes) = begin(&folder, cx);
        activate(window, cx);
        load(&scenes, &folder, "a.bsn", cx).unwrap();
        work_in("a.bsn", &scenes, cx);
        let work = scenes.update(cx, OpenScenes::let_go).unwrap();
        let (work, until_then) = work.that_is_late();
        cx.update_window(window, |_, window, cx| match why {
            Why::Ended { .. } | Why::Wanted => ask(&project, why, Some(work), window, cx),
            Why::Moved => {
                let focus = cx.focus_handle();
                let left = follow(&project, work, focus.clone(), cx).0;
                show(&project, why, Some(left), focus, window, cx);
            }
        })
        .unwrap();
        cx.run_until_parked();
        cx.executor().advance_clock(COMES);
        settle(cx);
        assert!(has("close-project", window, cx) && !has("save-copy", window, cx));
        press_enter(window, cx);
        assert!(has("close-project", window, cx), "nobody knows the work");
        drop(until_then);
        let start = Instant::now();
        while !has("save-copy", window, cx) {
            assert!(start.elapsed().as_secs() < 60, "the work never came");
            settle(cx);
            std::thread::sleep(Duration::from_millis(5));
        }
        press_enter(window, cx);
        assert!(has("close-project", window, cx), "the question stays");
        assert!(cx.did_prompt_for_new_path(), "Enter saves a copy");
    }

    #[gpui_kit::test]
    fn enter_saves_the_work_of_a_replaced_folder_that_comes_late(cx: &mut TestAppContext) {
        let why = TrustEnded::AnotherFolder;
        press_enter_on_late_work(Why::Ended { why, ran: false }, cx);
    }

    #[gpui_kit::test]
    fn enter_saves_the_work_of_a_moved_project_that_comes_late(cx: &mut TestAppContext) {
        press_enter_on_late_work(Why::Moved, cx);
    }

    /// The disk takes its time, and the person wants to end the app meanwhile. Then it turns out that nothing is lost.
    #[gpui_kit::test]
    fn nobody_says_what_becomes_of_the_work_before_it_is_known(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let folder = game(&["a.bsn"]);
        cx.update(crate::start);
        let root = ProjectRoot::open(folder.path()).unwrap();
        let project = cx.update(|cx| cx.new(|cx| Project::new(root, cx)));
        let scenes = cx.update(|cx| cx.new(OpenScenes::new));
        load(&scenes, &folder, "a.bsn", cx).unwrap();
        let work = scenes.update(cx, OpenScenes::let_go).unwrap();
        let (work, until_then) = work.that_waits();
        let _left = cx.update(|cx| follow(&project, work, cx.focus_handle(), cx).0);
        let says = |cx: &mut TestAppContext| {
            cx.run_until_parked();
            cx.update(|cx| {
                let left = project.read(cx).left_work().unwrap();
                let left = left.read(cx);
                let words = moved(Some(left)).map(SharedString::from);
                (left.can_be_lost(), words.map(String::from))
            })
        };
        assert_eq!(says(cx), (true, None));
        drop(until_then);
        let all_is_safe = "Nothing of its work is lost when you close this window.";
        let start = std::time::Instant::now();
        while says(cx).0 && start.elapsed().as_secs() < 60 {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(says(cx), (false, Some(all_is_safe.to_owned())));
    }

    /// Takes the trust back from a project whose disk takes its time. This app has no folder to keep work in, so what
    /// somebody did in a scene is lost in the end.
    fn stop_trusting_on_a_slow_disk(
        has_work: bool,
        cx: &mut TestAppContext,
    ) -> (
        AnyWindowHandle,
        Entity<Project>,
        async_channel::Sender<()>,
        tempfile::TempDir,
    ) {
        cx.executor().allow_parking();
        let folder = game(&["a.bsn"]);
        cx.update(crate::start);
        cx.update(MainWindow::open).detach();
        cx.run_until_parked();
        let window = cx.windows()[0];
        let root = ProjectRoot::open(folder.path()).unwrap();
        let project = cx.update(|cx| cx.new(|cx| Project::new(root, cx)));
        let scenes = cx.update(|cx| cx.new(OpenScenes::new));
        load(&scenes, &folder, "a.bsn", cx).unwrap();
        if has_work {
            work(&scenes, "a.bsn", cx);
        }
        let left = scenes.update(cx, OpenScenes::let_go);
        let (left, until_then) = left.map(LeftWork::that_waits).unwrap();
        cx.update_window(window, |_, window, cx| {
            ask(&project, Why::Wanted, Some(left), window, cx);
        })
        .unwrap();
        (window, project, until_then, folder)
    }

    fn pass(time: Duration, cx: &TestAppContext) {
        cx.run_until_parked();
        cx.executor().advance_clock(time);
        cx.run_until_parked();
    }

    fn asks(window: AnyWindowHandle, cx: &mut TestAppContext) -> bool {
        let asks = cx.update_window(window, |_, window, cx| window.has_active_dialog(cx));
        asks.unwrap()
    }

    /// Returns whether the project closed since then.
    fn close(
        project: &Entity<Project>,
        window: AnyWindowHandle,
        cx: &mut TestAppContext,
    ) -> Rc<Cell<bool>> {
        let is_closed = Rc::new(Cell::new(false));
        let tells = Rc::clone(&is_closed);
        cx.update_window(window, |_, window, cx| {
            let then = move |_: &mut _, _: &mut _| tells.set(true);
            unsaved::ask(project, Closes::Project, window, cx, then);
        })
        .unwrap();
        is_closed
    }

    fn wait(what: &str, cx: &mut TestAppContext, is_so: impl Fn(&mut TestAppContext) -> bool) {
        let start = Instant::now();
        while !is_so(cx) {
            assert!(
                start.elapsed() < Duration::from_secs(60),
                "{what} never comes"
            );
            std::thread::sleep(Duration::from_millis(5));
            cx.run_until_parked();
        }
    }

    /// The work is safe a moment later. Whoever closes the project before that gets what they want then.
    #[gpui_kit::test]
    fn work_that_is_only_late_brings_no_question_and_the_project_closes(cx: &mut TestAppContext) {
        let (window, project, until_then, _folder) = stop_trusting_on_a_slow_disk(false, cx);
        pass(COMES * 5, cx);
        assert!(!asks(window, cx), "nobody has to do something");
        let closed = close(&project, window, cx);
        pass(COMES / 2, cx);
        assert!(!closed.get(), "the work is not written yet");
        drop(until_then);
        wait("the end", cx, |_| closed.get());
        assert!(!asks(window, cx));
    }

    /// Somebody closes the project, and then wants the app to end before the first one happened.
    #[gpui_kit::test]
    fn the_last_wish_counts_while_the_work_is_late(cx: &mut TestAppContext) {
        let (window, project, until_then, _folder) = stop_trusting_on_a_slow_disk(false, cx);
        let first = close(&project, window, cx);
        pass(COMES / 2, cx);
        let last = close(&project, window, cx);
        drop(until_then);
        wait("the end", cx, |_| last.get());
        assert!(!first.get(), "it would close the window of the last one");
    }

    /// The writing fails long after the trust ended, while the person works in another window.
    #[gpui_kit::test]
    fn work_that_cannot_be_kept_brings_the_question_however_late(cx: &mut TestAppContext) {
        for closes in [false, true] {
            let mut app = cx.new_app();
            let cx = &mut app;
            let (window, project, until_then, _folder) = stop_trusting_on_a_slow_disk(true, cx);
            pass(COMES * 5, cx);
            assert!(!asks(window, cx));
            cx.update(MainWindow::open).detach();
            cx.run_until_parked();
            let closed = closes.then(|| close(&project, window, cx));
            drop(until_then);
            wait("the question", cx, |cx| asks(window, cx));
            pass(COMES * 2, cx);
            assert!(
                !closed.is_some_and(|closed| closed.get()),
                "the work would go"
            );
            let left = project.read_with(cx, |project, _| project.left_work());
            let can_be_lost = left.unwrap().read_with(cx, |left, _| left.can_be_lost());
            assert!(can_be_lost, "the question is about it");
            cx.quit();
        }
    }

    /// A disk that says nothing holds nobody without a word.
    #[gpui_kit::test]
    fn who_leaves_before_the_work_is_known_is_asked_when_it_takes_too_long(
        cx: &mut TestAppContext,
    ) {
        let (window, project, until_then, _folder) = stop_trusting_on_a_slow_disk(false, cx);
        let closed = close(&project, window, cx);
        pass(COMES * 2, cx);
        assert!(asks(window, cx) && !closed.get());
        press_enter(window, cx);
        assert!(asks(window, cx) && !closed.get(), "nobody knows the work");
        drop(until_then);
        let left = |cx: &mut TestAppContext| {
            let left = project.read_with(cx, |project, _| project.left_work());
            left.unwrap()
        };
        wait("the answer", cx, |cx| {
            let left = left(cx);
            left.read_with(cx, |left, _| !left.can_be_lost())
        });
        assert!(asks(window, cx), "nothing goes under the pointer");
        let closed = close(&project, window, cx);
        wait("the end", cx, |_| closed.get());
    }
}
