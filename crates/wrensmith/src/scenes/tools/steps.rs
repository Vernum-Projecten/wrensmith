// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! One step with a tool on an axis, for a person without a mouse. The desk makes it, as it does for an agent.

use gpui_kit::{Action, App, Entity, InteractiveElement, actions};
use wrensmith_link::message::{
    HandleSpace, HandleTool, MoveThings, Position, SceneAuthor, SnapSteps, ThingMove,
};

use crate::engine::Engine;
use crate::language::Text;
use crate::menus::{MenuName, Menus, Place};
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
    ]
);

/// A step, with its direction on each axis.
struct Step {
    name: Text,
    key: &'static str,
    action: Box<dyn Action>,
    way: [f32; 3],
}

fn all() -> [Step; 6] {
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
            [1., 0., 0.],
        ),
        step(
            Text::new("tools.step_back_x"),
            "left",
            Box::new(StepBackX),
            [-1., 0., 0.],
        ),
        step(
            Text::new("tools.step_y"),
            "pageup",
            Box::new(StepY),
            [0., 1., 0.],
        ),
        step(
            Text::new("tools.step_back_y"),
            "pagedown",
            Box::new(StepBackY),
            [0., -1., 0.],
        ),
        step(
            Text::new("tools.step_z"),
            "down",
            Box::new(StepZ),
            [0., 0., 1.],
        ),
        step(
            Text::new("tools.step_back_z"),
            "up",
            Box::new(StepBackZ),
            [0., 0., -1.],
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

/// Returns what a step does with a tool. Nothing for one that changes nothing.
fn by(tool: HandleTool, way: [f32; 3]) -> Option<ThingMove> {
    let steps = SnapSteps::default();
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
    let scene = now.scene_in_view();
    if scene.is_none_or(|scene| now.selected(scene).is_empty()) {
        return element;
    }
    all().into_iter().fold(element, |element, step| {
        let Some(by) = by(tool, step.way) else {
            return element;
        };
        super::on(element, step.action.as_ref(), engine, move |engine, cx| {
            let Some(scene) = engine.scene_in_view().cloned() else {
                return;
            };
            let gesture = engine.gesture(cx);
            let question = MoveThings {
                things: engine.selected(&scene).to_vec(),
                scene,
                by,
                space: HandleSpace::World,
                author: SceneAuthor::Person,
                gesture: Some(gesture),
            };
            let scenes = engine.scenes().clone();
            scenes.update(cx, |scenes, cx| scenes.change(question, cx));
        })
    })
}

#[cfg(test)]
mod tests {
    use wrensmith_link::message::{HandleTool, ThingMove};

    use super::{all, by};

    fn numbers(by: Option<ThingMove>) -> [f32; 3] {
        match by {
            Some(ThingMove::Move(by) | ThingMove::Scale(by)) => by.get(),
            _ => [0.; 3],
        }
    }

    #[test]
    fn a_step_and_a_step_back_leave_everything_as_it_was() {
        for steps in all().chunks(2) {
            let [there, back] = steps else { continue };
            let both = |tool| {
                let there = numbers(by(tool, there.way)).into_iter();
                there.zip(numbers(by(tool, back.way)))
            };
            assert!(both(HandleTool::Move).all(|(there, back)| (there + back).abs() < 1e-6));
            assert!(both(HandleTool::Scale).all(|(there, back)| (there * back - 1.).abs() < 1e-6));
        }
        let mut all = all().into_iter();
        assert!(all.all(|step| by(HandleTool::Select, step.way).is_none()));
    }
}
