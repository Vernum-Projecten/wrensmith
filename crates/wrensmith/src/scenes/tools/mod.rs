// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The tools for the handles in the 3D view: their commands, their keys and the bar over the picture.
//!
//! - `axes`: whose axes the handles follow
//! - `camera`: its way to what is selected
//! - `snapping`: whether they go in steps, and how large
//! - `steps`: the same with the keys, one step at a time

mod axes;
mod camera;
mod snapping;
mod steps;

use gpui_kit::assets::IconName;
use gpui_kit::base::LogicalStyledExt;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::toolbar::{Toolbar, ToolbarGroup};
use gpui_kit::component::{ActiveTheme, Sizable};
use gpui_kit::{
    Action, App, ClickEvent, Context, Entity, FocusHandle, InteractiveElement, IntoElement,
    ParentElement, Styled, Subscription, Window, actions, div,
};
use wrensmith_link::message::{HandleTool, ViewChange};

use super::view::{KEY_CONTEXT, SceneView};
use crate::engine::{Engine, Tools};
use crate::language::Text;
use crate::menus::{self, MenuName, Menus, Place, State};
use crate::pieces::{Flat, WithTip, at_start};
use crate::project::Project;

actions!(
    scene,
    [
        /// Lets a click only select.
        SelectTool,
        /// Shows the handles that move things.
        MoveTool,
        /// Shows the handles that turn things.
        TurnTool,
        /// Shows the handles that make things larger and smaller.
        ScaleTool,
    ]
);

/// One tool, for its button, its command and its key.
struct Tool {
    does: HandleTool,
    id: &'static str,
    name: Text,
    icon: IconName,
    key: &'static str,
    action: Box<dyn Action>,
}

fn all() -> [Tool; 4] {
    [
        Tool {
            does: HandleTool::Select,
            id: "select",
            name: Text::new("tools.select"),
            icon: IconName::MousePointer2,
            key: "q",
            action: Box::new(SelectTool),
        },
        Tool {
            does: HandleTool::Move,
            id: "move",
            name: Text::new("tools.move"),
            icon: IconName::Move,
            key: "w",
            action: Box::new(MoveTool),
        },
        Tool {
            does: HandleTool::Turn,
            id: "turn",
            name: Text::new("tools.turn"),
            icon: IconName::RotateCw,
            key: "e",
            action: Box::new(TurnTool),
        },
        Tool {
            does: HandleTool::Scale,
            id: "scale",
            name: Text::new("tools.scale"),
            icon: IconName::MoveDiagonal,
            key: "r",
            action: Box::new(ScaleTool),
        },
    ]
}

pub(crate) fn add_items(menus: &mut Menus) {
    for (order, tool) in (10..).step_by(10).zip(all()) {
        menus.shortcut(tool.key, tool.action.boxed_clone(), KEY_CONTEXT);
        menus.boxed_item(Place(MenuName::Edit, 40, order), tool.name, tool.action);
    }
    axes::add_items(menus);
    snapping::add_items(menus);
    camera::add_items(menus);
    steps::add_items(menus);
}

/// Says why one of the commands can do nothing now.
pub(crate) fn why_not(action: &dyn Action) -> Option<Text> {
    let is_tool = all().iter().any(|tool| tool.action.partial_eq(action));
    let why = (is_tool || axes::is_one(action) || snapping::is_one(action))
        .then(|| Text::new("tools.why_no_tool"));
    why.or_else(|| steps::why_not(action))
        .or_else(|| camera::why_not(action))
}

/// Says why one of them does nothing with what is selected, although the window hears it.
pub(crate) fn why_not_now(action: &dyn Action, engine: &Engine) -> Option<Text> {
    steps::why_not_now(action, engine)
}

/// Lets a window hear the commands for the scene in its view. Only the camera moves where no handles are.
pub(crate) fn handle<E: InteractiveElement>(element: E, project: &Entity<Project>, cx: &App) -> E {
    let engine = project.read(cx).engine();
    if !engine.read(cx).is_in_view() {
        return element;
    }
    let element = camera::handle(element, engine);
    let Some(now) = engine.read(cx).tools().tool else {
        return element;
    };
    let element = all().into_iter().fold(element, |element, tool| {
        let does = tool.does;
        on(element, tool.action.as_ref(), engine, move |engine, cx| {
            engine.change_view(ViewChange::Tool(does), cx);
        })
    });
    let element = axes::handle(element, engine);
    let element = snapping::handle(element, engine);
    steps::handle(element, now, engine, cx)
}

