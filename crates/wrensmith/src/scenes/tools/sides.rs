// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The side from which the view shows a scene, and the keys that move its camera without a mouse.

use gpui_kit::component::menu::{DropdownMenu, PopupMenu, PopupMenuItem};
use gpui_kit::{
    Action, App, Entity, FocusHandle, InteractiveElement, IntoElement, SharedString, actions,
};
use wrensmith_link::message::{Amount, CameraMove, ViewSide};

use super::looks::button;
use super::steady;
use crate::engine::{Engine, Sight};
use crate::language::Text;
use crate::menus::{MenuName, Menus, Place, State};
use crate::scenes::view::KEY_CONTEXT;

actions!(
    scene,
    [
        /// Shows a scene with depth, from any direction.
        LookInPerspective,
        /// Shows a scene from above, without depth.
        LookFromTop,
        /// Shows a scene from below, without depth.
        LookFromBottom,
        /// Shows a scene from the front, without depth.
        LookFromFront,
        /// Shows a scene from behind, without depth.
        LookFromBack,
        /// Shows a scene from the right, without depth.
        LookFromRight,
        /// Shows a scene from the left, without depth.
        LookFromLeft,
        /// Turns the camera to the left around what it looks at.
        TurnCameraLeft,
        /// Turns the camera to the right around what it looks at.
        TurnCameraRight,
        /// Turns the camera up around what it looks at.
        TurnCameraUp,
        /// Turns the camera down around what it looks at.
        TurnCameraDown,
        /// Slides the camera to the left.
        SlideCameraLeft,
        /// Slides the camera to the right.
        SlideCameraRight,
        /// Slides the camera up.
        SlideCameraUp,
        /// Slides the camera down.
        SlideCameraDown,
        /// Brings the camera nearer to what it looks at.
        CameraNearer,
        /// Takes the camera farther away from what it looks at.
        CameraFarther,
    ]
);

/// How far one press of a key turns the camera, in degrees.
const TURN: f32 = 15.;
/// How far one press slides it, in pixels at the depth of what it looks at.
const SLIDE: f32 = 80.;
/// How much larger one press makes what it looks at.
const NEARER: f32 = 1.25;

/// One side, for the button, the mark, the menus and its key.
pub(super) struct Side {
    pub(super) from: ViewSide,
    short: Text,
    pub(super) name: Text,
    key: &'static str,
    pub(super) action: Box<dyn Action>,
}

pub(super) fn all() -> [Side; 7] {
    [
        Side {
            from: ViewSide::Free,
            short: Text::new("tools.perspective"),
            name: Text::new("tools.look_in_perspective"),
            key: "5",
            action: Box::new(LookInPerspective),
        },
        Side {
            from: ViewSide::Top,
            short: Text::new("tools.top"),
            name: Text::new("tools.look_from_top"),
            key: "7",
            action: Box::new(LookFromTop),
        },
        Side {
            from: ViewSide::Bottom,
            short: Text::new("tools.bottom"),
            name: Text::new("tools.look_from_bottom"),
            key: "mod-7",
            action: Box::new(LookFromBottom),
        },
        Side {
            from: ViewSide::Front,
            short: Text::new("tools.front"),
            name: Text::new("tools.look_from_front"),
            key: "1",
            action: Box::new(LookFromFront),
        },
        Side {
            from: ViewSide::Back,
            short: Text::new("tools.back"),
            name: Text::new("tools.look_from_back"),
            key: "mod-1",
            action: Box::new(LookFromBack),
        },
        Side {
            from: ViewSide::Right,
            short: Text::new("tools.right"),
            name: Text::new("tools.look_from_right"),
            key: "3",
            action: Box::new(LookFromRight),
        },
        Side {
            from: ViewSide::Left,
            short: Text::new("tools.left"),
            name: Text::new("tools.look_from_left"),
            key: "mod-3",
            action: Box::new(LookFromLeft),
        },
    ]
}

/// What one press of a key does with the camera.
#[derive(Clone, Copy)]
enum Way {
    /// To the right and up, in degrees.
    Turn(f32, f32),
    /// To the right and up, in pixels.
    Slide(f32, f32),
    Nearer(f32),
}

impl Way {
    /// Says it for a part of a press, because a key that stays down comes many times.
    fn message(self, part: f32) -> Option<CameraMove> {
        Some(match self {
            Self::Turn(right, up) => CameraMove::Orbit {
                right: Amount::new(right * part)?,
                up: Amount::new(up * part)?,
            },
            Self::Slide(right, up) => CameraMove::Pan {
                right: Amount::new(right * part)?,
                up: Amount::new(up * part)?,
            },
            Self::Nearer(factor) => CameraMove::Zoom {
                factor: Amount::new(factor.powf(part))?,
            },
        })
    }
}

