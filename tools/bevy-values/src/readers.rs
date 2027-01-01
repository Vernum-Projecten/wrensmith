// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Finds out whether something in Bevy reads a part on the thing where it stands.
//!
//! Each system says which parts it reads, and which others the thing has to have or may not have. A part that stands
//! on the wrong thing is never read, and then a game without a mistake proves nothing. Two kinds stay hidden: what a
//! system reads that brings parts to the drawing side, and what an observer reads. `read_by` in `prove.toml` names
//! those by hand, and Bevy has to know that name. The thing in our list says what it has to
//! have as well, and `beside` what only that system wants.

use std::collections::BTreeSet;

use bevy::ecs::component::ComponentId;
use bevy::ecs::query::FilteredAccess;
use bevy::ecs::schedule::Schedules;
use bevy::ecs::system::{ScheduleSystem, SystemAccess};
use bevy::prelude::*;
use bevy::render::RenderApp;

/// Says whether a system that Bevy lets us look into reads the part on this thing.
pub fn is_read_there(app: &App, part: ComponentId, place: Entity) -> bool {
    let world = app.world();
    let Ok(thing) = world.get_entity(place) else {
        return false;
    };
    let has: BTreeSet<ComponentId> = thing.archetype().iter_components().collect();
    each_system(world).any(|(_, access)| match access {
        SystemAccess::Shared(access) => access
            .filtered_accesses()
            .iter()
            .any(|access| reads(access, part, &has)),
        // It can read everything, and that says nothing.
        SystemAccess::Exclusive | SystemAccess::None => false,
    })
}

fn reads(access: &FilteredAccess, part: ComponentId, has: &BTreeSet<ComponentId>) -> bool {
    if access.access().has_read_all() {
        return false;
    }
    let is_named = access.access().has_read(part) || access.access().has_archetypal(part);
    access.filter_sets().iter().any(|filters| {
        // A part such as "No shadow" works because a system leaves out every thing that has it.
        let leaves_out = filters.without().contains(part);
        (is_named || leaves_out || filters.with().contains(part))
            && filters.with().iter().all(|it| has.contains(&it))
            && !filters
                .without()
                .iter()
                .any(|it| it != part && has.contains(&it))
    })
}

/// Says whether the thing has a part of each list too.
pub fn has_beside(app: &App, beside: &[&[&str]], place: Entity) -> bool {
    let Ok(thing) = app.world().inspect_entity(place) else {
        return false;
    };
    let has: Vec<String> = thing
        .map(|(_, about)| about.name().shortname().to_string())
        .collect();
    beside
        .iter()
        .all(|list| list.iter().any(|it| has.iter().any(|has| has == it)))
}

/// Returns the names of the systems and observers with this piece in them, also on the drawing side.
pub fn named(app: &App, piece: &str) -> Vec<String> {
    let drawing = app.get_sub_app(RenderApp).expect("Bevy draws").world();
    let systems = each_system(app.world()).chain(each_system(drawing));
    let systems = systems.map(|(system, _)| system.name().to_string());
    let mut observers = app.world().try_query::<&Observer>();
    let observers = observers.iter_mut().flat_map(|them| {
        let them = them.iter(app.world());
        them.map(|it| it.system_name().to_string())
            .collect::<Vec<_>>()
    });
    let names = systems.chain(observers);
    names.filter(|name| name.contains(piece)).collect()
}

fn each_system(world: &World) -> impl Iterator<Item = (&ScheduleSystem, &SystemAccess)> {
    let schedules = world.resource::<Schedules>().iter();
    let systems = schedules.filter_map(|(_, schedule)| schedule.systems_with_access().ok());
    systems
        .flatten()
        .map(|(_, system)| (system.system(), system.access()))
}
