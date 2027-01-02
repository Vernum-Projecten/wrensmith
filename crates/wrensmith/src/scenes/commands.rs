// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Save, undo and redo for the scene in the view: in the menus, by key and in the bar at the top.
//!
//! The whole window hears them. A text that has the focus takes undo and redo for itself first.

use std::cell::Cell;
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::base::LogicalStyledExt;
use gpui_kit::component::button::Button;
use gpui_kit::component::input::{Redo, Undo};
use gpui_kit::component::{Sizable, h_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    Action, App, Context, Entity, FutureExt as _, InteractiveElement, IntoElement, KeyContext,
    ParentElement, Render, Subscription, Window, actions, div, rems,
};
use wrensmith_link::message::{self, PathInProject};

use super::open::{OpenScenes, Opened, has_work, send_typed};
use super::things::{self, Then};
use crate::bars::{self, Spot};
use crate::engine::{Engine, Needs, in_order, in_order_with};
use crate::inspector;
use crate::language::Text;
use crate::menus::{MenuName, Menus, Place, WINDOW_CONTEXT};
use crate::pieces::{Flat, WithTip};
use crate::project::Project;
use crate::projects;

actions!(
    scene,
    [
        /// Writes the scene in the view to its file.
        Save,
        /// Writes every scene with unsaved work to its file, also one without a tab.
        SaveAll,
    ]
);

/// How long a save waits for the file of a colour.
const FILE: Duration = Duration::from_secs(5);

/// A narrower window has no room for the buttons, and the menus have them too.
const NARROW: f32 = 64.;

pub(crate) fn add_items(menus: &mut Menus) {
    menus.item_with_keys(
        Place(MenuName::File, 60, 10),
        Text::new("scene.save"),
        Save,
        "mod-s",
    );
    menus.item_with_keys(
        Place(MenuName::File, 60, 20),
        Text::new("scene.save_all"),
        SaveAll,
        "alt-mod-s",
    );
}

/// What the commands can do with the scene in the view.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Can {
    save: bool,
    undo: bool,
    redo: bool,
}

impl Can {
    /// Returns nothing while no open scene is in the view.
    fn of(project: &Entity<Project>, cx: &App) -> Option<Self> {
        let engine = project.read(cx).engine().read(cx);
        let (scenes, scene) = (engine.scenes().read(cx), engine.scene_in_view()?);
        match scenes.get(scene)? {
            Opened::IsOpen(state) => Some(Self {
                save: has_work(state) || scenes.has_typed(scene),
                // Undo takes a drag back too, and the first one of a scene is no step yet.
                undo: state.undo.is_some()
                    || engine.has_lost_a_selection(scene, cx)
                    || scenes.dragged(scene).is_some()
                    || scenes.has_typed(scene),
                redo: state.redo.is_some() || scenes.can_redo_typing(),
            }),
            _ => None,
        }
    }

    /// What the keys and the menus can do. What waits for a click can become a step, and only then the keys behind it
    /// count too. The buttons do not light up for that moment.
    fn heard(project: &Entity<Project>, cx: &App) -> Option<Self> {
        let is_waiting = project.read(cx).engine().read(cx).is_waiting();
        Self::of(project, cx).map(|can| Self {
            save: is_waiting || can.save,
            undo: is_waiting || can.undo,
            redo: is_waiting || can.redo,
        })
    }
}

/// Whether an open scene is in the view.
pub(super) fn has_scene(project: &Entity<Project>, cx: &App) -> bool {
    Can::of(project, cx).is_some()
}

/// Whether any open scene of the project has unsaved work.
fn can_save_all(project: &Entity<Project>, cx: &App) -> bool {
    let engine = project.read(cx).engine().read(cx);
    engine.is_waiting() || engine.scenes().read(cx).unsaved_now().next().is_some()
}

/// Says why a command can do nothing now.
pub(crate) fn why_not(action: &dyn Action, project: &Entity<Project>, cx: &App) -> Option<Text> {
    if action.partial_eq(&SaveAll) {
        return (!can_save_all(project, cx)).then(|| Text::new("scene.all_saved"));
    }
    if !action.partial_eq(&Save) {
        return super::tools::why_not_now(action, project.read(cx).engine().read(cx));
    }
    match Can::of(project, cx) {
        None => Some(Text::new("scene.no_scene")),
        Some(can) => (!can.save).then(|| Text::new("scene.all_saved")),
    }
}

