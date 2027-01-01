// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Whether the handles go in steps, and how large these are. Bevy does the snapping, and the keys take the same steps.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::menu::{DropdownMenu, PopupMenuItem};
use gpui_kit::component::{Selectable, Sizable};
use gpui_kit::{
    Action, Entity, FocusHandle, InteractiveElement, IntoElement, SharedString, actions,
};
use schemars::JsonSchema;
use serde::Deserialize;
use wrensmith_link::message::{Amount, SnapSteps, ViewChange};

use crate::engine::{Engine, Tools};
use crate::language::Text;
use crate::menus::{MenuName, Menus, Name, Place, State};
use crate::pieces::WithTip;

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
    /// In units of the scene.
    Distance,
    /// In degrees.
    Angle,
    /// As a part of the full size.
    Size,
}

/// Sets how large a step is, in hundredths, and lets the handles go in steps.
#[expect(
    clippy::unsafe_derive_deserialize,
    reason = "GPUI derives an unsafe method, which does not depend on the values"
)]
#[derive(Action, Clone, Debug, Deserialize, Eq, JsonSchema, PartialEq)]
#[action(namespace = scene)]
pub(crate) struct UseStep {
    pub(crate) of: StepOf,
    pub(crate) hundredths: u16,
}

const DISTANCES: [u16; 7] = [1, 10, 25, 50, 100, 200, 500];
const ANGLES: [u16; 6] = [100, 500, 1_500, 3_000, 4_500, 9_000];
const SIZES: [u16; 4] = [5, 10, 25, 50];

fn all() -> impl Iterator<Item = UseStep> {
    let sizes = [
        (StepOf::Distance, DISTANCES.as_slice()),
        (StepOf::Angle, &ANGLES),
        (StepOf::Size, &SIZES),
    ];
    sizes.into_iter().flat_map(|(of, sizes)| {
        let one = move |hundredths: &u16| UseStep {
            of,
            hundredths: *hundredths,
        };
        sizes.iter().map(one)
    })
}

impl UseStep {
    fn amount(&self) -> Amount {
        Amount::new(f32::from(self.hundredths) / 100.).unwrap_or_default()
    }

    fn change(&self, steps: SnapSteps) -> SnapSteps {
        let (amount, mut steps) = (self.amount(), steps);
        match self.of {
            StepOf::Distance => steps.distance = amount,
            StepOf::Angle => steps.angle = amount,
            StepOf::Size => steps.scale = amount,
        }
        steps
    }

    fn is_used(&self, now: &Tools) -> bool {
        self.change(now.steps) == now.steps
    }

    fn name(&self) -> Name {
        let (text, number) = match self.of {
            StepOf::Distance => (Text::new("tools.move_in_steps"), self.amount().get()),
            StepOf::Angle => (Text::new("tools.turn_in_steps"), self.amount().get()),
            StepOf::Size => (
                Text::new("tools.scale_in_steps"),
                f32::from(self.hundredths),
            ),
        };
        Name::Named(text, number.to_string().into())
    }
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
    let switch = (switch, mark(has_handles && now.snaps));
    std::iter::once(switch).chain(steps).collect()
}

pub(super) fn handle<E: InteractiveElement>(element: E, engine: &Entity<Engine>) -> E {
    let steps = engine.clone();
    super::on(element, &ToggleSnapping, engine, |engine, cx| {
        let snaps = engine.tools().snaps;
        engine.switch_snapping(!snaps, cx);
    })
    .on_action(move |step: &UseStep, _, cx| {
        steps.update(cx, |engine, cx| {
            let changed = step.change(engine.tools().steps);
            engine.change_view(ViewChange::Steps(changed), cx);
            // Whoever chooses a step wants it.
            engine.switch_snapping(true, cx);
        });
    })
}

/// Makes the two buttons with the steps: for moving, with those for scaling in its list, and for turning.
pub(super) fn buttons(now: Tools, focus: &FocusHandle) -> Vec<impl IntoElement + use<>> {
    let number = |amount: Amount| SharedString::from(amount.get().to_string());
    let distance = Text::new("tools.metres").with(&[("count", &number(now.steps.distance))]);
    let angle = Text::new("tools.degrees").with(&[("count", &number(now.steps.angle))]);
    let moving = Text::new("tools.steps_for_moving").with(&[("now", &distance)]);
    let turning = Text::new("tools.steps_for_turning").with(&[("now", &angle)]);
    let button = |id, icon, short, name: SharedString, of: &'static [StepOf]| {
        let focus = focus.clone();
        Button::new(id)
            .ghost()
            .small()
            .compact()
            .icon(icon)
            .label(short)
            .dropdown_caret(true)
            .selected(now.snaps)
            .aria_selected(now.snaps)
            .accessibility_label(name.clone())
            .with_tip(name)
            .dropdown_menu(move |menu, _, _| {
                let snap = PopupMenuItem::new(Text::new("tools.snap"))
                    .checked(now.snaps)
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
            distance,
            moving,
            &[StepOf::Distance, StepOf::Size],
        ),
        button(
            "angles",
            IconName::RotateCw,
            angle,
            turning,
            &[StepOf::Angle],
        ),
    ]
}
