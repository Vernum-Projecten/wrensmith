// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The window "Add": a list of what a person can put into the scene in the view. It comes where they look.

mod things;

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::base::TestSupportExt;
use gpui_kit::component::command::{Command, CommandGroup, CommandItem, CommandState};
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::notification::NotificationType;
use gpui_kit::component::{ActiveTheme, Sizable, WindowExt, h_flex, v_flex};
use gpui_kit::{
    Action, App, AppContext, AsyncApp, Entity, Focusable, Global, InteractiveElement,
    ParentElement, SharedString, Styled, Window, WindowId, actions, div,
};
use wrensmith_link::app::Engine as Link;
use wrensmith_link::message::{
    EditScene, ListThings, PathInProject, ReadView, SceneAuthor, SceneCommand, SceneEdit, Select,
    SelectHow, SelectWhat, ThingHolder, ThingPlace, ViewState,
};
use wrensmith_project::{scenes, shapes};

use super::commands::has_scene;
use crate::language::Text;
use crate::layouts::give_back;
use crate::menus::{self, MenuName, Menus, Place};
use crate::messages::{self, Message, Topic, words};
use crate::palette;
use crate::project::Project;
use crate::theme::{TextSizes, scaled};
use things::{Ground, Group, Thing};

actions!(
    scene,
    [
        /// Shows what a person can add to the scene in the view.
        Add,
    ]
);

/// How long the view has for an answer. Without one, the thing comes to the middle of the scene.
const ANSWERS: Duration = Duration::from_secs(2);

/// The most things that the desk names at once.
const MOST: u32 = 1000;

pub(crate) fn add_items(menus: &mut Menus) {
    menus.item_with_keys(
        Place(MenuName::Add, 10, 10),
        Text::new("add.command"),
        Add,
        "mod-shift-a",
    );
}

/// Says why the command can do nothing now.
pub(crate) fn why_not(action: &dyn Action, project: &Entity<Project>, cx: &App) -> Option<Text> {
    (action.partial_eq(&Add) && !has_scene(project, cx)).then(|| Text::new("scene.no_scene"))
}

/// Lets a window hear the command while a scene is in the view.
pub(crate) fn handle<E: InteractiveElement>(element: E, project: &Entity<Project>, cx: &App) -> E {
    if !has_scene(project, cx) {
        return element;
    }
    let project = project.clone();
    element.on_action(move |_: &Add, window, cx| {
        let project = project.clone();
        menus::close_open(window, cx, move |window, cx| open(&project, window, cx));
    })
}

/// The windows whose list waits for the view.
#[derive(Default)]
struct OnItsWay(BTreeSet<WindowId>);

impl Global for OnItsWay {}

/// Where a new thing goes.
struct Target {
    project: Entity<Project>,
    scene: PathInProject,
    link: Option<Arc<Link>>,
    ground: Ground,
}

fn open(project: &Entity<Project>, window: &mut Window, cx: &mut App) {
    let engine = project.read(cx).engine().read(cx);
    let Some(scene) = engine.scene_in_view().cloned() else {
        return;
    };
    let link = engine.link();
    let id = window.window_handle().window_id();
    if !cx.default_global::<OnItsWay>().0.insert(id) {
        return;
    }
    let view = link.as_ref().map(|link| link.ask(ReadView {}, ANSWERS));
    let project = project.clone();
    window
        .spawn(cx, async move |cx| {
            let view = match view {
                Some(view) => view.await.ok(),
                None => None,
            };
            // Fails when the window closed in the meantime.
            drop(cx.update(|window, cx| {
                cx.default_global::<OnItsWay>().0.remove(&id);
                let target = Target {
                    project,
                    scene,
                    link,
                    ground: view.map_or_else(Ground::default, |view| Ground::in_view(view.camera)),
                };
                show(target, view, window, cx);
            }));
        })
        .detach();
}

fn show(target: Target, view: Option<ViewState>, window: &mut Window, cx: &mut App) {
    // Everything in the list is for a scene with depth.
    let things: &[Thing] = match view {
        Some(view) if view.is_flat => &[],
        _ => &Thing::ALL,
    };
    let list = cx.new(|cx| CommandState::new(window, cx));
    let target = Arc::new(target);
    let before = window.focused(cx);
    let field = list.clone();
    window.open_dialog(cx, move |dialog, window, cx| {
        let (list, target) = (list.clone(), Arc::clone(&target));
        dialog
            .close_button(false)
            .on_close(give_back(before.clone()))
            .p_0()
            .width(scaled(560., cx))
            .margin_top(palette::top(window, cx))
            .content(move |content, window, cx| {
                let command = command(&list, things, Arc::clone(&target), window, cx);
                content.child(div().id("add").test_support().child(command))
            })
    });
    // The dialog takes the focus when it is there.
    window.on_next_frame(move |window, cx| field.focus_handle(cx).focus(window, cx));
}

