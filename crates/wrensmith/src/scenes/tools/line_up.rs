// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Lining up what is selected. The engine finds the places, and left is where the person sees it.

use gpui_kit::{Action, Entity, InteractiveElement, actions};
use wrensmith_link::message::{LineUp, ThingMove};

use super::{on, steps};
use crate::engine::Engine;
use crate::language::Text;
use crate::menus::{MenuName, Menus, Place};
use crate::scenes::menu::{Choice, Inner};

actions!(
    scene,
    [
        /// Moves the left edges of what is selected onto the outermost one.
        LineUpLeft,
        /// Moves the middles between the left and the right onto one line.
        LineUpCentre,
        /// Moves the right edges onto the outermost one.
        LineUpRight,
        /// Moves the upper edges onto the highest one.
        LineUpTop,
        /// Moves the middles between the top and the bottom onto one line.
        LineUpMiddle,
        /// Moves the lower edges onto the lowest one.
        LineUpBottom,
        /// Makes the gaps between what is selected equal.
        EvenGaps,
        /// Turns what is selected as the last chosen one.
        SameTurn,
    ]
);

/// The first group of the three in the menu.
const GROUP: u16 = 46;

struct Way {
    name: Text,
    does: LineUp,
    action: Box<dyn Action>,
}

/// Returns all ways in their groups.
fn all() -> [Vec<Way>; 3] {
    let way = |name, does, action: Box<dyn Action>| Way { name, does, action };
    [
        vec![
            way(
                Text::new("tools.line_up_left"),
                LineUp::Left,
                Box::new(LineUpLeft),
            ),
            way(
                Text::new("tools.line_up_centre"),
                LineUp::Centre,
                Box::new(LineUpCentre),
            ),
            way(
                Text::new("tools.line_up_right"),
                LineUp::Right,
                Box::new(LineUpRight),
            ),
        ],
        vec![
            way(
                Text::new("tools.line_up_top"),
                LineUp::Top,
                Box::new(LineUpTop),
            ),
            way(
                Text::new("tools.line_up_middle"),
                LineUp::Middle,
                Box::new(LineUpMiddle),
            ),
            way(
                Text::new("tools.line_up_bottom"),
                LineUp::Bottom,
                Box::new(LineUpBottom),
            ),
        ],
        vec![
            way(
                Text::new("tools.even_gaps"),
                LineUp::EvenGaps,
                Box::new(EvenGaps),
            ),
            way(
                Text::new("tools.same_turn"),
                LineUp::SameTurn,
                Box::new(SameTurn),
            ),
        ],
    ]
}

/// Returns how many things have to be selected.
fn needs(how: LineUp) -> usize {
    if how == LineUp::EvenGaps { 3 } else { 2 }
}

pub(super) fn add_items(menus: &mut Menus) {
    for (group, ways) in (GROUP..).zip(all()) {
        for (order, way) in (1..).zip(ways) {
            let place = Place(MenuName::Edit, group, order);
            menus.boxed_item_in(Text::new("tools.line_up"), place, way.name, way.action);
        }
    }
}

/// Returns the menu for a right click on one of so many selected things.
pub(crate) fn choice(count: usize) -> Choice {
    let groups = all().into_iter().map(|ways| {
        let ways = ways.into_iter();
        ways.map(|way| Inner {
            name: way.name,
            is_off: count < needs(way.does),
            action: way.action,
        })
        .collect()
    });
    Choice::Inside(Text::new("tools.line_up"), groups.collect())
}

fn way_of(action: &dyn Action) -> Option<LineUp> {
    let mut ways = all().into_iter().flatten();
    let way = ways.find(|way| way.action.partial_eq(action));
    way.map(|way| way.does)
}

pub(super) fn is_one(action: &dyn Action) -> bool {
    way_of(action).is_some()
}

pub(super) fn why_not(action: &dyn Action) -> Option<Text> {
    way_of(action).map(|how| {
        if needs(how) == 3 {
            Text::new("tools.why_no_gaps")
        } else {
            Text::new("tools.why_no_line")
        }
    })
}

/// Lets a window hear them while so many things are selected.
pub(super) fn handle<E: InteractiveElement>(
    element: E,
    count: usize,
    engine: &Entity<Engine>,
) -> E {
    let ways = all().into_iter().flatten();
    ways.filter(|way| count >= needs(way.does))
        .fold(element, |element, way| {
            on(element, way.action.as_ref(), engine, move |engine, cx| {
                steps::take(engine, ThingMove::LineUp(way.does), cx);
            })
        })
}
