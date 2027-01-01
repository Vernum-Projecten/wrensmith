// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The long work of the app in one list, for all windows (DSK-10).
//!
//! Whoever does the work keeps a [`Running`] as long as it goes on. When that is dropped, the work is
//! over and stands under the finished ones, also when a window closed in the middle of it.

#[cfg(test)]
mod tests;
mod view;
mod words;

use std::collections::VecDeque;
use std::time::{Duration, Instant, SystemTime};

use gpui_kit::{
    AnyWindowHandle, App, AppContext, Context, Entity, Global, SharedString, WeakEntity, actions,
};
use view::InTheBar;

use crate::language::Text;
use crate::menus::{MenuName, Menus, Place};
use crate::messages::{Act, Words};

pub(crate) use view::add as add_button;

actions!(
    wrensmith,
    [
        /// Opens the list of background work.
        ShowBackgroundWork,
    ]
);

pub(crate) fn add_items(menus: &mut Menus) {
    menus.item(
        Place(MenuName::Window, 20, 10),
        Text::new("work.title"),
        ShowBackgroundWork,
    );
}

pub(crate) fn connect(cx: &mut App) {
    cx.on_action(|_: &ShowBackgroundWork, cx| view::show(cx));
}

/// So much finished work is kept, the newest first.
const MOST_FINISHED: usize = 100;

/// From here on a person wonders what the app does. Work that is often done at once only comes into the list then.
pub(crate) const LATE: Duration = Duration::from_secs(3);

/// What a person sees of work that begins.
pub(crate) struct Begin {
    pub(crate) title: Words,
    /// The title when a person stopped it.
    pub(crate) stopped_by_person: Words,
    /// The title when something else ended it, such as a window that closed.
    pub(crate) stopped: Words,
    /// The name of the project that it belongs to.
    pub(crate) of: Option<SharedString>,
    /// Asks the work to end. It tells by itself when it did.
    pub(crate) stop: Act,
}

/// How far work is.
pub(crate) struct Now {
    /// What it does.
    pub(crate) step: Words,
    /// How much is done, from 0 to 100, or nothing while nobody knows.
    pub(crate) percent: Option<f32>,
    /// Whether a person can stop it in this step.
    pub(crate) can_stop: bool,
}

/// How work ended.
pub(crate) enum End {
    Done {
        title: Words,
    },
    Stopped,
    Failed {
        title: Words,
        /// What went wrong and what helps.
        why: Words,
        /// The one button that helps, with its name.
        way: (Text, Act),
    },
}

/// Work that goes on.
pub(crate) struct Job {
    begin: Begin,
    is_listed: bool,
    since: Instant,
    now: Now,
    is_stopping: bool,
    end: Option<End>,
}

/// Work that ended.
pub(crate) struct Finished {
    pub(crate) title: Words,
    pub(crate) of: Option<SharedString>,
    pub(crate) end: End,
    /// How long it took.
    pub(crate) took: Duration,
    pub(crate) at: SystemTime,
}

/// All work of the app.
#[derive(Default)]
pub(crate) struct Work {
    /// In the order in which it began.
    running: Vec<WeakEntity<Job>>,
    finished: VecDeque<Finished>,
    /// So many failures came since somebody looked at the list.
    unseen: usize,
    /// The last thing that began or ended, and how many there were.
    news: (u64, Option<News>),
    /// The button in each main window. The newest window is the last one.
    buttons: Vec<(AnyWindowHandle, WeakEntity<InTheBar>)>,
}

/// A title, and the project that it belongs to.
type News = (Words, Option<SharedString>);

/// What the button for the list says.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Says {
    Nothing,
    Running(usize),
    /// Nothing runs, and nobody saw yet that this much failed.
    Failed(usize),
}

struct TheWork(Entity<Work>);

impl Global for TheWork {}

/// Returns the one list.
pub(crate) fn the(cx: &mut App) -> Entity<Work> {
    if let Some(TheWork(work)) = cx.try_global::<TheWork>() {
        return work.clone();
    }
    let work = cx.new(|_| Work::default());
    cx.set_global(TheWork(work.clone()));
    work
}

/// Keeps work in the list as running.
#[must_use = "the work is over when this is dropped"]
pub(crate) struct Running(Entity<Job>);

impl Running {
    /// Puts work in the list.
    pub(crate) fn begin(begin: Begin, now: Now, cx: &mut App) -> Self {
        let running = Self::unlisted(begin, now, cx);
        the(cx).update(cx, |work, cx| work.add(&running.0, cx));
        running
    }

    /// Puts work in the list when it still goes on after a while. What is done before that leaves no trace.
    pub(crate) fn begin_unseen(begin: Begin, now: Now, cx: &mut App) -> Self {
        let running = Self::unlisted(begin, now, cx);
        let (job, work) = (running.0.downgrade(), the(cx).downgrade());
        cx.spawn(async move |cx| {
            cx.background_executor().timer(LATE).await;
            // Fails when the app ended meanwhile.
            drop(work.update(cx, |work, cx| {
                // Somebody can have put it there already.
                if let Some(job) = job.upgrade().filter(|job| !job.read(cx).is_listed) {
                    work.add(&job, cx);
                }
            }));
        })
        .detach();
        running
    }