/// Does something for a command, or hands the key on while the camera flies with it.
fn on<E: InteractiveElement>(
    element: E,
    action: &dyn Action,
    engine: &Entity<Engine>,
    what: impl Fn(&mut Engine, &mut Context<Engine>) + 'static,
) -> E {
    let engine = engine.clone();
    element.on_boxed_action(action, move |_, _, cx| {
        if engine.read(cx).is_busy() {
            cx.propagate();
        } else {
            engine.update(cx, |engine, cx| what(engine, cx));
        }
    })
}

/// Draws a window again when the tools can do something else than before, and marks the tool in the menus.
pub(crate) fn follow<V: 'static>(
    project: &Entity<Project>,
    window: &mut Window,
    cx: &mut Context<V>,
) -> [Subscription; 2] {
    let engine = project.read(cx).engine().clone();
    let of_window = engine.clone();
    let mut last = None;
    [
        cx.observe_in(&engine, window, move |_, engine, window, cx| {
            let engine = engine.read(cx);
            let selected = engine.scene_in_view().map(|scene| engine.selected(scene));
            let has_selection = selected.is_some_and(|it| !it.is_empty());
            let now = (engine.tools(), engine.is_in_view(), has_selection);
            if last.replace(now) != Some(now) {
                mark(now.0, window, cx);
                cx.notify();
            }
        }),
        cx.observe_window_activation(window, move |_, window, cx| {
            mark(of_window.read(cx).tools(), window, cx);
        }),
    ]
}

fn mark(now: Tools, window: &Window, cx: &mut App) {
    if window.is_window_active() {
        let marks = all().into_iter().map(|tool| {
            let checked = now.tool == Some(tool.does);
            (tool.action, State { checked, off: None })
        });
        let axes = axes::marks(now.tool.map(|_| now.space));
        menus::mark(marks.chain(axes).chain(snapping::marks(&now)).collect(), cx);
    }
}

/// Shows whether a button of the bar is on. The usual colour of a main button is too dark for a shape on a dark bar.
fn marked(button: Button, is_on: bool, cx: &App) -> Button {
    let button = button.aria_selected(is_on);
    if is_on {
        button.primary().bg(cx.theme().primary)
    } else {
        button.flat(cx)
    }
}

/// Makes the bar that lies over the picture.
pub(super) fn bar(now: Tools, focus: &FocusHandle, cx: &Context<SceneView>) -> impl IntoElement {
    let group = ToolbarGroup::new("tool")
        .label(Text::new("tools.tools"))
        .flex()
        .flex_row_dir(cx)
        .gap_1();
    let group = all().into_iter().fold(group, |group, tool| {
        let is_chosen = now.tool == Some(tool.does);
        let button = Button::new(tool.id)
            .small()
            .icon(tool.icon)
            .accessibility_label(tool.name)
            .with_tip_and_keys(tool.name, tool.action.as_ref(), KEY_CONTEXT)
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                let tool = ViewChange::Tool(tool.does);
                this.engine
                    .update(cx, |engine, cx| engine.change_view(tool, cx));
                if !event.is_keyboard() {
                    // The next key belongs to the view.
                    this.focus.focus(window, cx);
                }
            }));
        group.content(marked(button, is_chosen, cx))
    });
    let bar = div()
        // The view behind it hears nothing of the pointer.
        .occlude()
        .bg(cx.theme().popover)
        .text_color(cx.theme().popover_foreground)
        .border_1()
        .border_color(cx.theme().border)
        .rounded(cx.theme().radius_lg)
        .shadow_md()
        .child(
            // In a narrow view the rest goes on in the next line.
            snapping::buttons(now, focus, cx).into_iter().fold(
                Toolbar::new("tools")
                    .flex_wrap()
                    .content(group)
                    .content(axes::button(now.space, focus, cx)),
                Toolbar::content,
            ),
        );
    at_start(bar, cx).absolute().top_0().max_w_full().p_2()
}
