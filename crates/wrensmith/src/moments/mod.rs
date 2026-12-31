// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Days and times as the person writes them (ADR 0051). Nothing else in the app writes one.
//!
//! The words change with the time. A view that reads one while it draws is drawn again each minute, and when
//! the person chose another region, clock or language.

use std::time::{Duration, SystemTime};

use gpui_kit::{App, AppContext, Context, Entity, Global, Task};
use jiff::Timestamp;
use jiff::tz::TimeZone;
pub(crate) use wrensmith_moment::{When, Words};
use wrensmith_moment::{Wishes, Writer};

use crate::language::{self, LanguageChanged};
use crate::tasks;

const MINUTE: Duration = Duration::from_mins(1);

/// How the person writes a day and a time, and where.
#[derive(Clone, Debug)]
pub struct Writing {
    /// The region, the clock and the calendar.
    pub wishes: Wishes,
    /// The time zone.
    pub zone: TimeZone,
}

impl Writing {
    /// Asks the system. It can wait for the disk and for the desktop.
    fn of_the_system() -> Self {
        Self {
            wishes: Wishes::of_the_system(),
            zone: TimeZone::system(),
        }
    }
}

impl Default for Writing {
    fn default() -> Self {
        Self {
            wishes: Wishes::default(),
            zone: TimeZone::UTC,
        }
    }
}

/// Writes every day and time of the app.
pub(crate) struct Moments {
    writing: Writing,
    writer: Writer,
    /// Whether the system says how to write. Otherwise it stays as it is.
    asks_the_system: bool,
    asking: Option<Task<()>>,
}

struct TheMoments(Entity<Moments>);

impl Global for TheMoments {}

/// Makes what writes the days. Until [`open`] knows more, it writes them for no region.
pub(crate) fn connect(cx: &mut App) {
    let moments = cx.new(|cx| {
        cx.observe_global::<LanguageChanged>(|this: &mut Moments, cx| {
            this.write_as(this.writing.clone(), cx);
        })
        .detach();
        let writing = Writing::default();
        Moments {
            writer: writer(&writing),
            writing,
            asks_the_system: false,
            asking: None,
        }
    });
    cx.set_global(TheMoments(moments));
}

/// Begins to follow the time, and the system unless this says how to write.
pub(crate) fn open(writing: Option<Writing>, cx: &mut App) {
    let clock = the(cx).update(cx, |this, cx| {
        if let Some(writing) = writing {
            this.write_as(writing, cx);
        } else {
            this.asks_the_system = true;
            this.ask(cx);
        }
        cx.spawn(async |this, cx| {
            loop {
                cx.background_executor().timer(MINUTE).await;
                let ticked = this.update(cx, |this: &mut Moments, cx| {
                    // The person can travel, and the words of every moment get older.
                    this.ask(cx);
                    cx.notify();
                });
                if ticked.is_err() {
                    return;
                }
            }
        })
    });
    tasks::keep(clock, cx);
}

/// Asks the system again, because a person came back and can have changed it.
pub(crate) fn look_again(cx: &mut App) {
    the(cx).update(cx, Moments::ask);
}

/// Returns what tells when the words can be others.
pub(crate) fn the(cx: &App) -> Entity<Moments> {
    cx.global::<TheMoments>().0.clone()
}

/// Says when something was, seen from now.
pub(crate) fn when(then: Timestamp, now: Timestamp, cx: &App) -> When {
    let this = cx.global::<TheMoments>().0.read(cx);
    this.writer.when(then, now, &this.writing.zone)
}

/// Says when something was that has the time of the system, such as a check for a new version.
pub(crate) fn when_by_the_system(then: SystemTime, now: SystemTime, cx: &App) -> When {
    // Only a year after 9999 or before -9999 does not fit.
    let read = |time| Timestamp::try_from(time).unwrap_or_default();
    when(read(then), read(now), cx)
}

/// Writes the day of a moment, with its year.
pub(crate) fn day(then: Timestamp, cx: &App) -> String {
    let this = cx.global::<TheMoments>().0.read(cx);
    this.writer.day(then, &this.writing.zone)
}

fn writer(writing: &Writing) -> Writer {
    Writer::new(&language::current(), &writing.wishes)
}

impl Moments {
    fn write_as(&mut self, writing: Writing, cx: &mut Context<Self>) {
        self.writer = writer(&writing);
        self.writing = writing;
        cx.notify();
    }

    fn ask(&mut self, cx: &mut Context<Self>) {
        if !self.asks_the_system || self.asking.is_some() {
            return;
        }
        let answer = tasks::on_own_thread("days", Writing::of_the_system, cx);
        self.asking = Some(cx.spawn(async move |this, cx| {
            let writing = answer.await;
            // Fails when the app ends.
            drop(this.update(cx, |this, cx| {
                this.asking = None;
                let is_known = this.writing.wishes == writing.wishes;
                if !is_known || this.writing.zone != writing.zone {
                    this.write_as(writing, cx);
                }
            }));
        }));
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui_kit::TestAppContext;
    use jiff::tz::{TimeZone, offset};
    use wrensmith_moment::Wishes;

    use super::{MINUTE, Writing, day, open, the};

    #[gpui_kit::test]
    fn everything_with_a_moment_is_told_each_minute(cx: &mut TestAppContext) {
        cx.update(crate::start);
        let then = "2027-01-30T23:30:00Z".parse().unwrap();
        cx.update(|cx| {
            let writing = Writing {
                wishes: Wishes::like("en-NL").unwrap(),
                zone: TimeZone::fixed(offset(1)),
            };
            open(Some(writing), cx);
            assert_eq!(day(then, cx), "31 January 2027");
        });
        cx.run_until_parked();
        let told = Rc::new(Cell::new(0));
        let count = Rc::clone(&told);
        let _hears = cx.update(|cx| {
            let moments = the(cx);
            cx.observe(&moments, move |_, _| count.set(count.get() + 1))
        });
        for minutes in 1..=3 {
            cx.executor().advance_clock(MINUTE);
            cx.run_until_parked();
            assert_eq!(told.get(), minutes);
        }
    }
}
