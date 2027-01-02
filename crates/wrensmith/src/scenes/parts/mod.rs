// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The window "Add component": every part that the selected thing can get.
//!
//! - `chosen`: the things that get a part
//! - `list`: the groups, the search and what a part is
//! - `manifest`: the features that the game gets with it
//! - `missing`: what the thing needs for it as well
//! - `question`: what a part needs beside itself, before it comes
//! - `sky`: the whole sky in one step

mod chosen;
mod list;
mod manifest;
mod missing;
mod question;
pub(super) mod sky;

use std::collections::BTreeSet;
use std::rc::Rc;

use gpui_kit::component::WindowExt;
use gpui_kit::component::notification::NotificationType;
use gpui_kit::{
    Action, App, AsyncApp, Entity, Global, InteractiveElement, SharedString, Task, Window,
    WindowId, actions,
};
use wrensmith_desk::DeskError;
use wrensmith_link::message::{
    EditScene, PathInProject, ReadTree, SceneAuthor, SceneCommand, SceneEdit, SceneText, ThingInfo,
    ThingNumber,
};
use wrensmith_project::Foreign;
use wrensmith_project::features::Wanted;
use wrensmith_project::used::UsedFile;

use self::chosen::{Alike, Chosen, has, is_camera};
use self::manifest::Needs;
use self::missing::Missing;
use super::add as shapes;
use super::commands::has_scene;
use super::reasons::{not_changed, tell_not_changed};
use super::report::{Change, Changes};
use crate::bevy_names::{self, PartName};
use crate::engine::{self, in_order_with};
use crate::language::Text;
use crate::menus::{self, MenuName, Menus, Place};
use crate::messages::{self, Message, Topic};
use crate::project::Project;
use crate::{tasks, tools};

actions!(
    scene,
    [
        /// Shows what the selected thing can get.
        AddComponent,
    ]
);

/// A window with less height than this, in root sizes, has little room for words.
const LOW: f32 = 30.;

pub(crate) fn add_items(menus: &mut Menus) {
    menus.item(
        Place(MenuName::Add, 10, 20),
        Text::new("add_component.command"),
        AddComponent,
    );
}

/// Says why the command can do nothing now.
pub(crate) fn why_not(action: &dyn Action, project: &Entity<Project>, cx: &App) -> Option<Text> {
    if !action.partial_eq(&AddComponent) || can_be_for_something(project, cx) {
        return None;
    }
    Some(if has_scene(project, cx) {
        Text::new("add_component.nothing_selected")
    } else {
        Text::new("scene.no_scene")
    })
}

/// The windows that wait for what the thing has.
#[derive(Default)]
struct OnItsWay(BTreeSet<WindowId>);

impl Global for OnItsWay {}

/// Whether something is selected, or a click that has no answer yet can select it.
fn can_be_for_something(project: &Entity<Project>, cx: &App) -> bool {
    let engine = project.read(cx).engine().read(cx);
    let can_be_chosen = |scene| engine.can_be_chosen(scene);
    selected(project, cx).is_some() || engine.scene_in_view().is_some_and(can_be_chosen)
}

/// Lets a window hear the command while it can be for something.
pub(crate) fn handle<E: InteractiveElement>(element: E, project: &Entity<Project>, cx: &App) -> E {
    if !can_be_for_something(project, cx) {
        return element;
    }
    let project = project.clone();
    element.on_action(move |_: &AddComponent, window, cx| {
        let project = project.clone();
        menus::close_open(window, cx, move |window, cx| {
            let engine = project.read(cx).engine().clone();
            let Some(scene) = engine.read(cx).scene_in_view().cloned() else {
                return;
            };
            // The window itself changes nothing, so nothing is lost when nobody knows what a click chose.
            let needs = engine::Needs::Look(scene);
            in_order_with(&engine, needs, window, cx, move |window, cx| {
                open(&project, window, cx);
            });
        });
    })
}

