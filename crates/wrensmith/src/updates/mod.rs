// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! New versions of the app: looking for one, telling about it, and installing it (Q-7).
//!
//! `wrensmith_update` does the work in the background. The app asks once a day by itself, unless a person
//! turned that off, and each time that a person wants to know.
//!
//! - `updater`: what does the work
//! - `button`: the button in the bar at the bottom, and in the settings
//! - `window`: the window with the changes, and what a person can do
//! - `start`: the help for a person who sees no window at all
//! - `words`: what the app says about a version and about a problem

mod button;
mod notes;
mod report;
mod start;
mod updater;
mod window;
mod words;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use gpui_kit::component::dialog::DialogId;
use gpui_kit::{
    AnyWindowHandle, App, AppContext, AsyncApp, Context, Entity, Global, WeakEntity, actions,
};
use wrensmith_update::{Asked, Keeper, Next, State, Step};

use crate::language::Text;
use crate::menus::{MenuName, Menus, Place};
use crate::preferences::{self, Preferences};
use crate::scenes::unsaved;
use crate::work::Running;
use crate::{tasks, tools};

pub(crate) use button::{add as add_button, update_button};
pub(crate) use start::ThisStart;
pub use updater::{NewUpdater, Tell, Updater};
#[cfg(test)]
pub(crate) use words::named;
pub(crate) use words::{checked, this_version};

actions!(
    wrensmith,
    [
        /// Asks whether there is a new version, and shows the answer.
        CheckForUpdates,
    ]
);

/// How often the app looks whether a day has passed.
const EVERY: Duration = Duration::from_hours(1);

/// What the app knows about new versions. Every window shares it.
pub(crate) struct Updating {
    /// Nothing until the app can start programs, and for good when it cannot.
    updater: Option<Arc<dyn Updater>>,
    opening: Opening,
    state: State,
    /// The app asks by itself.
    may_ask: bool,
    /// Test versions count.
    takes_tests: bool,
    /// The dialog and the window that holds it. Ask [`Updating::is_shown`] whether it is still open.
    shown: Option<(AnyWindowHandle, DialogId)>,
    /// Somebody saw the present state in the window.
    was_seen: bool,
    /// Stands in the list of background work while a version is on its way.
    report: Option<Running>,
}

/// Whether the updater is on its way.
#[derive(Clone, Copy, Eq, PartialEq)]
enum Opening {
    Goes,
    /// A person asked before it was there.
    IsWaitedFor,
    Done,
}

struct TheUpdating(Entity<Updating>);

impl Global for TheUpdating {}

pub(crate) fn add_items(menus: &mut Menus) {
    let place = if menus.is_mac() {
        Place(MenuName::App, 20, 5)
    } else {
        Place(MenuName::Help, 90, 5)
    };
    menus.item(place, Text::new("menu.app.updates"), CheckForUpdates);
}

pub(crate) fn connect(cx: &mut App) {
    cx.on_action(|_: &CheckForUpdates, cx| {
        the(cx).update(cx, Updating::check);
        // A menu acts while the window in front is busy.
        cx.defer(window::show);
    });
}

/// Returns what is known about new versions.
pub(crate) fn the(cx: &mut App) -> Entity<Updating> {
    if let Some(TheUpdating(updating)) = cx.try_global::<TheUpdating>() {
        return updating.clone();
    }
    let updating = cx.new(|_| Updating {
        updater: None,
        opening: Opening::Goes,
        state: State::Unknown,
        may_ask: false,
        takes_tests: false,
        shown: None,
        was_seen: false,
        report: None,
    });
    updating.update(cx, |_, cx| cx.observe_self(Updating::report).detach());
    cx.set_global(TheUpdating(updating.clone()));
    updating
}

/// Gets ready to look for new versions, in the background. Call it after the first window opened.
pub(crate) fn open(cx: &mut App) {
    let updating = the(cx);
    let Some(new) = tools::new_updater(cx) else {
        updating.update(cx, Updating::cannot_open);
        return;
    };
    let programs = tools::programs(cx);
    let (tells, told) = async_channel::unbounded();
    let opening = cx.background_spawn(async move {
        let tell = move |state: &State| {
            // Fails when the app ends.
            drop(tells.try_send(state.clone()));
        };
        let updater = new.open(programs.await?, Box::new(tell));
        Some(updater)
    });
    let hears = updating.update(cx, |_, cx| {
        cx.observe_global::<Preferences>(Updating::settings_changed)
            .detach();
        cx.spawn(async move |this, cx| {
            let opened = opening.await;
            if this.update(cx, |this, cx| this.opened(opened, cx)).is_err() {
                return;
            }
            while let Ok(state) = told.recv().await {
                if this.update(cx, |this, cx| this.hears(state, cx)).is_err() {
                    return;
                }
            }
        })
    });
    let asks = updating.update(cx, |_, cx| {
        cx.spawn(async |this, cx| ask_each_day(this, cx).await)
    });
    tasks::keep(hears, cx);
    tasks::keep(asks, cx);
}

async fn ask_each_day(this: WeakEntity<Updating>, cx: &mut AsyncApp) {
    loop {
        cx.background_executor().timer(EVERY).await;
        if this.update(cx, |this, cx| this.ask_when_due(cx)).is_err() {
            return;
        }
    }
}

