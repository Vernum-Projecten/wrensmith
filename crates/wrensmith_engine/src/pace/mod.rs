// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The main loop: when Bevy works, when it draws and when it rests.
//!
//! Bevy's own loops do not fit. `ScheduleRunnerPlugin` always works, sleeps too long and hears
//! nothing meanwhile, and the loop of `bevy_winit` needs a window. This one follows the rules of
//! `bevy_winit` for a desktop app: it works after a message, while something moves, and now and
//! then.

mod breakage;
mod clock;
mod redraw;
mod still;
#[cfg(test)]
pub(crate) mod tests;

use std::time::{Duration, Instant};

use bevy::app::{App, Plugin};
use bevy::ecs::change_detection::DetectChangesMut as _;
use bevy::render::RenderApp;
use wrensmith_link::engine::{FromApp, Gone, Link};
use wrensmith_link::message::{Asked, Done, Event, ReasonCode};

use crate::picture::Outlook;
use crate::questions::Questions;
use crate::scene::{Files, Problems, Scenes};
use crate::select::Selected;
use crate::start::CardWatch;
use crate::trouble::Trouble;
use crate::view::View;
use crate::{disk, input, picture, questions, view};
pub(crate) use breakage::Breakage;
use clock::Clock;
pub(crate) use redraw::Redraw;
use still::Still;
use tracing::{Level, debug, enabled};

/// How long the engine may work on scenes before the app takes it for one that hangs. The largest
/// edits of the largest scenes stay far below.
const LONGEST_WORK: Duration = Duration::from_mins(2);

pub(crate) struct PacePlugin;

impl Plugin for PacePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Redraw>();
        redraw::add_to(app);
    }
}

/// Why the main loop ended.
#[derive(Debug)]
pub(crate) enum Ended {
    /// The app asked for it.
    Asked,
    /// The app is gone.
    Gone(#[expect(dead_code, reason = "the log shows it")] Gone),
    /// The engine cannot go on.
    Broken(Trouble),
}

/// Works until the app ends the engine, or is gone.
pub(crate) fn work(app: &mut App, link: &Link, card: &CardWatch) -> Ended {
    let ended = rounds(app, link, card);
    // The app waits for it when it asked for the end, so that is done already.
    if !matches!(ended, Ended::Asked) {
        disk::finish(app.world_mut());
    }
    ended
}

fn rounds(app: &mut App, link: &Link, card: &CardWatch) -> Ended {
    view::prepare(app.world_mut());
    app.update();
    let mut clock = Clock::new(Instant::now());
    let mut told_late = false;
    let mut told_view = None;
    // Only a log that somebody follows says it, so nobody else pays for it.
    let mut still = enabled!(Level::DEBUG).then(Still::default);
    loop {
        let heard = match listen(app, link, &clock) {
            Ok(heard) => heard,
            Err(ended) => return ended,
        };
        clock.begins(Instant::now());
        // The answer to a long edit comes late, and the app must not start another engine for it.
        let works = link.handle().works(LONGEST_WORK);
        // A question can be about what the inputs before it did.
        let more = input::give_round(app.world_mut());
        disk::work(app.world_mut());
        questions::work(app.world_mut());
        drop(works);
        let (moves, outlook) = update(app, more);
        let is_late = outlook.is_late;
        if let Some(why) = card.trouble() {
            return Ended::Broken(why);
        }
        if let Some(exit) = app.should_exit() {
            let why = app.world_mut().remove_resource::<Breakage>();
            let why = why.map_or_else(
                || {
                    Trouble::new(
                        ReasonCode::EngineBroke,
                        format!("Bevy ended by itself: {exit:?}"),
                    )
                },
                |why| card.check(why.0),
            );
            return Ended::Broken(why);
        }
        // Telling the app is no change of them, and the systems that follow them would never rest.
        let mut scenes = app.world_mut().resource_mut::<Scenes>();
        scenes.bypass_change_detection().tell(link);
        let mut selected = app.world_mut().resource_mut::<Selected>();
        selected.bypass_change_detection().tell(link);
        told_view = questions::tell_view(app.world_mut(), link, told_view);
        app.world_mut().resource_mut::<Problems>().tell(link);
        // An app that takes no news now hears it in a later round.
        if is_late != told_late && link.tell(Event::Preparing { goes_on: is_late }).is_ok() {
            told_late = is_late;
        }
        let busy = moves || app.world().resource::<Questions>().is_busy();
        if let Some(still) = &mut still {
            note_still(app, link, still, !busy && !heard, outlook);
        }
        clock.ends(busy, heard);
    }
}

/// Says in the log when nothing goes on in the view any more, for whoever has to wait for that.
fn note_still(app: &App, link: &Link, still: &mut Still, is_quiet: bool, outlook: Outlook) {
    let world = app.world();
    let rests = world.resource::<Redraw>().rests();
    let is_reading = world.resource::<Files>().loading().is_reading();
    if still.note(is_quiet && rests && !is_reading, outlook.has_all) {
        let shows = world.resource::<View>().shows().get();
        debug!(last = link.last_picture(), shows, "the view is still");
    }
}

/// Takes every message, and returns when it is time for the next round: whether one came, or why
/// the engine ends.
fn listen(app: &mut App, link: &Link, clock: &Clock) -> Result<bool, Ended> {
    let world = app.world_mut();
    let mut heard = false;
    loop {
        let Some(message) = link.next_within(clock.rest(Instant::now(), heard)) else {
            if clock.rest(Instant::now(), heard).is_zero() {
                return Ok(heard);
            }
            // A file was read. What is made from it comes in the next rounds.
            heard = true;
            continue;
        };
        heard = true;
        match message {
            FromApp::Asked(Asked::End(_, reply)) => {
                disk::finish(world);
                reply.give(Done::new());
                return Err(Ended::Asked);
            }
            FromApp::Gone(how) => return Err(Ended::Gone(how)),
            FromApp::Asked(asked) => world.resource_mut::<Questions>().add(asked),
            FromApp::Input { number, input } => input::add(world, number, Some(input)),
            FromApp::UnknownInput { number } => input::add(world, number, None),
            // NOTE: our own design; a newer link has a message that this engine cannot know.
            _ => {}
        }
    }
}

/// Lets every system work once, and draws when something asks for it. Returns whether the next
/// round has to come soon, and how the picture stands.
///
/// This is `App::update` with a choice. The part of Bevy that draws hears what changed in rounds
/// without drawing the next time: the lists of what is gone stay until then, and
/// `redraw::keep_messages` keeps the messages.
///
/// Inputs that need rounds of their own get them here, and only the last one draws.
fn update(app: &mut App, more: bool) -> (bool, Outlook) {
    app.main_mut().run_default_schedule();
    let mut more = more;
    while more {
        app.world_mut().resource_mut::<Redraw>().draws_later();
        more = input::give_round(app.world_mut());
        app.main_mut().run_default_schedule();
    }
    let outlook = app.sub_app_mut(RenderApp).world_mut();
    let outlook = picture::look_ahead(outlook);
    let mut redraw = app.world_mut().resource_mut::<Redraw>();
    let draws = redraw.decide(outlook);
    let is_made = !outlook.is_whole && !outlook.is_late;
    let waits = is_made || (redraw.is_asked() && !outlook.can_send);
    if draws {
        app.update_sub_app_by_label(RenderApp);
        app.world_mut().clear_trackers();
        app.world().resource::<Files>().loading().drew();
    }
    (draws || waits, outlook)
}
