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
use bevy::ecs::world::World;
use bevy::render::RenderApp;
use wrensmith_link::Trouble;
use wrensmith_link::engine::{FromApp, Gone, Link};
use wrensmith_link::message::{Asked, Done, Event, ReasonCode};

use crate::picture::Outlook;
use crate::questions::Questions;
use crate::scene::{Files, Problems};
use crate::select::{self, Selected};
#[cfg(feature = "own")]
use crate::small::SmallPictures;
use crate::start::CardWatch;
use crate::view::View;
use crate::{gaze, input, picture, questions, scene, show, view};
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
    view::prepare(app.world_mut());
    app.update();
    let mut clock = Clock::new(Instant::now());
    let mut told_late = false;
    let mut told_view = None;
    let mut told_unseen = None;
    let mut told_aims = None;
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
        scene::tell_about_the_folder(app.world_mut());
        questions::work(app.world_mut());
        drop(works);
        let (moves, outlook) = update(app, more);
        let is_late = outlook.is_late || outlook.lacks_tools;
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
        // Telling the app is no change of it, and the systems that follow it would never rest.
        let mut selected = app.world_mut().resource_mut::<Selected>();
        selected.bypass_change_detection().tell(link);
        // The app waits with closing a scene until the view left its camera, and has the last place then.
        gaze::tell_camera(app.world_mut(), link);
        told_view = questions::tell_view(app.world_mut(), link, told_view);
        told_unseen = select::tell_unseen(app.world_mut(), link, told_unseen);
        told_aims = select::tell_aims(app.world_mut(), link, told_aims);
        app.world_mut().resource_mut::<Problems>().tell(link);
        // An app that takes no news now hears it in a later round.
        if is_late != told_late && link.tell(Event::Preparing { goes_on: is_late }).is_ok() {
            told_late = is_late;
        }
        let world = app.world();
        let busy = moves || world.resource::<Questions>().is_busy();
        #[cfg(feature = "own")]
        let busy = busy || world.resource::<SmallPictures>().is_busy();
        if let Some(still) = &mut still
            && still.note(app.world(), busy, heard, outlook)
        {
            let last = link.last_picture();
            let (number, first, shows) = (last.number, last.first, last.input.get());
            debug!(last = number, first, shows, "the view is still");
        }
        clock.ends(busy, heard);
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

/// Decides whether this round draws, and what the picture is for.
fn decide(world: &mut World, outlook: Outlook) -> bool {
    show::let_the_scene_go_first(world);
    world
        .resource_mut::<View>()
        .small_mut()
        .go_on(outlook.is_whole);
    world.resource_mut::<Redraw>().decide(outlook)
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
    let draws = decide(app.world_mut(), outlook);
    let redraw = app.world().resource::<Redraw>();
    let is_made = !outlook.is_whole && !outlook.is_late;
    let waits = is_made || (redraw.is_asked() && !outlook.can_send);
    if draws {
        app.update_sub_app_by_label(RenderApp);
        app.world_mut().clear_trackers();
        app.world_mut().resource_mut::<View>().small_mut().drew();
        app.world().resource::<Files>().loading().drew();
    }
    (draws || waits, outlook)
}