/// Draws a view again when the commands can do something else than before.
pub(crate) fn follow<V: 'static>(
    project: &Entity<Project>,
    cx: &mut Context<V>,
) -> [Subscription; 2] {
    let engine = project.read(cx).engine().clone();
    let scenes = engine.read(cx).scenes().clone();
    let look = || {
        let can = |project: &_, cx: &App| (Can::heard(project, cx), can_save_all(project, cx));
        let last = Cell::new(can(project, cx));
        let project = project.clone();
        move |cx: &mut Context<V>| {
            let now = can(&project, cx);
            if last.replace(now) != now {
                cx.notify();
            }
        }
    };
    let (of_engine, of_scenes) = (look(), look());
    [
        cx.observe(&engine, move |_, _, cx| of_engine(cx)),
        cx.observe(&scenes, move |_, _, cx| of_scenes(cx)),
    ]
}

/// A way through the steps of undo.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Way {
    Back,
    On,
}

/// Goes a step back or on in a scene, and selects what that step was about.
pub(crate) fn travel(engine: &Entity<Engine>, scene: PathInProject, way: Way, cx: &mut App) {
    let (own, about) = (engine.clone(), scene.clone());
    let needs = Needs::TheOneBefore(scene.clone());
    in_order(engine, needs, cx, move |cx| match way {
        // A drag that goes on is newer than any click.
        Way::Back
            if own.read(cx).scenes().read(cx).dragged(&scene).is_none()
                && own.update(cx, |engine, cx| engine.select_the_lost(&scene, cx)) => {}
        Way::Back => things::ask(own, message::Undo { scene }, about, Then::Nothing, cx),
        Way::On => things::ask(own, message::Redo { scene }, about, Then::Nothing, cx),
    });
}

/// Does the same in the scene in the view.
fn act(project: &Entity<Project>, way: Way) -> impl Fn(&mut App) + 'static {
    let project = project.clone();
    move |cx| {
        let engine = project.read(cx).engine().clone();
        let scene = engine.read(cx).scene_in_view().cloned();
        if let Some(scene) = scene {
            travel(&engine, scene, way, cx);
        }
    }
}

/// Saves after what stands in the fields is on its way to the desk. Only the colour of a shape takes a moment, because
/// its file comes first.
fn after_typed(
    scenes: &Entity<OpenScenes>,
    window: &mut Window,
    cx: &mut App,
    save: impl FnOnce(&mut OpenScenes, &mut Context<OpenScenes>) + 'static,
) {
    let Some(wait) = send_typed(scenes, Some(window), cx).wait else {
        scenes.update(cx, save);
        return;
    };
    let scenes = scenes.downgrade();
    cx.spawn(async move |cx| {
        let clock = cx.background_executor().clone();
        // A disk that gives no answer holds up no save.
        drop(wait.with_timeout(FILE, &clock).await);
        // Fails when the window closed in the meantime.
        drop(scenes.update(cx, save));
    })
    .detach();
}

/// Saves a scene with what still stands in a field.
pub(crate) fn save(
    scenes: &Entity<OpenScenes>,
    scene: &PathInProject,
    window: &mut Window,
    cx: &mut App,
) {
    let scene = scene.clone();
    after_typed(scenes, window, cx, move |scenes, cx| {
        scenes.save_shown(&scene, cx);
    });
}

/// Saves every scene with work, also those without a tab.
fn save_all(scenes: &Entity<OpenScenes>, window: &mut Window, cx: &mut App) {
    // A text that was sent is in no field any more, and the news of its edit comes later.
    let all: Vec<_> = scenes.read(cx).unsaved_now().cloned().collect();
    after_typed(scenes, window, cx, move |scenes, cx| {
        for scene in all {
            scenes.save_shown(&scene, cx);
        }
    });
}

fn save_in_view(project: &Entity<Project>) -> impl Fn(&mut Window, &mut App) + 'static {
    let project = project.clone();
    move |window, cx| {
        let engine = project.read(cx).engine().clone();
        let Some(scene) = engine.read(cx).scene_in_view().cloned() else {
            return;
        };
        let scenes = engine.read(cx).scenes().clone();
        in_order_with(&engine, Needs::Nothing, window, cx, move |window, cx| {
            save(&scenes, &scene, window, cx);
        });
    }
}