/// Builds the list with a heading for each group. GPUI Kit searches in it, also by the name of a group.
fn command(
    list: &Entity<CommandState>,
    things: &'static [Thing],
    target: Arc<Target>,
    window: &Window,
    cx: &App,
) -> Command {
    let of = move |group: Group| things.iter().filter(move |thing| thing.group() == group);
    let groups = Group::ALL.map(|group| {
        let items = of(group).map(|thing| {
            CommandItem::new()
                .label(thing.name())
                .icon(thing.icon())
                .keywords([SharedString::from(group.name())])
        });
        CommandGroup::new().label(group.name()).items(items)
    });
    let command = Command::new(list)
        .large()
        .bordered(false)
        .rounded(cx.theme().radius_lg)
        .highlight_matches(true)
        .placeholder(Text::new("add.placeholder"))
        .aria_label(Text::new("add.placeholder"))
        .max_h(palette::height(window, cx))
        .on_confirm(move |index, window, cx| {
            let group = Group::ALL.get(index.section);
            if let Some(thing) = group.and_then(|group| of(*group).nth(index.row)) {
                window.close_dialog(cx);
                add(*thing, &target, cx);
            }
        })
        .empty(move |_, _, _| {
            let words = if things.is_empty() {
                Text::new("add.only_with_depth")
            } else {
                Text::new("add.nothing")
            };
            v_flex()
                .items_center()
                .p_6()
                .text_normal()
                .child(LiveRegion::new("nothing", words))
        })
        .footer(|_, _, cx| {
            let words = [Text::new("add.arrows"), Text::new("add.enter")];
            h_flex()
                .flex_wrap()
                .gap_x_4()
                .px_4()
                .py_2()
                .border_t_1()
                .border_color(cx.theme().border)
                .text_small()
                .text_color(cx.theme().muted_foreground)
                .children(words.map(SharedString::from))
        });
    groups.into_iter().fold(command, Command::group)
}

/// Puts a thing into the scene and selects it.
fn add(thing: Thing, target: &Arc<Target>, cx: &mut App) {
    let target = Arc::clone(target);
    cx.spawn(async move |cx| {
        if let Err(why) = bring_and_edit(thing, &target, cx).await {
            cx.update(|cx| {
                let message = Message {
                    topic: Topic::NotAdded,
                    kind: NotificationType::Error,
                    title: words(Text::new("add.failed.title")),
                    lines: vec![words(why)],
                    offers: Vec::new(),
                    on_close: None,
                };
                messages::show(message, cx);
            });
        }
    })
    .detach();
}

async fn bring_and_edit(thing: Thing, target: &Target, cx: &AsyncApp) -> Result<(), Text> {
    if thing.needs_shapes() {
        let place = target.project.read_with(cx, |project, _| {
            Some((project.trusted()?.root().clone(), project.game_folder()?))
        });
        let brought = match place {
            Some((root, game)) => {
                let work =
                    async move { shapes::bring(&root, &game.join(Path::new(scenes::ASSETS))) };
                cx.background_executor().spawn(work).await
            }
            None => return Err(Text::new("add.failed.scene")),
        };
        if let Err(error) = brought {
            tracing::warn!(%error, "the shapes did not get into the project");
            return Err(Text::new("add.failed.file"));
        }
    }
    let opened = target
        .project
        .read_with(cx, |project, cx| project.engine().read(cx).scenes().clone());
    let scene = || target.scene.clone();
    let there = opened.read_with(cx, |opened, _| {
        opened.ask(ListThings {
            scene: scene(),
            of: ThingHolder::Top,
            from: 0,
            most: MOST,
        })
    });
    let has_camera = match there {
        Some(there) => there.answer().await.is_ok_and(|there| {
            let mut things = there.things.iter();
            things.any(|one| things::is_camera(&one.parts))
        }),
        None => false,
    };
    let edit = SceneEdit::Add {
        place: ThingPlace::LastIn(ThingHolder::Top),
        things: thing.written(target.ground, has_camera),
    };
    let edited = opened.read_with(cx, |opened, _| {
        opened.ask(EditScene {
            scene: scene(),
            command: SceneCommand {
                name: None,
                author: SceneAuthor::Person,
                edits: vec![edit],
                gesture: None,
            },
        })
    });
    let Some(edited) = edited else {
        return Err(Text::new("add.failed.scene"));
    };
    let edited = edited.answer().await.map_err(|error| {
        tracing::warn!(%error, "the scene took no new thing");
        Text::new("add.failed.scene")
    })?;
    if let Some(link) = &target.link {
        let select = Select {
            scene: scene(),
            what: SelectWhat::Things(edited.things),
            how: SelectHow::Only,
        };
        if let Err(error) = link.ask(select, ANSWERS).await {
            tracing::debug!(%error, "the new thing is not selected");
        }
    }
    Ok(())
}