    fn unlisted(begin: Begin, now: Now, cx: &mut App) -> Self {
        let since = cx.background_executor().now();
        Self(cx.new(|_| Job {
            begin,
            is_listed: false,
            since,
            now,
            is_stopping: false,
            end: None,
        }))
    }

    /// Whether a person can see it in the list.
    pub(crate) fn is_listed(&self, cx: &App) -> bool {
        self.0.read(cx).is_listed
    }

    /// Puts it in the list now, such as a failure that nobody else tells.
    pub(crate) fn list(&self, cx: &mut App) {
        if !self.is_listed(cx) {
            the(cx).update(cx, |work, cx| work.add(&self.0, cx));
        }
    }

    /// Says how far the work is.
    pub(crate) fn tell(&self, now: Now, cx: &mut App) {
        self.0.update(cx, |job, cx| {
            job.now = now;
            cx.notify();
        });
    }

    /// Says that the work was asked to stop and still ends its programs.
    pub(crate) fn stopping(&self, cx: &mut App) {
        self.0.update(cx, |job, cx| {
            job.is_stopping = true;
            cx.notify();
        });
    }

    /// Says how the work ended. Without this it was stopped.
    pub(crate) fn end(self, end: End, cx: &mut App) {
        self.0.update(cx, |job, _| job.end = Some(end));
    }
}

impl Job {
    pub(crate) const fn begin(&self) -> &Begin {
        &self.begin
    }

    pub(crate) const fn since(&self) -> Instant {
        self.since
    }

    pub(crate) const fn now(&self) -> &Now {
        &self.now
    }

    pub(crate) const fn is_stopping(&self) -> bool {
        self.is_stopping
    }
}

impl Work {
    fn add(&mut self, job: &Entity<Job>, cx: &mut Context<Self>) {
        job.update(cx, |job, _| job.is_listed = true);
        self.running.push(job.downgrade());
        let begin = &job.read(cx).begin;
        self.tell((begin.title.clone(), begin.of.clone()));
        cx.observe(job, |_, _, cx| cx.notify()).detach();
        let id = job.entity_id();
        cx.observe_release(job, move |this, job, cx| {
            this.running.retain(|running| running.entity_id() != id);
            this.finish(job, cx.background_executor().now());
            cx.notify();
        })
        .detach();
        cx.notify();
    }

    fn finish(&mut self, job: &mut Job, now: Instant) {
        let end = job.end.take().unwrap_or(End::Stopped);
        let title = match &end {
            End::Done { title } | End::Failed { title, .. } => title,
            End::Stopped if job.is_stopping => &job.begin.stopped_by_person,
            End::Stopped => &job.begin.stopped,
        };
        if matches!(end, End::Failed { .. }) {
            self.unseen = self.unseen.saturating_add(1);
        }
        let title = title.clone();
        self.tell((title.clone(), job.begin.of.clone()));
        self.finished.push_front(Finished {
            title,
            of: job.begin.of.clone(),
            took: now.saturating_duration_since(job.since),
            at: SystemTime::now(),
            end,
        });
        self.finished.truncate(MOST_FINISHED);
    }

    /// Returns the work that goes on, the oldest first.
    pub(crate) fn running(&self) -> impl Iterator<Item = Entity<Job>> {
        self.running.iter().filter_map(WeakEntity::upgrade)
    }

    /// Returns the work that ended, the newest first.
    pub(crate) fn finished(&self) -> impl Iterator<Item = &Finished> {
        self.finished.iter()
    }

    fn tell(&mut self, news: News) {
        self.news = (self.news.0.wrapping_add(1), Some(news));
    }

    /// Returns the last thing that began or ended, with a number that is another one for each.
    fn news(&self) -> (u64, SharedString) {
        let (number, news) = &self.news;
        let says = news.as_ref().map(|(title, of)| match of {
            Some(name) => Text::new("work.news").with(&[("name", name), ("title", &title())]),
            None => title(),
        });
        (*number, says.unwrap_or_default())
    }

    pub(crate) fn says(&self) -> Says {
        match (self.running.len(), self.unseen) {
            (0, 0) => Says::Nothing,
            (0, failed) => Says::Failed(failed),
            (running, _) => Says::Running(running),
        }
    }

    /// Call it while somebody looks at the list.
    pub(crate) fn seen(&mut self, cx: &mut Context<Self>) {
        if self.unseen > 0 {
            self.unseen = 0;
            cx.notify();
        }
    }

    /// Takes away what ended. What runs stays.
    pub(crate) fn clear(&mut self, cx: &mut Context<Self>) {
        self.finished.clear();
        self.unseen = 0;
        cx.notify();
    }
}
