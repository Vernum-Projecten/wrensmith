// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The tools for the handles in the 3D view: their commands, their keys and the bar over the picture.
//!
//! - `steps`: the same with the keys, one step at a time

mod steps;

use gpui_kit::assets::IconName;
use gpui_kit::base::LogicalStyledExt;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::toolbar::{Toolbar, ToolbarGroup};
use gpui_kit::component::{ActiveTheme, Sizable};
use gpui_kit::{
    Action, ClickEvent, Context, InteractiveElement, IntoElement, ParentElement, Styled, actions,
    div,
};
use wrensmith_link::message::HandleTool;

use super::view::{KEY_CONTEXT, SceneView};
use crate::language::Text;
use crate::menus::{MenuName, Menus, Place};
use crate::pieces::{WithTip, at_start};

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
        menus.boxed_command(Place(MenuName::Edit, 40, order), tool.name, tool.action);
    }
    steps::add_items(menus);
}

/// Says why one of the commands can do nothing now.
pub(crate) fn why_not(action: &dyn Action) -> Option<Text> {
    let is_tool = all().iter().any(|tool| tool.action.partial_eq(action));
    let why = is_tool.then(|| Text::new("tools.why_no_tool"));
    why.or_else(|| steps::why_not(action))
}

/// Lets the view hear the commands. Call it only while the scene has handles.
pub(super) fn handle<E: InteractiveElement>(
    element: E,
    now: HandleTool,
    has_selection: bool,
    cx: &Context<SceneView>,
) -> E {
    let element = if has_selection {
        steps::handle(element, now, cx)
    } else {
        element
    };
    all().into_iter().fold(element, |element, tool| {
        let take = cx.listener(move |this, (): &(), _, cx| {
            if this.held.is_busy() {
                cx.propagate();
            } else {
                this.engine
                    .update(cx, |engine, cx| engine.take_tool(tool.does, cx));
            }
        });
        element.on_boxed_action(tool.action.as_ref(), move |_, window, cx| {
            take(&(), window, cx);
        })
    })
}

/// Makes the bar that lies over the picture.
pub(super) fn bar(now: HandleTool, cx: &Context<SceneView>) -> impl IntoElement {
    let group = ToolbarGroup::new("tool")
        .label(Text::new("tools.tools"))
        .flex()
        .flex_row_dir(cx)
        .gap_1();
    let group = all().into_iter().fold(group, |group, tool| {
        let is_chosen = tool.does == now;
        let button = Button::new(tool.id)
            .small()
            .icon(tool.icon)
            .accessibility_label(tool.name)
            .aria_selected(is_chosen)
            .with_tip_and_keys(tool.name, tool.action.as_ref(), KEY_CONTEXT)
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                this.engine
                    .update(cx, |engine, cx| engine.take_tool(tool.does, cx));
                if !event.is_keyboard() {
                    // The next key belongs to the view.
                    this.focus.focus(window, cx);
                }
            }));
        group.content(if is_chosen {
            button.primary()
        } else {
            button.ghost()
        })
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
        .child(Toolbar::new("tools").content(group));
    at_start(bar, cx).absolute().top_0().p_2()
}
