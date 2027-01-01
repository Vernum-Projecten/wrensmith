// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The orderly end of the app.
//!
//! GPUI calls [`end`] for every such end: Quit in the menu, the last window, Quit in the Dock, and log out or
//! shutdown. macOS reports the last three with `applicationWillTerminate`, Windows with
//! `WM_ENDSESSION`, and Linux with a signal or the loss of its display server.

use std::path::PathBuf;
use std::process;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{App, Global};
use wrensmith_desktop::logs::Logs;
use wrensmith_desktop::run::Run;
use wrensmith_desktop::start::First;
use wrensmith_update::Next;

use super::{again, later, parts};
use crate::scenes::open::write_the_rest;
use crate::window::places;
use crate::{layouts, preferences, tasks, tools, updates};

/// How long the end waits for the last choices to be saved and for programs to end. Windows
/// gives an app five seconds at shutdown.
const LAST_WORK: Duration = Duration::from_secs(3);

/// How long a failed run waits for its log.
const LAST_LINES: Duration = Duration::from_secs(1);

/// What has to live as long as the app.
#[derive(Default)]
pub(super) struct Kept {
    pub(super) first: Option<First>,
    pub(super) run: Option<Arc<Run>>,
    pub(super) logs: Option<Logs>,
    /// Where the projects stand that open again after a restart.
    pub(super) again: Option<PathBuf>,
}

impl Global for Kept {}

pub(super) fn connect(kept: Kept, cx: &mut App) {
    cx.set_global(kept);
    cx.on_app_quit(|cx| {
        let _nothing_starts = end(Ending::Wanted, cx);
        async {}
    })
    .detach();
}

/// Why the app ends.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Ending {
    /// A person or the system asked for it.
    Wanted,
    /// A person wants the new version that is ready.
    Restart,
    /// The app cannot go on, so the next start has to tell about it.
    Failed,
}

/// Saves what is left and notes how this run ends. A second call does nothing. Returns the program to start
/// after this one, which is only there for [`Ending::Restart`].
///
/// The process can be gone right after GPUI calls this, so it finishes everything itself.
pub(super) fn end(ending: Ending, cx: &mut App) -> Option<PathBuf> {
    if !cx.has_global::<Kept>() {
        return None;
    }
    let Kept {
        first,
        run,
        logs,
        again,
    } = cx.remove_global::<Kept>();
    let again = again.filter(|_| ending == Ending::Restart);
    let scenes = write_the_rest(cx);
    let last = [
        preferences::save_the_rest(cx),
        places::save_the_rest(cx),
        layouts::save_the_rest(cx),
        tools::end_all(cx),
        again.and_then(|file| again::save_the_open_ones(file, cx)),
    ];
    // All begin now, each on its own thread, so a slow disk holds up only what needs it. The background threads of
    // GPUI can all be busy, so none of them has a part in this.
    let last = last.into_iter().flatten();
    let last: Vec<_> = last
        .map(|work| tasks::begin("the last work", work, cx))
        .collect();
    let saved = cx
        .foreground_executor()
        .block_with_timeout(LAST_WORK, async {
            // This waits for the slowest one only.
            for work in last {
                work.await;
            }
            scenes.done().await;
        });
    if saved.is_err() {
        tracing::warn!("the last work was not finished in time");
    }
    // Nothing of the app runs any more. At the end of a session there is no time for it. macOS asks in the same way
    // for Quit in the Dock, and `applicationWillTerminate` does not say which one it is. The update window says so.
    let is_wanted = matches!(cx.try_global(), Some(Quitting::Person));
    let next = match ending {
        Ending::Restart => Some(Next::StartAgain),
        Ending::Wanted => is_wanted.then_some(Next::End),
        Ending::Failed => None,
    };
    let starts = next.and_then(|next| updates::put_in_place(next, cx));
    let gone_work = scenes.lost();
    if let Some(run) = run.as_ref().filter(|_| !gone_work.is_empty())
        && let Err(error) = run.note_lost_work(&gone_work)
    {
        tracing::warn!(%error, "the next start cannot name the scenes with lost work");
    }
    let noted = match run {
        Some(run) if ending == Ending::Failed => {
            run.fail();
            Ok(())
        }
        Some(run) if !gone_work.is_empty() => run.end_with_lost_work(),
        Some(run) if parts::has_untold(cx) => run.end_with_problem(),
        Some(run) => run.end(),
        None => Ok(()),
    };
    if let Err(error) = noted {
        tracing::warn!(%error, "the next start will call this a crash");
    }
    tracing::info!("the app ends");
    // A start that comes now becomes the first, and reads what was just saved.
    drop(first);
    // This writes the last lines.
    drop(logs);
    starts
}

/// Someone asked for the end, and GPUI did not get to it yet.
pub(super) enum Quitting {
    /// A person, who then gets the version that is ready.
    Person,
    /// The system, which gives the app only a moment. The version that is ready waits for the next end.
    #[cfg(unix)]
    System,
}

impl Global for Quitting {}

/// Ends the app in an orderly way, soon after this returns, because a person wants that.
pub(crate) fn quit(cx: &mut App) {
    cx.set_global(Quitting::Person);
    cx.quit();
}

/// Does the same for a signal of the system, such as at the end of a session.
#[cfg(unix)]
pub(super) fn quit_for_the_system(cx: &mut App) {
    cx.set_global(Quitting::System);
    cx.quit();
}

/// Ends the app, puts the version that is ready in its place, and starts it.
pub(crate) fn restart(cx: &mut App) {
    cx.set_global(Quitting::Person);
    later::allow_the_next_one_to_come_forward();
    // Only the updater knows where the app stands, which an AppImage does not say itself. On Windows its
    // script starts the new version.
    if let Some(program) = end(Ending::Restart, cx) {
        cx.set_restart_path(program);
        #[expect(
            clippy::disallowed_methods,
            reason = "the new app has to outlive this one, and everything that `wrensmith_process` starts ends with it"
        )]
        cx.restart();
    } else {
        cx.quit();
    }
}

/// Whether the app is about to end, so that nothing new may begin in it.
pub(crate) fn is_quitting(cx: &App) -> bool {
    cx.has_global::<Quitting>()
}

/// Does everything that an end needs, for a run that failed, and says whether it has a log. The
/// process goes on, so that it can tell the person. The next start tells it too.
pub(crate) fn fail(cx: &mut App) -> bool {
    let kept = cx.try_global::<Kept>();
    let logs = kept.and_then(|kept| kept.logs.as_ref());
    let has_log = logs.is_some_and(|logs| logs.is_saved(LAST_LINES));
    let _nothing_starts = end(Ending::Failed, cx);
    has_log
}

/// Ends the process as failed, with a code that a person or script can see.
#[expect(
    clippy::exit,
    reason = "quitting would report success on macOS, whatever happened"
)]
pub(crate) fn quit_with(code: i32, cx: &mut App) -> ! {
    let _nothing_starts = end(Ending::Failed, cx);
    process::exit(code)
}
