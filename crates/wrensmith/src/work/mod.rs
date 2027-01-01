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
use std::rc::Rc;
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

pub(crate) type ToldIn = Rc<dyn Fn(AnyWindowHandle, &mut App) -> bool>;

/// What a person sees of work that begins.
pub(crate) struct Begin {
    pub(crate) title: Words,
    /// The title when a person stopped it.
    pub(crate) stopped_by_person: Words,
    /// The title when something else ended it, such as a window that closed.
    pub(crate) stopped: Words,
    /// The name of the project that it belongs to.
    pub(crate) of: Option<SharedString>,
    /// Whether a window says by itself how the work goes. A screen reader would hear it twice there.
    pub(crate) told_in: Option<ToldIn>,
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
        /// The one button that helps.
        way: Way,
    },
}

/// A button that helps after a failure.
pub(crate) struct Way {
    pub(crate) name: Text,
    pub(crate) act: Act,
    /// Whether it still does something. The work can have gone well at a later try.
    pub(crate) can_help: Rc<dyn Fn(&App) -> bool>,
}

impl Way {
    /// Makes a button that leads to a place, and such a place is always there.
    pub(crate) fn to(name: Text, act: Act) -> Self {
        Self {
            name,
            act,
            can_help: Rc::new(|_| true),
        }
    }
}

/// Work that goes on.
pub(crate) struct Job {
    begin: Begin,
    /// Its number in the list, from the first time that it stood there.
    number: Option<u64>,
    /// Whether it goes on for so long that a person wants to know it.
    is_due: bool,
    /// Whether other work in the list stands for it.
    is_covered: bool,
    since: Instant,
    now: Now,
    is_stopping: bool,
    end: Option<End>,
}

/// Work that ended.
pub(crate) struct Finished {
    /// The number that it had while it ran.
    pub(crate) number: u64,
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
    /// So much work stood in the list until now. The next one gets a number that no other one had.
    count: u64,
    finished: VecDeque<Finished>,
    /// So many failures came since somebody looked at the list.
    unseen: usize,
    /// The last thing that began or ended, and how many there were.
    news: (u64, Option<News>),
    /// The button in each main window. The newest window is the last one.
    buttons: Vec<(AnyWindowHandle, WeakEntity<InTheBar>)>,
}

/// Something that began or ended.
#[derive(Clone)]
struct News {
    title: Words,
    of: Option<SharedString>,
    told_in: Option<ToldIn>,
}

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
        running.list(cx);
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
                if let Some(job) = job.upgrade() {
                    work.becomes_due(&job, cx);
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
            number: None,
            is_due: false,
            is_covered: false,
            since,
            now,
            is_stopping: false,
            end: None,
        }))
    }

    /// Puts it in the list now, such as a failure that nobody else tells.
    pub(crate) fn list(&self, cx: &mut App) {
        the(cx).update(cx, |work, cx| work.becomes_due(&self.0, cx));
    }

    /// Says whether other work in the list stands for this one, such as a build that waits for it. Then it has no line
    /// of its own, also not when it ends.
    pub(crate) fn cover(&self, is_covered: bool, cx: &mut App) {
        if self.0.read(cx).is_covered != is_covered {
            self.0.update(cx, |job, _| job.is_covered = is_covered);
            the(cx).update(cx, |work, cx| work.place(&self.0, cx));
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

impl News {
    /// Returns what a screen reader says about it in this window, or nothing when the window says it by itself.
    fn words_in(&self, window: AnyWindowHandle, cx: &mut App) -> Option<SharedString> {
        if self.told_in.as_ref().is_some_and(|is| is(window, cx)) {
            return None;
        }
        let title = (self.title)();
        Some(match &self.of {
            Some(name) => Text::new("work.news").with(&[("name", name), ("title", &title)]),
            None => title,
        })
    }
}

impl Job {
    /// Returns what tells this work apart from all other work, as long as the app runs.
    pub(crate) fn number(&self) -> u64 {
        self.number.unwrap_or_default()
    }

    const fn belongs_in_the_list(&self) -> bool {
        self.is_due && !self.is_covered
    }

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
    fn becomes_due(&mut self, job: &Entity<Job>, cx: &mut Context<Self>) {
        job.update(cx, |job, _| job.is_due = true);
        self.place(job, cx);
    }

    /// Puts work in the list or takes it out, as it has to be now.
    fn place(&mut self, job: &Entity<Job>, cx: &mut Context<Self>) {
        let id = job.entity_id();
        let is_listed = self.running.iter().any(|one| one.entity_id() == id);
        let belongs = job.read(cx).belongs_in_the_list();
        if is_listed == belongs {
            return;
        }
        cx.notify();
        if !belongs {
            self.running.retain(|running| running.entity_id() != id);
            return;
        }
        self.running.push(job.downgrade());
        // The order is the one in which it began, also for work that was left out for a while.
        self.running
            .sort_by_key(|job| job.upgrade().map(|job| job.read(cx).since));
        let begin = &job.read(cx).begin;
        self.tell(begin.title.clone(), begin);
        if job.read(cx).number.is_some() {
            return;
        }
        self.count = self.count.wrapping_add(1);
        let number = self.count;
        job.update(cx, |job, _| job.number = Some(number));
        cx.observe(job, |_, _, cx| cx.notify()).detach();
        cx.observe_release(job, move |this, job, cx| {
            this.running.retain(|running| running.entity_id() != id);
            if job.belongs_in_the_list() {
                this.finish(job, cx.background_executor().now());
            }
            cx.notify();
        })
        .detach();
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
        self.tell(title.clone(), &job.begin);
        self.finished.push_front(Finished {
            number: job.number(),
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

    fn tell(&mut self, title: Words, begin: &Begin) {
        let news = News {
            title,
            of: begin.of.clone(),
            told_in: begin.told_in.clone(),
        };
        self.news = (self.news.0.wrapping_add(1), Some(news));
    }

    /// Returns the last thing that began or ended, with a number that is another one for each.
    const fn news(&self) -> (u64, Option<&News>) {
        (self.news.0, self.news.1.as_ref())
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