type Press = (Text, &'static str, Box<dyn Action>, Way);

fn presses() -> [Press; 10] {
    [
        (
            Text::new("tools.turn_camera_left"),
            "alt-left",
            Box::new(TurnCameraLeft),
            Way::Turn(-TURN, 0.),
        ),
        (
            Text::new("tools.turn_camera_right"),
            "alt-right",
            Box::new(TurnCameraRight),
            Way::Turn(TURN, 0.),
        ),
        (
            Text::new("tools.turn_camera_up"),
            "alt-up",
            Box::new(TurnCameraUp),
            Way::Turn(0., TURN),
        ),
        (
            Text::new("tools.turn_camera_down"),
            "alt-down",
            Box::new(TurnCameraDown),
            Way::Turn(0., -TURN),
        ),
        (
            Text::new("tools.slide_camera_left"),
            "shift-left",
            Box::new(SlideCameraLeft),
            Way::Slide(-SLIDE, 0.),
        ),
        (
            Text::new("tools.slide_camera_right"),
            "shift-right",
            Box::new(SlideCameraRight),
            Way::Slide(SLIDE, 0.),
        ),
        (
            Text::new("tools.slide_camera_up"),
            "shift-up",
            Box::new(SlideCameraUp),
            Way::Slide(0., SLIDE),
        ),
        (
            Text::new("tools.slide_camera_down"),
            "shift-down",
            Box::new(SlideCameraDown),
            Way::Slide(0., -SLIDE),
        ),
        (
            Text::new("tools.camera_nearer"),
            "+",
            Box::new(CameraNearer),
            Way::Nearer(NEARER),
        ),
        (
            Text::new("tools.camera_farther"),
            "-",
            Box::new(CameraFarther),
            Way::Nearer(1. / NEARER),
        ),
    ]
}

pub(super) fn add_items(menus: &mut Menus) {
    for (order, side) in (10..).step_by(10).zip(all()) {
        menus.shortcut(side.key, side.action.boxed_clone(), KEY_CONTEXT);
        let place = Place(MenuName::View, 60, order);
        menus.boxed_item_in(Text::new("tools.sides"), place, side.name, side.action);
    }
    // The menu bar of a Mac would take these keys from a text, so only the palette has them.
    for (order, (name, key, action, _)) in (20..).step_by(10).zip(presses()) {
        menus.shortcut(key, action.boxed_clone(), KEY_CONTEXT);
        menus.boxed_command(Place(MenuName::View, 70, order), name, action);
    }
    // The same key as `+` on many keyboards, without Shift.
    menus.shortcut("=", Box::new(CameraNearer), KEY_CONTEXT);
    // NOTE: gpui_platform_linux 0.3.0, `keystroke_from_xkb`: the number pad of Linux has these names.
    menus.shortcut("add", Box::new(CameraNearer), KEY_CONTEXT);
    menus.shortcut("subtract", Box::new(CameraFarther), KEY_CONTEXT);
}

/// Says why one of them can do nothing now.
pub(super) fn why_not(action: &dyn Action) -> Option<Text> {
    let is_side = all().iter().any(|side| side.action.partial_eq(action));
    let presses = presses();
    let press = presses.iter().find(|(_, _, own, _)| own.partial_eq(action));
    match press {
        Some((.., Way::Slide(..) | Way::Nearer(_))) => Some(Text::new("scene.no_scene")),
        Some(_) => Some(Text::new("tools.why_no_side")),
        None => is_side.then(|| Text::new("tools.why_no_side")),
    }
}

pub(super) fn marks(now: Option<Sight>) -> impl Iterator<Item = (Box<dyn Action>, State)> {
    all().into_iter().map(move |side| {
        let checked = now.is_some_and(|now| now.side == side.from);
        (side.action, State { checked, off: None })
    })
}

/// Lets a window hear them. A flat scene has no sides, and nothing to turn around.
pub(super) fn handle<E: InteractiveElement>(
    element: E,
    is_flat: bool,
    engine: &Entity<Engine>,
) -> E {
    let element = presses()
        .into_iter()
        .filter(|(.., way)| !is_flat || !matches!(way, Way::Turn(..)))
        .fold(element, |element, (_, _, action, way)| {
            super::on(element, action.as_ref(), engine, move |engine, cx| {
                let Some(step) = way.message(1.) else {
                    return;
                };
                let part = engine.part_of_a_step(&step, cx);
                if let Some(to) = way.message(part) {
                    engine.move_camera(to, cx);
                }
            })
        });
    let sides = all().into_iter().filter(|_| !is_flat);
    sides.fold(element, |element, side| {
        let to = side.from;
        super::on(element, side.action.as_ref(), engine, move |engine, cx| {
            engine.move_camera(CameraMove::Side(to), cx);
        })
    })
}

/// Returns the short name of a side.
pub(super) fn short(now: ViewSide) -> Text {
    let all = all();
    let side = all.iter().find(|side| side.from == now);
    side.map_or_else(|| Text::new("tools.perspective"), |side| side.short)
}

/// Puts the sides into a menu.
pub(super) fn items(menu: PopupMenu, now: ViewSide) -> PopupMenu {
    all().into_iter().fold(menu, |menu, side| {
        let item = PopupMenuItem::new(side.short)
            .checked(side.from == now)
            .action(side.action);
        menu.item(item)
    })
}

/// Makes the button that says which side it is, and opens the choice.
pub(super) fn bar(now: ViewSide, focus: &FocusHandle, cx: &App) -> impl IntoElement + use<> {
    let short = short(now);
    let name = Text::new("tools.side").with(&[("now", &SharedString::from(short))]);
    let focus = focus.clone();
    let longest = all().map(|side| side.short.into());
    button("side", None, steady(short, longest), name, cx)
        .dropdown_menu(move |menu, _, _| items(menu.action_context(focus.clone()), now))
}