/// Returns everything that is selected. The last one was selected last.
fn selected(project: &Entity<Project>, cx: &App) -> Option<(PathInProject, Vec<ThingNumber>)> {
    let engine = project.read(cx).engine().read(cx);
    let scene = engine.scene_in_view()?;
    let things = engine.selected(scene);
    (!things.is_empty()).then(|| (scene.clone(), things.to_vec()))
}

/// What gets the part.
#[derive(Clone)]
struct Target {
    project: Entity<Project>,
    scene: PathInProject,
    chosen: Rc<Chosen>,
}

/// What a person chose.
#[derive(Clone)]
struct Adding {
    what: What,
    needs: Needs,
}

#[derive(Clone)]
enum What {
    Part(&'static str, &'static PartName),
    /// The edits that make the whole sky.
    Sky(Vec<SceneEdit>),
    /// A file for a value: its name, and the edit that names it in the scene.
    File(SharedString, SceneEdit),
}

impl Adding {
    fn name(&self) -> SharedString {
        match &self.what {
            What::Part(_, part) => part.name.clone().into(),
            What::Sky(_) => Text::new("add.sky").into(),
            What::File(name, _) => name.clone(),
        }
    }

    const fn kind(&self) -> &'static str {
        match self.what {
            What::Part(kind, _) => kind,
            What::Sky(_) => sky::SKY,
            What::File(..) => "",
        }
    }
}

/// The cameras of a scene that can get a part.
#[derive(Debug, Default)]
struct Cameras {
    free: Vec<Camera>,
    /// Whether another one has the part already.
    has_others: bool,
}

/// A camera of the scene.
#[derive(Debug)]
struct Camera {
    thing: ThingNumber,
    name: Option<SharedString>,
    has: Alike,
}

impl Target {
    /// What the scene gets as a thing of its own needs no other thing.
    fn of_scene(project: Entity<Project>, scene: PathInProject) -> Self {
        Self {
            project,
            scene,
            chosen: Rc::default(),
        }
    }
}

/// Whether a part that can come shows in the game alone, because the 3D view is built without it.
fn is_only_in_game(kind: &str, part: &PartName) -> bool {
    part.needs_more() && !bevy_names::is_in_view(kind)
}

/// Whether a person can add a part with this window.
fn can_add(kind: &str) -> bool {
    let part = bevy_names::to_add().find(|(other, _)| *other == kind);
    let is_read = |part: &PartName| bevy_names::is_in_view(kind) || part.needs_more();
    part.is_some_and(|(_, part)| {
        !part.is_not_built() && part.to_choose().is_empty() && is_read(part)
    })
}

fn shown(name: Option<&SceneText>) -> Option<SharedString> {
    let name = Foreign::from(name?.as_str().to_owned());
    Some(name.to_string().into())
}

/// Asks the desk what the things have, and shows the window. The 3D view can be busy for long, so nothing here waits
/// for it.
fn open(project: &Entity<Project>, window: &mut Window, cx: &mut App) {
    let Some((scene, chosen)) = selected(project, cx) else {
        return tell_gone(cx);
    };
    let id = window.window_handle().window_id();
    if window.has_active_dialog(cx) {
        return;
    }
    if !cx.default_global::<OnItsWay>().0.insert(id) {
        return;
    }
    let engine = project.read(cx).engine().read(cx);
    let tree = engine.scenes().read(cx).ask(ReadTree {
        scene: scene.clone(),
    });
    let lately = used(cx);
    let project = project.clone();
    window
        .spawn(cx, async move |cx| {
            let tree = match tree {
                Some(tree) => tree.answer().await.unwrap_or_default(),
                None => Vec::new(),
            };
            let chosen = Chosen::new(tree, &chosen.into_iter().collect());
            let lately = lately.await;
            let target = Target {
                project,
                scene,
                chosen: Rc::new(chosen),
            };
            // Fails when the window closed in the meantime.
            drop(cx.update(|window, cx| {
                cx.default_global::<OnItsWay>().0.remove(&id);
                if target.chosen.is_empty() {
                    return tell_gone(cx);
                }
                list::show(target, &lately, window, cx);
            }));
        })
        .detach();
}