impl Updating {
    fn cannot_open(&mut self, cx: &mut Context<Self>) {
        self.opening = Opening::Done;
        cx.notify();
    }

    fn opened(&mut self, opened: Option<Arc<dyn Updater>>, cx: &mut Context<Self>) {
        let is_waited_for = self.opening == Opening::IsWaitedFor;
        self.opening = Opening::Done;
        if let Some(updater) = opened {
            updater.take_test_versions(preferences::current(cx).takes_test_versions());
            self.state = updater.state();
            self.was_seen = false;
            self.updater = Some(updater);
        }
        self.may_ask = preferences::current(cx).looks_for_updates();
        self.takes_tests = preferences::current(cx).takes_test_versions();
        if is_waited_for {
            // A failure that nobody saw keeps its place in the window that is open already.
            self.check(cx);
        } else {
            self.ask_when_due(cx);
        }
        self.note_seen(cx);
        cx.notify();
    }

    fn hears(&mut self, state: State, cx: &mut Context<Self>) {
        // Somebody looks at a version that was taken back since then, so they hear why.
        let is_gone = matches!(state, State::Unknown) && self.state.offer().is_some();
        self.state = state;
        self.was_seen = false;
        self.note_seen(cx);
        if is_gone && self.is_shown(cx) {
            self.check(cx);
        }
        cx.notify();
    }

    fn settings_changed(&mut self, cx: &mut Context<Self>) {
        let (may_ask, takes_tests) = {
            let now = preferences::current(cx);
            (now.looks_for_updates(), now.takes_test_versions())
        };
        if self.may_ask != may_ask || self.takes_tests != takes_tests {
            self.may_ask = may_ask;
            self.takes_tests = takes_tests;
            self.act(|it| it.take_test_versions(takes_tests));
            self.ask_when_due(cx);
        }
    }

    /// Says whether the dialog is open. It also goes with its window, and then nobody closes it.
    fn is_shown(&self, cx: &App) -> bool {
        self.shown
            .is_some_and(|(window, _)| cx.windows().contains(&window))
    }

    /// Notes that somebody sees the present state. The updater then no longer keeps a failure for the next start.
    fn note_seen(&mut self, cx: &App) {
        if self.is_shown(cx) && !self.was_seen {
            self.was_seen = true;
            self.act(|it| it.was_seen());
        }
    }

    /// Says whether a version did not take its place, and nobody knows it.
    const fn has_untold_failure(&self) -> bool {
        let failed = matches!(
            self.state,
            State::Failed {
                step: Step::PutInPlace,
                ..
            }
        );
        failed && !self.was_seen
    }

    /// Asks by itself, at most once a day and only when the person did not turn it off. It never changes a window
    /// that is open.
    fn ask_when_due(&self, cx: &App) {
        let now = SystemTime::now();
        let may_ask = self.may_ask && !self.is_shown(cx) && !self.has_untold_failure();
        if let Some(updater) = self.updater.as_ref().filter(|_| may_ask)
            && updater.is_due(now)
        {
            updater.check(Asked::ByApp, now);
        }
    }

    /// Asks because a person wants to know. The answer always shows, and a failure that nobody knows shows first.
    pub(crate) fn check(&mut self, _: &mut Context<Self>) {
        if self.has_untold_failure() {
            return;
        }
        match &self.updater {
            Some(updater) => updater.check(Asked::ByPerson, SystemTime::now()),
            None if self.opening == Opening::Goes => self.opening = Opening::IsWaitedFor,
            None => {}
        }
    }

    /// Lets the updater do something, when there is one.
    fn act(&self, act: impl FnOnce(&dyn Updater)) {
        if let Some(updater) = &self.updater {
            act(updater.as_ref());
        }
    }

    const fn state(&self) -> &State {
        &self.state
    }

    /// Says whether nothing can look for a new version, which stays so until the next start.
    fn cannot_look(&self) -> bool {
        self.updater.is_none() && self.opening == Opening::Done
    }

    fn keeper(&self) -> Keeper {
        let updater = self.updater.as_ref();
        updater.map_or(Keeper::Elsewhere, |updater| updater.keeper())
    }

    pub(crate) fn last_checked(&self) -> Option<SystemTime> {
        self.updater.as_ref()?.last_checked()
    }
}

/// Installs a version that is ready, which can also be so during a check. Call it when nothing else of the
/// app runs any more.
///
/// Returns the program to start after this one, when a person asked for that.
pub(crate) fn put_in_place(next: Next, cx: &App) -> Option<PathBuf> {
    let updating = cx.try_global::<TheUpdating>()?.0.read(cx);
    let updater = updating.updater.as_ref()?;
    // The next start tells about a problem. Until then the version that runs now starts again.
    let starts = match updater.put_in_place(next) {
        Ok(new) => new,
        Err(_) => updater.installed(),
    };
    starts.filter(|_| next == Next::StartAgain)
}

/// Ends the app, installs the version that is ready, and starts it.
fn restart(cx: &mut App) {
    unsaved::restart(cx);
}
