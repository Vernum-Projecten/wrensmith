// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The second line of each row: whose work it is, how far it is, and when it ended.

use std::time::Duration;

use gpui_kit::SharedString;

use super::{End, Finished, Job};
use crate::language::Text;
use crate::{moments, updates};

/// Describes work that goes on, and has done so for this long.
pub(super) fn going_on(job: &Job, busy: Duration) -> SharedString {
    let of = job.begin().of.as_ref();
    if job.is_stopping() {
        let stopping = Text::new("build.stopping").into();
        return match of {
            Some(name) => sentences(name, &stopping),
            None => stopping,
        };
    }
    let step = with_name(of, &(job.now().step)());
    let busy = match minutes(busy) {
        0 => Text::new("work.seconds").count(busy.as_secs(), &[]),
        minutes => Text::new("build.minutes").count(minutes, &[]),
    };
    sentences(&step, &busy)
}

/// Describes work that ended.
pub(super) fn earlier(one: &Finished, ago: moments::Words) -> SharedString {
    let ago = updates::checked(ago);
    let of = one.of.as_ref();
    match &one.end {
        End::Failed { why, .. } => sentences(&with_name(of, &why()), &ago),
        End::Done { .. } => match of {
            Some(_) => sentences(&with_name(of, &took(one.took)), &ago),
            None => ago,
        },
        End::Stopped => match of {
            Some(name) => sentences(name, &ago),
            None => ago,
        },
    }
}

fn minutes(time: Duration) -> u64 {
    time.as_secs().div_euclid(60)
}

fn took(time: Duration) -> SharedString {
    match minutes(time) {
        0 => Text::new("work.took.seconds").count(time.as_secs(), &[]),
        minutes => Text::new("work.took.minutes").count(minutes, &[]),
    }
}

fn with_name(name: Option<&SharedString>, what: &SharedString) -> SharedString {
    match name {
        Some(name) if what.is_empty() => name.clone(),
        Some(name) => Text::new("work.of").with(&[("name", name), ("what", what)]),
        None => what.clone(),
    }
}

/// Puts two sentences after each other. The first one can have its full stop already.
fn sentences(first: &SharedString, second: &SharedString) -> SharedString {
    let first = first.strip_suffix('.').unwrap_or(first);
    Text::new("work.sentences").with(&[("first", first), ("second", second)])
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;
    use std::time::SystemTime;

    use super::super::Way;
    use super::*;

    fn finished(of: Option<&'static str>, end: End) -> SharedString {
        let one = Finished {
            number: 1,
            title: Rc::new(|| "title".into()),
            of: of.map(Into::into),
            end,
            took: Duration::from_mins(6),
            at: SystemTime::UNIX_EPOCH,
        };
        earlier(&one, moments::Words::MinutesAgo(20))
    }

    #[test]
    fn a_row_says_whose_work_it_was_and_when() {
        let title = || Rc::new(|| "title".into());
        let failed = |why: &'static str| End::Failed {
            title: title(),
            why: Rc::new(move || why.into()),
            way: Way::to(Text::new("work.show"), Rc::new(|_| {})),
        };
        for (of, end, expected) in [
            (
                Some("herd"),
                End::Done { title: title() },
                "herd, in 6 minutes. 20 minutes ago",
            ),
            (None, End::Done { title: title() }, "20 minutes ago"),
            (Some("herd"), End::Stopped, "herd. 20 minutes ago"),
            (None, failed("It is gone."), "It is gone. 20 minutes ago"),
            (
                Some("herd"),
                failed("2 errors. Repair them, and build again."),
                "herd, 2 errors. Repair them, and build again. 20 minutes ago",
            ),
        ] {
            assert_eq!(finished(of, end), expected);
        }
    }
}
