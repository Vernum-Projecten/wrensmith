// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The dialogs of the system in which a person chooses a folder or a file. There is one of each at a time.

use std::collections::BTreeMap;
use std::fmt::Display;
use std::path::PathBuf;
use std::pin::Pin;
use std::time::Duration;

use async_channel::{Receiver, Sender};
use gpui_kit::{AnyWindowHandle, App, Global, PathPromptOptions};

use crate::language::Text;
use crate::{process, tasks};

/// Windows and Linux give a dialog to the window in front. They bring one there a little after they are asked to, and a
/// desktop can refuse it, so this is how often to look and how long to wait each time.
const LOOKS: u32 = 10;
const PAUSE: Duration = Duration::from_millis(50);

/// The system cannot show such a dialog.
#[derive(Debug)]
pub(crate) struct NoDialog;

/// Nothing when the person closed the dialog.
type Answer = Result<Option<PathBuf>, NoDialog>;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Kind {
    Folder,
    File,
    NewFile,
}

/// Opens a dialog and waits for it.
type Shows = Box<dyn FnOnce(&App) -> Pin<Box<dyn Future<Output = Answer>>>>;

/// A dialog while it is open.
struct Dialog {
    /// Who asked, in this order. The last one that still waits gets the answer.
    asks: Vec<Sender<Answer>>,
    /// The window that it belongs to, once that is known.
    window: Option<AnyWindowHandle>,
}

/// The dialogs that are open.
#[derive(Default)]
struct Open(BTreeMap<Kind, Dialog>);

impl Global for Open {}

/// Comes to the front and asks for a folder.
///
/// A dialog that is open comes to the front, and its answer goes to who asked last and still waits. The others hear
/// nothing, and their channels close.
pub(crate) fn ask_for_folder(cx: &mut App) -> Receiver<Answer> {
    ask(
        Kind::Folder,
        for_one(Kind::Folder, Text::new("opening.choose")),
        cx,
    )
}

/// Asks for a file in the same way. The button of the dialog has these words.
pub(crate) fn ask_for_file(button: Text, cx: &mut App) -> Receiver<Answer> {
    ask(Kind::File, for_one(Kind::File, button), cx)
}

/// Asks in the same way where a new file goes. The dialog begins in `folder` with this name, and the system asks before
/// another file is replaced.
pub(crate) fn ask_for_new_file(folder: PathBuf, name: String, cx: &mut App) -> Receiver<Answer> {
    let shows = move |cx: &App| {
        let chosen = cx.prompt_for_new_path(&folder, Some(&name));
        boxed(async move { heard(chosen.await) })
    };
    ask(Kind::NewFile, Box::new(shows), cx)
}

/// Shows the dialog for one folder or one file that is there.
fn for_one(kind: Kind, button: Text) -> Shows {
    Box::new(move |cx| {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: kind == Kind::File,
            directories: kind == Kind::Folder,
            multiple: false,
            prompt: Some(button.into()),
        });
        boxed(async move {
            let first = |all: Option<Vec<PathBuf>>| all.and_then(|all| all.into_iter().next());
            heard(chosen.await.map(|chosen| chosen.map(first)))
        })
    })
}

fn boxed(answer: impl Future<Output = Answer> + 'static) -> Pin<Box<dyn Future<Output = Answer>>> {
    Box::pin(answer)
}

fn heard<E: Display, Gone>(chosen: Result<Result<Option<PathBuf>, E>, Gone>) -> Answer {
    match chosen {
        Ok(Ok(chosen)) => Ok(chosen),
        Ok(Err(error)) => {
            tracing::warn!(%error, "the system shows no dialog for a folder or a file");
            Err(NoDialog)
        }
        // The dialog went away without an answer.
        Err(_) => Ok(None),
    }
}

