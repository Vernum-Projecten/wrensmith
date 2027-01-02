// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! How fast the camera flies. The wheel changes it during a flight too.

use gpui_kit::assets::IconName;
use gpui_kit::component::menu::{DropdownMenu, PopupMenu, PopupMenuItem};
use gpui_kit::{Action, App, Entity, FocusHandle, InteractiveElement, IntoElement, SharedString};
use schemars::JsonSchema;
use serde::Deserialize;
use wrensmith_link::message::{Amount, ViewChange};

use super::looks::button;
use super::steady;
use crate::engine::{Engine, Sight};
use crate::language::Text;
use crate::menus::{MenuName, Menus, Name, Place, State};

/// Lets the camera fly this fast, in tenths of a metre in a second.
#[expect(
    clippy::unsafe_derive_deserialize,
    reason = "GPUI derives an unsafe method, which does not depend on the values"
)]
#[derive(Action, Clone, Debug, Deserialize, Eq, JsonSchema, PartialEq)]
#[action(namespace = scene)]
pub(crate) struct FlyAt {
    pub(crate) tenths: u16,
}

fn all() -> [FlyAt; 7] {
    [5, 10, 20, 40, 80, 160, 320].map(|tenths| FlyAt { tenths })
}

impl FlyAt {
    fn speed(&self) -> f32 {
        f32::from(self.tenths) / 10.
    }

    fn is_used(&self, now: Amount) -> bool {
        // The wheel comes back to a step only nearly.
        number(self.speed()) == number(now.get())
    }

    fn name(&self) -> Name {
        Name::Named(Text::new("tools.fly_at"), number(self.speed()).into())
    }
}

/// Writes a speed as short as it stays clear. The wheel gives numbers such as 4.8400002.
fn number(speed: f32) -> String {
    let places = match speed {
        speed if speed >= 10. => 0,
        speed if speed >= 0.1 => 1,
        _ => 2,
    };
    let number = format!("{speed:.places$}");
    number.strip_suffix(".0").unwrap_or(&number).to_owned()
}

pub(super) fn words(speed: f32) -> SharedString {
    Text::new("tools.metres_in_a_second").with(&[("count", &number(speed))])
}

pub(super) fn add_items(menus: &mut Menus) {
    for (order, speed) in (10..).step_by(10).zip(all()) {
        let place = Place(MenuName::View, 66, order);
        menus.item_in(Text::new("tools.speeds"), place, speed.name(), speed);
    }
}

pub(super) fn is_one(action: &dyn Action) -> bool {
    all().iter().any(|speed| action.partial_eq(speed))
}

pub(super) fn marks(now: Option<Sight>) -> impl Iterator<Item = (Box<dyn Action>, State)> {
    all().into_iter().map(move |speed| {
        let checked = now.is_some_and(|now| speed.is_used(now.speed));
        (speed.boxed_clone(), State { checked, off: None })
    })
}

pub(super) fn handle<E: InteractiveElement>(element: E, engine: &Entity<Engine>) -> E {
    let engine = engine.clone();
    element.on_action(move |speed: &FlyAt, _, cx| {
        if let Some(speed) = Amount::new(speed.speed()) {
            engine.update(cx, |engine, cx| {
                engine.change_view(ViewChange::Speed(speed), cx);
            });
        }
    })
}

/// Puts the speeds into a menu.
pub(super) fn items(menu: PopupMenu, now: Amount) -> PopupMenu {
    all().into_iter().fold(menu, |menu, speed| {
        let item = PopupMenuItem::new(words(speed.speed()))
            .checked(speed.is_used(now))
            .action(Box::new(speed));
        menu.item(item)
    })
}

/// Makes the button that says how fast it is, and opens the choice.
pub(super) fn bar(now: Amount, focus: &FocusHandle, cx: &App) -> impl IntoElement + use<> {
    let short = words(now.get());
    let name = Text::new("tools.speed").with(&[("now", &short)]);
    let focus = focus.clone();
    // The wheel gives numbers between the steps.
    let longest = all()
        .map(|speed| words(speed.speed()))
        .into_iter()
        .chain([words(8.8)]);
    button(
        "speed",
        Some(IconName::Video),
        steady(short, longest),
        name,
        cx,
    )
    .dropdown_menu(move |menu, _, _| items(menu.action_context(focus.clone()), now))
}

#[cfg(test)]
mod tests {
    use super::number;

    #[test]
    fn a_speed_is_short() {
        let all = [0.01, 0.5, 4., 4.84, 9.96, 32., 100_000.];
        let all = all.map(number);
        assert_eq!(all, ["0.01", "0.5", "4", "4.8", "10", "32", "100000"]);
    }
}
