// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Whether the handles go in steps, and how large these are. Bevy does the snapping, and the keys take the same steps.

use gpui_kit::assets::IconName;
use gpui_kit::component::Sizable;
use gpui_kit::component::button::Button;
use gpui_kit::component::menu::{DropdownMenu, PopupMenuItem};
use gpui_kit::{
    Action, App, Entity, FocusHandle, InteractiveElement, IntoElement, ParentElement, SharedString,
    Styled, actions, div,
};
use schemars::JsonSchema;
use serde::Deserialize;
use wrensmith_project::settings::Snap;

use super::steady;
use crate::engine::{Engine, Tools};
use crate::language::Text;
use crate::menus::{MenuName, Menus, Name, Place, State};
use crate::pieces::{WithIcon, WithTip};
use crate::preferences::{self, Edit};
use crate::theme::scaled;

actions!(
    scene,
    [
        /// Lets the handles go in steps, or not.
        ToggleSnapping,
    ]
);

/// What a step changes.
#[derive(Clone, Copy, Debug, Deserialize, Eq, JsonSchema, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum StepOf {
    /// In hundredths of a unit of the scene.
    Distance,
    /// In degrees.
    Angle,
    /// In percent of the full size.
    Size,
}

/// Sets how large a step is, and lets the handles go in steps.
#[expect(
    clippy::unsafe_derive_deserialize,
    reason = "GPUI derives an unsafe method, which does not depend on the values"
)]
#[derive(Action, Clone, Debug, Deserialize, Eq, JsonSchema, PartialEq)]
#[action(namespace = scene)]
pub(crate) struct UseStep {
    pub(crate) of: StepOf,
    pub(crate) number: u16,
}

const DISTANCES: [u16; 7] = [1, 10, 25, 50, 100, 200, 500];
const ANGLES: [u16; 6] = [1, 5, 15, 30, 45, 90];
const SIZES: [u16; 4] = [5, 10, 25, 50];

fn all() -> impl Iterator<Item = UseStep> {
    let sizes = [
        (StepOf::Distance, DISTANCES.as_slice()),
        (StepOf::Angle, &ANGLES),
        (StepOf::Size, &SIZES),
    ];
    sizes.into_iter().flat_map(|(of, sizes)| {
        let one = move |number: &u16| UseStep {
            of,
            number: *number,
        };
        sizes.iter().map(one)
    })
}

impl UseStep {
    const fn change(&self, snap: Snap) -> Snap {
        let mut snap = snap;
        match self.of {
            StepOf::Distance => snap.centimetres = self.number,
            StepOf::Angle => snap.degrees = self.number,
            StepOf::Size => snap.percent = self.number,
        }
        snap
    }

    fn is_used(&self, now: &Tools) -> bool {
        self.change(now.snap) == now.snap
    }

    fn name(&self) -> Name {
        let (text, number) = match self.of {
            StepOf::Distance => (Text::new("tools.move_in_steps"), metres(self.number)),
            StepOf::Angle => (Text::new("tools.turn_in_steps"), self.number.to_string()),
            StepOf::Size => (Text::new("tools.scale_in_steps"), self.number.to_string()),
        };
        Name::Named(text, number.into())
    }
}

fn metres(centimetres: u16) -> String {
    (f32::from(centimetres) / 100.).to_string()
}

pub(super) fn add_items(menus: &mut Menus) {
    let place = |order| Place(MenuName::Edit, 44, order);
    menus.item(place(10), Text::new("tools.snap"), ToggleSnapping);
    for (order, step) in (20..).zip(all()) {
        menus.item_in(Text::new("tools.steps"), place(order), step.name(), step);
    }
}

pub(super) fn is_one(action: &dyn Action) -> bool {
    action.partial_eq(&ToggleSnapping) || all().any(|step| action.partial_eq(&step))
}

pub(super) fn marks(now: &Tools) -> Vec<(Box<dyn Action>, State)> {
    let mark = |checked| State { checked, off: None };
    let has_handles = now.tool.is_some();
    let steps = all().map(|step| {
        let checked = has_handles && step.is_used(now);
        (step.boxed_clone(), mark(checked))
    });
    let switch: Box<dyn Action> = Box::new(ToggleSnapping);
    let switch = (switch, mark(has_handles && now.snap.is_on));
    std::iter::once(switch).chain(steps).collect()
}

pub(super) fn handle<E: InteractiveElement>(element: E, engine: &Entity<Engine>) -> E {
    super::on(element, &ToggleSnapping, engine, |engine, cx| {
        let mut snap = engine.tools().snap;
        snap.is_on = !snap.is_on;
        preferences::change(Edit::Snap(snap), cx);
    })
    .on_action(|step: &UseStep, _, cx| {
        let mut snap = step.change(preferences::current(cx).snap);
        // Whoever chooses a step wants it.
        snap.is_on = true;
        preferences::change(Edit::Snap(snap), cx);
    })
}

/// Makes the two buttons with the steps: for moving, with those for scaling in its list, and for turning.
pub(super) fn buttons(
    now: Tools,
    has_words: bool,
    focus: &FocusHandle,
    cx: &App,
) -> Vec<impl IntoElement + use<>> {
    let words = |of, number: u16| match of {
        StepOf::Distance => Text::new("tools.metres").with(&[("count", &metres(number))]),
        _ => Text::new("tools.degrees").with(&[("count", &number.to_string())]),
    };
    let distance = words(StepOf::Distance, now.snap.centimetres);
    let angle = words(StepOf::Angle, now.snap.degrees);
    let longest = |of| {
        all()
            .filter(move |step| step.of == of)
            .map(move |step| words(of, step.number))
    };
    let moving = Text::new("tools.steps_for_moving").with(&[("now", &distance)]);
    let turning = Text::new("tools.steps_for_turning").with(&[("now", &angle)]);
    let button = |id, icon, short, name: SharedString, of: &'static [StepOf]| {
        let focus = focus.clone();
        // The magnet is the switch for both, and looks like the chosen tool beside it.
        let is_switched_on = now.snap.is_on && of.contains(&StepOf::Distance);
        super::marked(Button::new(id), is_switched_on, cx)
            .small()
            .compact()
            .icon_first(icon)
            .h(scaled(28., cx))
            .child(if has_words { short } else { div() })
            .dropdown_caret(true)
            .accessibility_label(name.clone())
            .with_tip(name)
            .dropdown_menu(move |menu, _, _| {
                let snap = PopupMenuItem::new(Text::new("tools.snap"))
                    .checked(now.snap.is_on)
                    .action(Box::new(ToggleSnapping));
                let menu = menu.action_context(focus.clone()).item(snap);
                of.iter().fold(menu, |menu, of| {
                    let steps = all().filter(|step| step.of == *of);
                    steps.fold(menu.separator(), |menu, step| {
                        let item = PopupMenuItem::new(step.name().words());
                        let item = item.checked(step.is_used(&now));
                        menu.item(item.action(Box::new(step)))
                    })
                })
            })
    };
    vec![
        button(
            "steps",
            IconName::Magnet,
            steady(distance, longest(StepOf::Distance)),
            moving,
            &[StepOf::Distance, StepOf::Size],
        ),
        button(
            "angles",
            IconName::RotateCw,
            steady(angle, longest(StepOf::Angle)),
            turning,
            &[StepOf::Angle],
        ),
    ]
}