fn ask(kind: Kind, shows: Shows, cx: &mut App) -> Receiver<Answer> {
    let (asks, answer) = async_channel::bounded(1);
    if let Some(open) = cx.default_global::<Open>().0.get_mut(&kind) {
        open.asks.push(asks);
        let window = open.window;
        show_again(kind, window, cx);
        return answer;
    }
    // The Dock menu asks while another app is in front.
    process::come_forward(cx);
    let dialog = Dialog {
        asks: vec![asks],
        window: None,
    };
    cx.default_global::<Open>().0.insert(kind, dialog);
    let show = move |cx: &mut App| {
        let window = cx.active_window();
        if let Some(open) = cx.default_global::<Open>().0.get_mut(&kind) {
            open.window = window;
        }
        shows(cx)
    };
    let begun = if cx.active_window().is_some() {
        Ok(show(cx))
    } else {
        Err(show)
    };
    let task = cx.spawn(async move |cx| {
        let chosen = match begun {
            Ok(chosen) => chosen,
            Err(show) => {
                for _ in 0..LOOKS {
                    cx.background_executor().timer(PAUSE).await;
                    if cx.update(|cx| cx.active_window().is_some()) {
                        break;
                    }
                }
                cx.update(show)
            }
        };
        let answer = chosen.await;
        let open = cx.update(|cx| cx.default_global::<Open>().0.remove(&kind));
        let mut asked = open.into_iter().flat_map(|open| open.asks).rev();
        // One does not wait any more when the person left the page that asked.
        if let Some(asks) = asked.find(|asks| !asks.is_closed()) {
            drop(asks.try_send(answer));
        }
    });
    tasks::keep(task, cx);
    answer
}

/// Brings the open dialog to the front, with the window that it belongs to. On Linux only the desktop can do more: the
/// dialog is a window of another program there.
#[cfg_attr(
    not(target_os = "macos"),
    expect(unused_variables, reason = "only macOS tells the two kinds apart")
)]
fn show_again(kind: Kind, window: Option<AnyWindowHandle>, cx: &mut App) {
    cx.activate(true);
    match window {
        // Fails when the window closed meanwhile.
        Some(window) => drop(window.update(cx, |_, window, _| window.activate_window())),
        None => process::come_forward(cx),
    }
    // GPUI brings a window to the front in a task too, so these come behind it.
    #[cfg(target_os = "macos")]
    tasks::keep(cx.spawn(async move |_| show_the_panel(kind)), cx);
    #[cfg(windows)]
    tasks::keep(cx.spawn(async |_| show_the_dialogs()), cx);
}

/// Gives the keyboard to the dialogs of this app. Windows disables the window below one, so that window cannot pass the
/// keyboard on.
///
/// <https://learn.microsoft.com/en-us/windows/win32/winmsg/about-window-classes#system-classes> has the name of the
/// class.
#[cfg(windows)]
fn show_the_dialogs() {
    const DIALOG: &str = "#32770";
    let shown = winsafe::EnumWindows(|window| {
        let (_, process) = window.GetWindowThreadProcessId();
        let is_ours = process == std::process::id() && window.IsWindowVisible();
        if is_ours && window.GetClassName().is_ok_and(|class| class == DIALOG) {
            let _is_in_front = window.SetForegroundWindow();
        }
        true
    });
    if let Err(error) = shown {
        tracing::warn!(%error, "the open dialog does not come to the front");
    }
}

