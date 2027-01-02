// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Starting and ending the app, and the commands that belong to no other part.

mod alert;
mod commands;
mod edit;
mod help;
mod icons;
pub(crate) mod logo;

use std::env;
use std::error::Error;
use std::io;
use std::time::Instant;

use gpui_kit::{App, AppContext, AsyncApp, OperatingSystem, SharedString, Task, application};
use wrensmith_project::{Build, Folders, Surroundings};

use crate::language::Text;
use crate::menus::{self, Menus};
use crate::process::{self, AlreadyOpen, Beginning};
use crate::updates::ThisStart;
use crate::{
    APP_ID, APP_NAME, MainWindow, Outside, about, already_open, assets, computer, editor_settings,
    home, inspector, language, messages, moments, opening, palette, preferences, project, projects,
    scene_tree, scenes, tasks, theme, tools, updates, window, work,
};

pub use icons::Icons;
pub(crate) use icons::OwnIcon;

pub(crate) use help::{OpenLicence, OpenLicences, OpenSource, OpenWebsite};

/// The main window could not be opened.
#[derive(Debug, thiserror::Error)]
#[error("the main window could not be opened")]
pub struct StartError(#[source] pub(crate) Box<dyn Error + Send + Sync>);

/// Starts the app, or hands over to the one that runs already.
///
/// On macOS the system ends the process when the app quits, so nothing after this call can
/// be relied on. An app whose first window cannot be opened would keep running unseen, so
/// it stops the process with an error.
pub fn run() {
    let started = Instant::now();
    // NOTE: no specification governs this: our own design. Without a home folder nothing can
    // be kept, and a message says so.
    let folders = Folders::find(Build::current(), &Surroundings::current()).ok();
    let mut this_start = ThisStart::default();
    let goes_on = || {
        this_start = ThisStart::begin(folders.as_ref());
        this_start.goes_on(folders.as_ref())
    };
    match process::begin_when(folders.as_ref(), env::args_os().skip(1), goes_on) {
        Beginning::HandedOver | Beginning::NotWanted => {}
        Beginning::AlreadyOpen(why) => explain(why, folders, this_start),
        Beginning::First(mut begun) => {
            begun.install();
            tracing::debug!(milliseconds = milliseconds(started), "the files are read");
            let application = application().with_assets(Icons);
            begun.hear_folders(&application);
            application.run(move |cx| {
                start(cx);
                theme::follow(cx);
                add_panels(cx);
                if let Some(folders) = &folders {
                    connect_tools(folders, Outside::usual(folders), cx);
                }
                begun.hear_signals(cx);
                begun.connect(cx);
                let opening = MainWindow::open(cx);
                or_stop(opening, started, this_start, cx);
            });
        }
    }
}

/// Opens the first window with the files in the given folders, inside a GPUI app that has
/// called [`start`].
///
/// It leaves out what belongs to the whole process, which is the log and the signals. Pictures
/// and checks use it with a temporary folder.
pub fn open_in(folders: &Folders, cx: &mut App) {
    begin_in(folders, None, cx);
}

/// Does the same as [`open_in`] on a computer of the caller: which programs there are, and
/// where the app looks for them.
///
/// An error stands for a system that does not say where the app is. The program file in it has
/// to begin with
/// [`stand_when_asked`](wrensmith_process::guard::stand_when_asked), as the app does.
pub fn open_with(folders: &Folders, outside: io::Result<Outside>, cx: &mut App) {
    begin_in(folders, Some(outside), cx);
}

fn begin_in(folders: &Folders, outside: Option<io::Result<Outside>>, cx: &mut App) {
    match process::begin(Some(folders), []) {
        Beginning::HandedOver | Beginning::NotWanted => {}
        Beginning::AlreadyOpen(why) => already_open::open(why, cx).detach(),
        Beginning::First(begun) => {
            add_panels(cx);
            if let Some(outside) = outside {
                connect_tools(folders, outside, cx);
            }
            begun.connect(cx);
            MainWindow::open(cx).detach();
        }
    }
}

/// Lets the app start other programs, which it does after the first window.
fn connect_tools(folders: &Folders, outside: io::Result<Outside>, cx: &mut App) {
    match outside {
        Ok(outside) => {
            moments::open(outside.writing.clone(), cx);
            tools::connect(folders, outside, cx);
        }
        Err(error) => tools::cannot_connect(&error, cx),
    }
}

/// Says that the app is open already, in the look that the person chose.
fn explain(why: AlreadyOpen, folders: Option<Folders>, this_start: ThisStart) {
    let started = Instant::now();
    let before = folders.map(|folders| preferences::Before::read(&folders));
    application().with_assets(Icons).run(move |cx| {
        start(cx);
        if let Some(before) = before {
            preferences::show(&before, cx);
        }
        let opening = already_open::open(why, cx);
        or_stop(opening, started, this_start, cx);
    });
}

/// Stops the process when its first window does not open.
fn or_stop(
    opening: Task<Result<(), StartError>>,
    started: Instant,
    this_start: ThisStart,
    cx: &mut App,
) {
    let task = cx.spawn(async move |cx| match opening.await {
        Ok(()) => {
            tracing::info!(
                milliseconds = milliseconds(started),
                "the first window is open"
            );
            // It waits for the disk.
            cx.background_spawn(async move { this_start.opened() })
                .await;
        }
        Err(error) => stop(&error, cx).await,
    });
    tasks::keep(task, cx);
}

fn milliseconds(since: Instant) -> u64 {
    u64::try_from(since.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// Says that there is no window, and ends the process as a failed run.
#[expect(
    clippy::print_stderr,
    reason = "there is no window to show the error in"
)]
async fn stop(error: &StartError, cx: &mut AsyncApp) -> ! {
    match error.source() {
        Some(cause) => eprintln!("{error}: {cause}"),
        None => eprintln!("{error}"),
    }
    let cause = error.source().map_or_default(ToString::to_string);
    tracing::error!(%error, cause, "the app stops");
    let has_log = cx.update(process::fail);
    let title = SharedString::from(Text::new("cannot_start.title"));
    let text = what_to_do(has_log);
    // The app is not borrowed here, because the box keeps handling events of the system.
    alert::show(&title, &text, cx).await;
    cx.update(|cx| process::quit_with(1, cx))
}

/// Returns what helps against a window that does not open. It names a log only when there is one.
fn what_to_do(has_log: bool) -> String {
    let advice = SharedString::from(Text::new("cannot_start.text"));
    if has_log {
        format!(
            "{advice}\n\n{}",
            SharedString::from(Text::new("stopped.log"))
        )
    } else {
        advice.into()
    }
}

/// Prepares everything that a window needs, and shows the menus.
pub fn start(cx: &mut App) {
    cx.set_app_identity(APP_ID, APP_NAME);
    language::connect(cx);
    gpui_kit::init(cx);
    moments::connect(cx);
    theme::connect(cx);
    window::connect(cx);
    about::connect(cx);
    editor_settings::connect(cx);
    commands::connect(cx);
    help::connect(cx);
    home::connect(cx);
    projects::hear_commands(cx);
    opening::connect(cx);
    computer::connect(cx);
    updates::connect(cx);
    work::connect(cx);
    menus::add(cx, add_items);
    cx.on_window_closed(|cx, _| {
        // The windows beside the editor alone do not keep the app running.
        let mut open = cx.windows().into_iter();
        if open.all(|window| window::single::is_one(window.window_id(), cx)) {
            process::quit(cx);
        } else {
            messages::look_for_a_place(cx);
            opening::look_for_a_window(cx);
        }
    })
    .detach();
}

/// Adds the panels that the app has from the start. The window of each project shows them.
fn add_panels(cx: &mut App) {
    project::add_panels(cx);
    scenes::add_panels(cx);
    assets::add_panels(cx);
    scene_tree::add_panels(cx);
    inspector::add_panels(cx);
    updates::add_button(cx);
    work::add_button(cx);
}

/// Adds the items of every feature that the app has from the start.
pub fn add_items(menus: &mut Menus) {
    commands::add_items(menus);
    edit::add_items(menus);
    scenes::tools::add_items(menus);
    scenes::things::add_items(menus);
    scene_tree::commands::add_items(menus);
    assets::commands::add_items(menus);
    theme::add_items(menus);
    window::add_items(menus);
    help::add_items(menus);
    about::add_items(menus);
    editor_settings::add_items(menus);
    messages::add_items(menus);
    already_open::add_items(menus);
    palette::add_items(menus);
    home::add_items(menus);
    opening::add_items(menus);
    projects::add_items(menus);
    project::add_items(menus);
    scenes::commands::add_items(menus);
    scenes::add::add_items(menus);
    scenes::parts::add_items(menus);
    inspector::add_items(menus);
    scenes::manage::add_items(menus);
    computer::add_items(menus);
    updates::add_items(menus);
    work::add_items(menus);
}

/// Whether a command that this system does not have is there on macOS.
pub(crate) fn is_only_on_macos(command: &str) -> bool {
    let mut menus = Menus::new(OperatingSystem::Mac);
    add_items(&mut menus);
    menus.can_have_keys(command)
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use gpui_kit::{Task, TestAppContext};

    use super::{or_stop, what_to_do};
    use crate::process::tests::folders;
    use crate::updates::ThisStart;

    /// Otherwise the third good start would ask whether the person needs help.
    #[gpui_kit::test]
    fn a_window_sets_the_count_of_the_starts_back(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let around = tempfile::tempdir().unwrap();
        let folders = folders(around.path());
        let begin = || ThisStart::begin(Some(&folders));
        for _ in 0..3 {
            let start = begin();
            assert!(start.goes_on_without_help());
            cx.update(|cx| or_stop(Task::ready(Ok(())), Instant::now(), start, cx));
            cx.run_until_parked();
        }
        // Without a window it is another thing.
        drop(begin());
        drop(begin());
        assert!(!begin().goes_on_without_help());
    }

    #[test]
    fn a_failed_start_names_a_log_only_when_there_is_one() {
        assert!(what_to_do(true).contains("A log was saved"));
        assert!(!what_to_do(false).contains("log"));
    }
}