/// Whether a text has the focus.
///
/// NOTE: gpui-base 1.2.0, `InputBaseState::undo`: a text without a step hands undo on to the window.
pub(super) fn is_in_text(window: &Window) -> bool {
    window.context_stack().iter().any(|it| it.contains("Input"))
}

/// Does what the keys do while a field beside the view has the focus: first the typing, then the scene. Anywhere else
/// it is about the scene.
fn replay(action: &dyn Action, of_scene: impl Fn(&mut App), window: &mut Window, cx: &mut App) {
    let is_in_field = |it: &KeyContext| it.contains(inspector::CONTEXT);
    if window.context_stack().iter().any(is_in_field) {
        window.dispatch_action(action.boxed_clone(), cx);
    } else {
        of_scene(cx);
    }
}

/// Lets a window hear the commands. One that would do nothing has no handler, so the menus show it grey.
pub(crate) fn handle<E: InteractiveElement + FluentBuilder>(
    element: E,
    project: &Entity<Project>,
    cx: &App,
) -> E {
    let engine = project.read(cx).engine().clone();
    let element = element.when(can_save_all(project, cx), |it| {
        it.on_action(move |_: &SaveAll, window, cx| {
            let scenes = engine.read(cx).scenes().clone();
            in_order_with(&engine, Needs::Nothing, window, cx, move |window, cx| {
                save_all(&scenes, window, cx);
            });
        })
    });
    let Some(can) = Can::heard(project, cx) else {
        return element;
    };
    let save = save_in_view(project);
    let undo = act(project, Way::Back);
    let redo = act(project, Way::On);
    element
        .when(can.save, |it| {
            it.on_action(move |_: &Save, window, cx| save(window, cx))
        })
        .when(can.undo, |it| {
            it.on_action(move |_: &Undo, window, cx| {
                if !is_in_text(window) {
                    undo(cx);
                }
            })
        })
        .when(can.redo, |it| {
            it.on_action(move |_: &Redo, window, cx| {
                if !is_in_text(window) {
                    redo(cx);
                }
            })
        })
}

/// The buttons in the bar at the top. They are about the scene, also while a text has the focus.
struct EditBar {
    /// Nothing in the start screen.
    project: Option<Entity<Project>>,
    _changes: Option<[Subscription; 2]>,
}

pub(super) fn add(cx: &mut App) {
    bars::add(
        Spot::Edit,
        |window, cx: &mut Context<EditBar>| {
            let project = projects::of_window(window, cx);
            let changes = project.as_ref().map(|project| follow(project, cx));
            EditBar {
                project,
                _changes: changes,
            }
        },
        cx,
    );
}

impl Render for EditBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_narrow = window.viewport_size().width < rems(NARROW).to_pixels(window.rem_size());
        let project = self.project.as_ref().filter(|_| !is_narrow);
        // Without a scene there is nothing to save, and a bar shows only what works.
        let Some((project, can)) = project.and_then(|it| Some((it, Can::of(it, cx)?))) else {
            return div().into_any_element();
        };
        let button = |id, icon, name: Text, keys: &dyn Action, off: Option<Text>| {
            let button = Button::new(id)
                .flat(cx)
                .small()
                .icon(icon)
                .accessibility_label(name);
            match off {
                None => button.with_tip_and_keys(name, keys, WINDOW_CONTEXT),
                Some(_) => button.off_because(off),
            }
        };
        let save = save_in_view(project);
        let undo = act(project, Way::Back);
        let redo = act(project, Way::On);
        let off = |can: bool, why| (!can).then_some(why);
        h_flex()
            .flex_row_dir(cx)
            .child(
                button(
                    "bar-save",
                    IconName::Save,
                    Text::new("scene.save"),
                    &Save,
                    off(can.save, Text::new("scene.all_saved")),
                )
                .on_click(move |_, window, cx| save(window, cx)),
            )
            .child(
                button(
                    "bar-undo",
                    IconName::Undo2,
                    Text::new("menu.edit.undo"),
                    &Undo,
                    off(can.undo, Text::new("scene.no_undo")),
                )
                .on_click(move |_, window, cx| replay(&Undo, &undo, window, cx)),
            )
            .child(
                button(
                    "bar-redo",
                    IconName::Redo2,
                    Text::new("menu.edit.redo"),
                    &Redo,
                    off(can.redo, Text::new("scene.no_redo")),
                )
                .on_click(move |_, window, cx| replay(&Redo, &redo, window, cx)),
            )
            .into_any_element()
    }
}
