// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! One step with a tool on an axis, for a person without a mouse. The desk makes it, as it does for an agent.

use gpui_kit::{Action, App, Context, Entity, InteractiveElement, actions};
use wrensmith_link::message::{
    HandleTool, MoveThings, PathInProject, Position, SceneAuthor, SnapSteps, ThingMove,
};

use super::{PutOnTheGround, aim, line_up};
use crate::engine::{Apart, Engine, Needs, in_order, refuse, steps_of};
use crate::language::Text;
use crate::menus::{MenuName, Menus, Place};
use crate::scenes::hidden;
use crate::scenes::view::KEY_CONTEXT;

actions!(
    scene,
    [
        /// Takes a step with the tool on the X axis.
        StepX,
        /// Takes a step back with the tool on the X axis.
        StepBackX,
        /// Takes a step with the tool on the Y axis.
        StepY,
        /// Takes a step back with the tool on the Y axis.
        StepBackY,
        /// Takes a step with the tool on the Z axis.
        StepZ,
        /// Takes a step back with the tool on the Z axis.
        StepBackZ,
        /// Makes the selection one step larger on all sides.
        Grow,
        /// Makes the selection one step smaller on all sides.
        Shrink,
    ]
);

/// Where a step goes.
#[derive(Clone, Copy)]
enum Way {
    /// On an axis, with the tool. The numbers are for X, Y and Z.
    Axis([f32; 3]),
    /// Larger with 1 and smaller with -1, whatever the tool is.
    AllSides(f32),
}

struct Step {
    name: Text,
    key: &'static str,
    action: Box<dyn Action>,
    way: Way,
}

fn all() -> [Step; 8] {
    let step = |name, key, action: Box<dyn Action>, way| Step {
        name,
        key,
        action,
        way,
    };
    [
        step(
            Text::new("tools.step_x"),
            "right",
            Box::new(StepX),
            Way::Axis([1., 0., 0.]),
        ),
        step(
            Text::new("tools.step_back_x"),
            "left",
            Box::new(StepBackX),
            Way::Axis([-1., 0., 0.]),
        ),
        step(
            Text::new("tools.step_y"),
            "pageup",
            Box::new(StepY),
            Way::Axis([0., 1., 0.]),
        ),
        step(
            Text::new("tools.step_back_y"),
            "pagedown",
            Box::new(StepBackY),
            Way::Axis([0., -1., 0.]),
        ),
        step(
            Text::new("tools.step_z"),
            "down",
            Box::new(StepZ),
            Way::Axis([0., 0., 1.]),
        ),
        step(
            Text::new("tools.step_back_z"),
            "up",
            Box::new(StepBackZ),
            Way::Axis([0., 0., -1.]),
        ),
        step(
            Text::new("tools.grow"),
            "shift-pageup",
            Box::new(Grow),
            Way::AllSides(1.),
        ),
        step(
            Text::new("tools.shrink"),
            "shift-pagedown",
            Box::new(Shrink),
            Way::AllSides(-1.),
        ),
    ]
}

pub(super) fn add_items(menus: &mut Menus) {
    for (order, step) in (110..).step_by(10).zip(all()) {
        menus.shortcut(step.key, step.action.boxed_clone(), KEY_CONTEXT);
        menus.boxed_command(Place(MenuName::Edit, 40, order), step.name, step.action);
    }
}

/// Says why a step can do nothing now.
pub(super) fn why_not(action: &dyn Action) -> Option<Text> {
    let is_step = all().iter().any(|step| step.action.partial_eq(action));
    is_step.then(|| Text::new("tools.why_no_step"))
}

/// Says why a step leaves what is selected where it is.
fn why_still(engine: &Engine, scene: &PathInProject) -> Option<Text> {
    hidden::why_not(engine, scene, &[Apart::Hidden, Apart::Locked])
}

/// Says why a step that the window hears does nothing.
pub(super) fn why_not_now(action: &dyn Action, engine: &Engine) -> Option<Text> {
    let is_step = all().iter().any(|step| step.action.partial_eq(action));
    let moves = is_step
        || action.partial_eq(&PutOnTheGround)
        || aim::is_one(action)
        || line_up::is_one(action);
    let scene = engine.scene_in_view().filter(|_| moves)?;
    why_still(engine, scene)
}

