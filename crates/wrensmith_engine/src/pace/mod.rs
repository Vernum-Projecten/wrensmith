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

use std::time::Instant;

use bevy::app::{App, Plugin};
use bevy::render::RenderApp;
use bevy::render::render_resource::PipelineCache;
use wrensmith_link::engine::{FromApp, Gone, Link};
use wrensmith_link::message::{Asked, Done};

use crate::picture::Copier;
use crate::questions::Questions;
use crate::scene::Problems;
use crate::start::CardWatch;
use crate::{input, questions, view};
pub(crate) use breakage::Breakage;
use clock::Clock;
pub(crate) use redraw::Redraw;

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
    Broken(String),
}

/// Works until the app ends the engine, or is gone.
pub(crate) fn work(app: &mut App, link: &Link, card: &CardWatch) -> Ended {
    let mut clock = Clock::new(Instant::now());
    loop {
        let heard = match listen(app, link, &clock) {
            Ok(heard) => heard,
            Err(ended) => return ended,
        };
        clock.begins(Instant::now());
        questions::work(app.world_mut());
        let drew = update(app);
        if let Some(why) = card.lost() {
            return Ended::Broken(why.to_owned());
        }
        if let Some(exit) = app.should_exit() {
            let why = app.world_mut().remove_resource::<Breakage>();
            let why = why.map_or_else(|| format!("Bevy ended by itself: {exit:?}"), |why| why.0);
            return Ended::Broken(why);
        }
        app.world_mut().resource_mut::<Problems>().tell(link);
        let busy = drew || app.world().resource::<Questions>().is_busy();
        clock.ends(Instant::now(), busy, heard);
    }
}

/// Takes every message, and returns when it is time for the next round: whether one came, or why
/// the engine ends.
fn listen(app: &mut App, link: &Link, clock: &Clock) -> Result<bool, Ended> {
    let world = app.world_mut();
    let mut heard = false;
    loop {
        let Some(message) = link.next_within(clock.rest(Instant::now(), heard)) else {
            return Ok(heard);
        };
        heard = true;
        match message {
            FromApp::Asked(Asked::End(_, reply)) => {
                reply.give(Done::new());
                return Err(Ended::Asked);
            }
            FromApp::Gone(how) => return Err(Ended::Gone(how)),
            FromApp::Asked(asked) => world.resource_mut::<Questions>().add(asked),
            FromApp::Input { number, input } => {
                input::give(world, &input);
                view::note_input(world, number);
            }
            FromApp::UnknownInput { number } => view::note_input(world, number),
            // NOTE: our own design; a newer link has a message that this engine cannot know.
            _ => {}
        }
    }
}

/// Lets every system work once, and draws when something asks for it.
///
/// This is `App::update` with a choice. The part of Bevy that draws hears what changed in rounds
/// without drawing the next time: the lists of what is gone stay until then, and
/// `redraw::keep_messages` keeps the messages.
fn update(app: &mut App) -> bool {
    app.main_mut().run_default_schedule();
    let owes = owes_a_picture(app);
    let draws = app.world_mut().resource_mut::<Redraw>().decide(owes);
    if draws {
        app.update_sub_app_by_label(RenderApp);
        app.world_mut().clear_trackers();
    }
    draws
}

/// Whether the last picture lacked something that comes by itself.
fn owes_a_picture(app: &App) -> bool {
    let Some(render) = app.get_sub_app(RenderApp) else {
        return false;
    };
    let compiles = render
        .world()
        .get_resource::<PipelineCache>()
        .is_some_and(|pipelines| pipelines.waiting_pipelines().next().is_some());
    let missed = render
        .world()
        .get_resource::<Copier>()
        .is_some_and(Copier::missed);
    compiles || missed
}
