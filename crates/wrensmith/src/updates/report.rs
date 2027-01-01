// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the list of background work says about an update (DSK-10).

use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::{Context, SharedString};
use wrensmith_update::{Offer, Problem, State, Step};

use super::{Updating, window, words};
use crate::language::Text;
use crate::messages::{self, Words};
use crate::work::{Begin, End, Now, Running, Way};

impl Updating {
    /// Brings the list up to date. Call it when anything about new versions changed.
    pub(super) fn report(&mut self, cx: &mut Context<Self>) {
        let (offer, now) = match &self.state {
            State::Downloading { offer, amount } => {
                let amount = *amount;
                let now = Now {
                    step: Rc::new(move || words::done_of(amount)),
                    percent: words::percent(amount).map(f32::from),
                    can_stop: true,
                };
                (offer, now)
            }
            State::Preparing(offer) => {
                let now = Now {
                    step: messages::words(Text::new("work.update.preparing")),
                    percent: None,
                    // It ends by itself within a limit, and changes nothing that the person has.
                    can_stop: false,
                };
                (offer, now)
            }
            _ => {
                if let Some(report) = self.report.take() {
                    report.end(self.ended(cx), cx);
                }
                return;
            }
        };
        if let Some(report) = &self.report {
            report.tell(now, cx);
        } else {
            let begin = begins(offer, cx);
            self.report = Some(Running::begin(begin, now, cx));
        }
    }

    fn ended(&self, cx: &Context<Self>) -> End {
        match &self.state {
            State::Ready(offer) => End::Done {
                title: about(offer, |version| {
                    Text::new("updates.ready.title").with(&[("version", version)])
                }),
            },
            State::Failed {
                problem,
                offer,
                step,
            } => {
                let title = match offer {
                    Some(offer) => {
                        let failed = if *step == Step::Download {
                            Text::new("work.update.not_downloaded")
                        } else {
                            Text::new("work.update.not_installed")
                        };
                        about(offer, move |version| failed.with(&[("version", version)]))
                    }
                    None => messages::words(Text::new("updates.problem.title")),
                };
                End::Failed {
                    title,
                    why: why(problem, offer.as_ref()),
                    way: way(problem, cx),
                }
            }
            _ => End::Stopped,
        }
    }
}

fn begins(offer: &Arc<Offer>, cx: &Context<Updating>) -> Begin {
    let updating = cx.weak_entity();
    let stopped = messages::words(Text::new("work.update.stopped"));
    Begin {
        title: about(offer, |version| {
            Text::new("work.update.title").with(&[("version", version)])
        }),
        // Nobody but a person stops a download.
        stopped_by_person: Rc::clone(&stopped),
        stopped,
        of: None,
        told_in: None,
        stop: Rc::new(move |cx| {
            // Fails when the app ends.
            drop(updating.update(cx, |updating, _| updating.act(|it| it.stop())));
        }),
    }
}

/// Makes words with the version, which follow the language.
fn about(offer: &Offer, says: impl Fn(&str) -> SharedString + 'static) -> Words {
    let version = offer.version.to_string();
    Rc::new(move || says(&version))
}

fn why(problem: &Arc<Problem>, offer: Option<&Arc<Offer>>) -> Words {
    let (problem, offer) = (Arc::clone(problem), offer.cloned());
    Rc::new(move || {
        if words::about_a_folder(&problem).is_some() {
            Text::new("work.update.folder").into()
        } else {
            words::problem(&problem, offer.as_deref())
        }
    })
}

/// Tries again when that can help by itself. The window has more to say about everything else.
fn way(problem: &Problem, cx: &Context<Updating>) -> Way {
    let updating = cx.weak_entity();
    let now = updating.clone();
    match problem {
        Problem::NoAnswer(_)
        | Problem::DiskFull(_)
        | Problem::NotWhole(_)
        | Problem::TooSlow(_)
        | Problem::AnotherInstallation(_) => Way {
            name: Text::new("updates.try_again"),
            act: Rc::new(move |cx| {
                // Fails when the app ends.
                drop(updating.update(cx, |updating, _| updating.act(|it| it.download())));
            }),
            // A later try can be on its way or done, and then this one is over.
            can_help: Rc::new(move |cx| {
                now.upgrade().is_some_and(|updating| {
                    matches!(
                        updating.read(cx).state,
                        State::Offered(_)
                            | State::Declined(_)
                            | State::Failed { offer: Some(_), .. }
                    )
                })
            }),
        },
        _ => Way::to(Text::new("work.show"), Rc::new(|cx| cx.defer(window::show))),
    }
}