/// Returns what a step does with a tool. Nothing for one that changes nothing.
fn by(tool: HandleTool, way: Way, steps: SnapSteps) -> Option<ThingMove> {
    let (tool, way) = match way {
        Way::Axis(way) => (tool, way),
        Way::AllSides(way) => (HandleTool::Scale, [way; 3]),
    };
    match tool {
        HandleTool::Move => {
            let [x, y, z] = way.map(|way| way * steps.distance.get());
            Position::new(x, y, z).map(ThingMove::Move)
        }
        HandleTool::Turn => {
            let [x, y, z] = way;
            let (axis, degrees) = (Position::new(x, y, z)?, steps.angle);
            Some(ThingMove::Turn { axis, degrees })
        }
        HandleTool::Scale => {
            // A step back takes exactly away what a step gave.
            let [x, y, z] = way.map(|way| (1. + steps.scale.get()).powf(way));
            Position::new(x, y, z).map(ThingMove::Scale)
        }
        _ => None,
    }
}

/// Lets a window hear the steps, while something is selected and the tool can do something with it.
pub(super) fn handle<E: InteractiveElement>(
    element: E,
    tool: HandleTool,
    engine: &Entity<Engine>,
    cx: &App,
) -> E {
    let now = engine.read(cx);
    all().into_iter().fold(element, |element, step| {
        let Some(by) = by(tool, step.way, steps_of(now.tools().snap)) else {
            return element;
        };
        super::on(element, step.action.as_ref(), engine, move |engine, cx| {
            take(engine, by.clone(), cx);
        })
    })
}

/// Moves what is selected. All steps while a key stays down are one step of undo.
pub(super) fn take(engine: &mut Engine, by: ThingMove, cx: &mut Context<Engine>) {
    let Some(scene) = engine.scene_in_view().cloned() else {
        return;
    };
    let (gesture, space) = (engine.gesture(cx), engine.tools().space);
    let (own, needs) = (cx.entity(), Needs::Choice(scene.clone()));
    // The engine is busy until then.
    cx.defer(move |cx| {
        in_order(&own.clone(), needs, cx, move |cx| {
            let engine = own.read(cx);
            let things = engine.selected(&scene).to_vec();
            // A click before it can have chosen something else, and a shape would lie around the eye.
            let has_no_aim = by == (ThingMove::ToTheView {}) && engine.aim(&scene).is_none();
            if things.is_empty() || has_no_aim {
                return;
            }
            if let Some(why) = why_still(engine, &scene) {
                return refuse(&own, &scene, why, cx);
            }
            let question = MoveThings {
                things,
                scene,
                by,
                space,
                author: SceneAuthor::Person,
                gesture: Some(gesture),
            };
            let scenes = engine.scenes().clone();
            scenes.update(cx, |scenes, cx| scenes.change(question, cx));
        });
    });
}

#[cfg(test)]
mod tests {
    use wrensmith_link::message::{HandleTool, SnapSteps, ThingMove};

    use super::{Way, all, by};

    fn numbers(by: Option<&ThingMove>) -> [f32; 3] {
        match by {
            Some(ThingMove::Move(by) | ThingMove::Scale(by)) => by.get(),
            _ => [0.; 3],
        }
    }

    #[test]
    fn a_step_and_a_step_back_leave_everything_as_it_was() {
        let steps = SnapSteps::default();
        for pair in all().chunks(2) {
            let [there, back] = pair else { continue };
            let both = |tool| {
                let there = numbers(by(tool, there.way, steps).as_ref()).into_iter();
                there.zip(numbers(by(tool, back.way, steps).as_ref()))
            };
            if matches!(there.way, Way::Axis(_)) {
                assert!(both(HandleTool::Move).all(|(there, back)| (there + back).abs() < 1e-6));
            }
            assert!(both(HandleTool::Scale).all(|(there, back)| (there * back - 1.).abs() < 1e-6));
        }
        let with_select = all()
            .into_iter()
            .filter(|step| by(HandleTool::Select, step.way, steps).is_some());
        assert_eq!(
            with_select.count(),
            2,
            "only all sides at once need no tool"
        );
    }
}