/// On macOS the dialog is a window of its own, which can be behind the others.
#[cfg(target_os = "macos")]
fn show_the_panel(kind: Kind) {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSOpenPanel, NSSavePanel};

    // GPUI runs its tasks on the main thread.
    let Some(main) = MainThreadMarker::new() else {
        return;
    };
    for window in NSApplication::sharedApplication(main).windows() {
        let panel = window.downcast_ref::<NSOpenPanel>();
        let is_it = match kind {
            // The panel for what is there is a kind of this one.
            Kind::NewFile => panel.is_none() && window.downcast_ref::<NSSavePanel>().is_some(),
            _ => panel.is_some_and(|it| it.canChooseFiles() == (kind == Kind::File)),
        };
        if is_it && window.isVisible() {
            window.makeKeyAndOrderFront(None);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use gpui_kit::{TestAppContext, VisualTestContext};

    use super::{ask_for_file, ask_for_folder};
    use crate::MainWindow;
    use crate::language::Text;

    #[gpui_kit::test]
    fn there_is_one_dialog_and_who_asked_last_gets_its_answer(cx: &mut TestAppContext) {
        cx.update(crate::start);
        cx.update(MainWindow::open).detach();
        cx.run_until_parked();
        let window = cx.windows()[0];
        let before = cx.update(ask_for_folder);
        VisualTestContext::from_window(window, cx).deactivate_window();
        let last = cx.update(ask_for_folder);
        cx.run_until_parked();
        assert_eq!(cx.update(|cx| cx.active_window()), Some(window));
        cx.simulate_path_prompt_response(|_| Some(vec![PathBuf::from("/srv/herd")]));
        assert!(!cx.did_prompt_for_paths(), "there is a second dialog");
        cx.run_until_parked();
        assert!(before.try_recv().is_err());
        assert_eq!(
            last.try_recv().unwrap().unwrap(),
            Some(PathBuf::from("/srv/herd"))
        );
        // The person asked on a page and left it, and then who asked before gets the answer.
        let (before, left) = (cx.update(ask_for_folder), cx.update(ask_for_folder));
        drop(left);
        cx.run_until_parked();
        cx.simulate_path_prompt_response(|_| Some(vec![PathBuf::from("/srv/herd")]));
        cx.run_until_parked();
        assert!(before.try_recv().unwrap().unwrap().is_some());
        // The next question has a dialog of its own again.
        let next = cx.update(ask_for_folder);
        cx.run_until_parked();
        assert!(cx.did_prompt_for_paths());
        cx.simulate_path_prompt_response(|_| None);
        cx.run_until_parked();
        assert_eq!(next.try_recv().unwrap().unwrap(), None);
    }

    #[gpui_kit::test]
    fn a_file_has_one_dialog_too_and_it_is_another_one(cx: &mut TestAppContext) {
        cx.update(crate::start);
        cx.update(MainWindow::open).detach();
        cx.run_until_parked();
        let ask = |cx: &mut TestAppContext| {
            cx.update(|cx| ask_for_file(Text::new("editor_settings.choose_file"), cx))
        };
        let (git, folder, cargo) = (ask(cx), cx.update(ask_for_folder), ask(cx));
        cx.run_until_parked();
        cx.simulate_path_prompt_response(|options| {
            assert!(options.files && !options.directories);
            Some(vec![PathBuf::from("/srv/cargo")])
        });
        cx.simulate_path_prompt_response(|options| {
            assert!(options.directories && !options.files);
            None
        });
        assert!(!cx.did_prompt_for_paths(), "there is a third dialog");
        cx.run_until_parked();
        assert!(git.try_recv().is_err());
        assert_eq!(
            cargo.try_recv().unwrap().unwrap(),
            Some(PathBuf::from("/srv/cargo"))
        );
        assert_eq!(folder.try_recv().unwrap().unwrap(), None);
    }

    /// Two real dialogs, because the folder dialog is of the same class. They go with the process of this test, which
    /// nextest gives to it alone.
    #[cfg(windows)]
    #[test]
    fn an_open_dialog_of_windows_comes_to_the_front() {
        use std::time::{Duration, Instant};

        use winsafe::prelude::Handle;
        use winsafe::{AtomStr, HWND, co};

        let wait = |what: &str, is_so: &dyn Fn() -> bool| {
            let begun = Instant::now();
            while !is_so() {
                assert!(begun.elapsed() < Duration::from_secs(20), "{what}");
                std::thread::sleep(Duration::from_millis(50));
            }
        };
        let find = |title| {
            let class = AtomStr::from_str("#32770");
            HWND::FindWindow(Some(class), Some(title)).ok().flatten()
        };
        let is_in_front =
            |title| find(title).is_some_and(|it| HWND::GetForegroundWindow() == Some(it));
        for title in ["Wrensmith test, below", "Wrensmith test, above"] {
            std::thread::spawn(move || {
                let flags = co::MB::OK | co::MB::SETFOREGROUND;
                let _answer =
                    HWND::NULL.MessageBox("A test shows this for a moment.", title, flags);
            });
            wait("the dialog is in front", &|| is_in_front(title));
        }
        super::show_the_dialogs();
        wait("the one below is in front", &|| {
            is_in_front("Wrensmith test, below")
        });
    }
}