fn tell_gone(cx: &mut App) {
    let message = Message {
        topic: Topic::NotChanged,
        kind: NotificationType::Info,
        title: messages::words(Text::new("add_component.gone.title")),
        lines: vec![messages::words(Text::new("add_component.gone.why"))],
        offers: Vec::new(),
        on_close: None,
    };
    messages::show(message, cx);
}

/// Returns what a person added last, in any project.
fn used(cx: &App) -> Task<Vec<String>> {
    let Some(folders) = tools::folders(cx) else {
        return Task::ready(Vec::new());
    };
    let read = move || {
        UsedFile::components(&folders)
            .read()
            .unwrap_or_else(|error| {
                tracing::warn!(%error, "nobody knows which components were used");
                Vec::new()
            })
    };
    tasks::on_own_thread("the used components", read, cx)
}

fn remember(kind: &'static str, cx: &App) {
    let Some(folders) = tools::folders(cx) else {
        return;
    };
    let write = move || {
        if let Err(error) = UsedFile::components(&folders).add(kind) {
            tracing::warn!(%error, "a used component was not kept");
        }
    };
    tasks::on_own_thread("the used components", write, cx).detach();
}

/// From now on nothing closes the scene without the part.
fn begins(target: &Target, cx: &mut App) -> Change {
    Change::begin(&target.project, &target.scene, Changes::Component, cx)
}

/// Lets a value name a file. When the game cannot read that kind of file yet, a question comes first.
pub(crate) fn set_file(
    project: &Entity<Project>,
    scene: PathInProject,
    name: SharedString,
    edit: SceneEdit,
    feature: Option<&'static str>,
    window: &Window,
    cx: &mut App,
) {
    let target = Target::of_scene(project.clone(), scene);
    let change = begins_with_a_file(&target, cx);
    let wanted = feature.map(|feature| Wanted {
        of: "bevy",
        features: vec![feature.to_owned()],
        may_be_missing: false,
    });
    let needs = manifest::look(wanted.into_iter().collect(), project, cx);
    window
        .spawn(cx, async move |cx| {
            let adding = Adding {
                what: What::File(name, edit),
                needs: needs.await,
            };
            if adding.needs == Needs::Nothing {
                add(adding, &target, Vec::new(), None, change, cx).await;
                return;
            }
            // Nothing changes before the answer.
            drop(change);
            // Fails when the window closed in the meantime.
            drop(cx.update(|window, cx| question::ask(adding, target, None, window, cx)));
        })
        .detach();
}

fn begins_with_a_file(target: &Target, cx: &mut App) -> Change {
    Change::begin(&target.project, &target.scene, Changes::File, cx)
}

/// Goes on with a part that a person chose: asks what has to be asked, or adds it.
fn choose(
    kind: &'static str,
    part: &'static PartName,
    target: Target,
    window: &Window,
    cx: &mut App,
) {
    if kind == sky::SKY {
        return sky::add_to(target, window, cx);
    }
    let needs_camera = part.is_for_camera() && target.chosen.has_no_camera(kind);
    let change = begins(&target, cx);
    let needs = manifest::look(bevy_names::wanted(&[part]), &target.project, cx);
    window
        .spawn(cx, async move |cx| {
            let adding = Adding {
                what: What::Part(kind, part),
                needs: needs.await,
            };
            let asks = needs_camera
                || adding.needs != Needs::Nothing
                || !part.code.is_empty()
                || part.before.is_some()
                || part.computer().is_some()
                || target.chosen.missing(kind, part).is_some();
            if !asks {
                let things = target.chosen.getting(kind, part);
                add(adding, &target, things, None, change, cx).await;
                return;
            }
            let cameras = if needs_camera {
                Some(cameras(kind, &target, cx).await)
            } else {
                None
            };
            // Nothing changes before the answer.
            drop(change);
            // Fails when the window closed in the meantime.
            drop(cx.update(|window, cx| question::ask(adding, target, cameras, window, cx)));
        })
        .detach();
}

/// Returns every thing of the scene, in the order of the tree.
async fn things(target: &Target, cx: &AsyncApp) -> Vec<ThingInfo> {
    let asked = target.project.read_with(cx, |project, cx| {
        project.engine().read(cx).scenes().read(cx).ask(ReadTree {
            scene: target.scene.clone(),
        })
    });
    let tree = match asked {
        Some(asked) => asked.answer().await.unwrap_or_default(),
        None => Vec::new(),
    };
    tree.into_iter().map(|one| one.info).collect()
}

/// Finds the cameras of the scene that do not have a part.
async fn cameras(kind: &str, target: &Target, cx: &AsyncApp) -> Cameras {
    let all = things(target, cx).await.into_iter();
    let all = all.filter(|one| is_camera(&one.parts));
    let (have, free): (Vec<_>, Vec<_>) = all.partition(|one| has(&one.parts, kind));
    let free = free.into_iter().map(|one| Camera {
        thing: one.thing,
        name: shown(one.name.as_ref()),
        has: Alike::alone(one.parts),
    });
    Cameras {
        free: free.collect(),
        has_others: !have.is_empty(),
    }
}

/// Gives the game what it needs for a part, and then the part to things, with what is missing there, as one step of
/// undo.
async fn add(
    adding: Adding,
    target: &Target,
    things: Vec<ThingNumber>,
    missing: Option<Missing>,
    change: Change,
    cx: &mut AsyncApp,
) {
    let project = &target.project;
    if missing.as_ref().is_some_and(Missing::needs_shapes)
        && let Err(why) = shapes::bring_shapes(&project.downgrade(), &change, cx).await
    {
        cx.update(|cx| {
            change.end(Err(why.into()), cx);
            shapes::tell(why.into(), cx);
        });
        return;
    }
    if let Needs::Change(needed) = adding.needs {
        let written = cx.update(|cx| manifest::write(needed, project, &change, cx));
        if let Err(problem) = written.await {
            cx.update(|cx| {
                change.end(Err(manifest::why(&problem)), cx);
                manifest::tell(&problem, cx);
            });
            return;
        }
    }
    let edits = match &adding.what {
        What::Part(kind, _) => {
            let missing = missing.map(|it| it.edits(kind, &target.chosen));
            let mut edits = missing.unwrap_or_default();
            edits.push(SceneEdit::AddPart {
                things: things.clone(),
                part: (*kind).into(),
            });
            if sky::is_for(kind) {
                edits.extend(sky::for_new_cameras(target, &things, cx).await);
            }
            edits
        }
        What::Sky(edits) => edits.clone(),
        What::File(_, edit) => vec![edit.clone()],
    };
    if edits.is_empty() {
        cx.update(|cx| change.end(Ok(()), cx));
        return;
    }
    let edit = EditScene {
        scene: target.scene.clone(),
        command: SceneCommand {
            name: None,
            author: SceneAuthor::Person,
            edits,
            gesture: None,
        },
    };
    let asked = target.project.read_with(cx, |project, cx| {
        project.engine().read(cx).scenes().read(cx).ask(edit)
    });
    let answer = match asked {
        Some(asked) => asked.answer().await,
        None => Err(DeskError::Closed),
    };
    let went = answer.as_ref().map(|_| ()).map_err(not_changed);
    cx.update(|cx| change.end(went, cx));
    match answer {
        Ok(edited) if edited.step.is_some() => match &adding.what {
            What::Part(kind, _) => cx.update(|cx| remember(kind, cx)),
            What::Sky(_) => sky::is_added(target, cx).await,
            What::File(..) => {}
        },
        Ok(_) => {}
        Err(error) => cx.update(|cx| tell_not_changed(&error, cx)),
    }
}
