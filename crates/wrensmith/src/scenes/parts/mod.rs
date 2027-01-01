// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The window "Add component": every part that the selected thing can get.
//!
//! - `list`: the groups, the search and what a part is
//! - `manifest`: the features that the game gets with it
//! - `missing`: what the thing needs for it as well
//! - `question`: what a part needs beside itself, before it comes

mod list;
mod manifest;
mod missing;
mod question;

use std::collections::{BTreeMap, BTreeSet, HashSet};

use gpui_kit::component::WindowExt;
use gpui_kit::component::notification::NotificationType;
use gpui_kit::{
    Action, App, AsyncApp, Entity, Global, InteractiveElement, SharedString, Task, Window,
    WindowId, actions,
};
use wrensmith_desk::DeskError;
use wrensmith_link::message::{
    DescribeTypes, EditScene, PathInProject, ReadTree, SceneAuthor, SceneCommand, SceneEdit,
    SceneText, ThingInfo, ThingNumber, TypeInfo,
};
use wrensmith_project::Foreign;
use wrensmith_project::used::UsedFile;
use wrensmith_scene::misplaced;

use self::manifest::Needs;
use self::missing::Missing;
use super::add as shapes;
use super::commands::has_scene;
use super::reasons::tell_not_changed;
use crate::bevy_names::{self, PartName};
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

/// The parts that make a thing a camera.
const CAMERAS: [&str; 2] = [
    "bevy_camera::components::Camera3d",
    "bevy_camera::components::Camera2d",
];

pub(crate) fn add_items(menus: &mut Menus) {
    menus.item(
        Place(MenuName::Add, 10, 20),
        Text::new("add_component.command"),
        AddComponent,
    );
}

/// Says why the command can do nothing now.
pub(crate) fn why_not(action: &dyn Action, project: &Entity<Project>, cx: &App) -> Option<Text> {
    if !action.partial_eq(&AddComponent) || selected(project, cx).is_some() {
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

/// Lets a window hear the command while something is selected in the view.
pub(crate) fn handle<E: InteractiveElement>(element: E, project: &Entity<Project>, cx: &App) -> E {
    if selected(project, cx).is_none() {
        return element;
    }
    let project = project.clone();
    element.on_action(move |_: &AddComponent, window, cx| {
        let project = project.clone();
        menus::close_open(window, cx, move |window, cx| open(&project, window, cx));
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
    /// The selected things, each with the keys of the parts that stand in the file.
    things: Vec<ThingInfo>,
    /// What the engine knows of the parts, or nothing when it does not run.
    known: Option<BTreeMap<String, TypeInfo>>,
}

/// How many of the selected things do not get a part.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct Share {
    /// Those that have it already.
    have: u64,
    /// Those that do nothing with it, because it is for a camera.
    no_camera: u64,
}

/// A part that a person chose.
#[derive(Clone)]
struct Adding {
    kind: &'static str,
    part: &'static PartName,
    needs: Needs,
}

/// The cameras of a scene that can get a part.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct Cameras {
    free: Vec<Camera>,
    /// Whether another one has the part already.
    has_others: bool,
}

/// A camera of the scene.
#[derive(Clone, Debug, Eq, PartialEq)]
struct Camera {
    thing: ThingNumber,
    name: Option<SharedString>,
    parts: Vec<SceneText>,
}

impl Target {
    /// Whether nothing of it can use this part for a camera.
    fn has_no_camera(&self, kind: &str) -> bool {
        !self.things.iter().any(|one| can_use(one, kind))
    }

    /// Says what the things that get a part need for it.
    fn missing(&self, kind: &str, part: &PartName) -> Option<Missing> {
        let getting = self.getting(kind, part);
        let all = self.things.iter().filter(|it| getting.contains(&it.thing));
        Missing::of(kind, all.map(|one| (one.thing, one.parts.as_slice())))
    }

    /// Returns the things that get a part: those that do not have it, and for a part of a camera only cameras.
    fn getting(&self, kind: &str, part: &PartName) -> Vec<ThingNumber> {
        let all = self.things.iter().filter(|one| !has(one, kind));
        let all = all.filter(|one| !part.is_for_camera() || can_use(one, kind));
        all.map(|one| one.thing).collect()
    }

    /// Returns how many things do not get it. When no camera is among them, the app asks for one.
    fn share(&self, kind: &str, part: &PartName) -> Share {
        let count = |is_it: &dyn Fn(&&ThingInfo) -> bool| {
            u64::try_from(self.things.iter().filter(is_it).count()).unwrap_or(u64::MAX)
        };
        let asks_for_cameras = part.is_for_camera() && !self.has_no_camera(kind);
        Share {
            have: count(&|one| has(one, kind)),
            no_camera: count(&|one| asks_for_cameras && !has(one, kind) && !can_use(one, kind)),
        }
    }

    /// Whether Bevy in the 3D view can read a part, or nothing while there is no 3D view.
    fn can_read(&self, kind: &str) -> Option<bool> {
        let known = self.known.as_ref()?;
        Some(known.contains_key(kind))
    }

    /// Whether a part that can come shows in the game alone, because the 3D view is built without it.
    fn is_only_in_game(&self, kind: &str, part: &PartName) -> bool {
        part.needs_more() && self.can_read(kind) == Some(false)
    }

    /// Says who of them does not get a part, before it comes. One thing alone has its own words for that.
    fn who_not(&self, kind: &str, part: &PartName) -> Option<SharedString> {
        if self.things.len() < 2 {
            return None;
        }
        let share = self.share(kind, part);
        let lines = [
            (share.have, Text::new("add_component.have_it")),
            (share.no_camera, Text::new("add_component.no_cameras")),
        ];
        let lines = lines.into_iter().filter(|(count, _)| *count > 0);
        let lines: Vec<_> = lines
            .map(|(count, words)| words.count(count, &[]))
            .collect();
        (!lines.is_empty()).then(|| lines.join(" ").into())
    }

    /// Asks what these things should get.
    fn asks(&self) -> SharedString {
        if let [one] = self.things.as_slice() {
            return match shown(one.name.as_ref()) {
                Some(name) => Text::new("add_component.asks").with(&[("name", &name)]),
                None => Text::new("add_component.asks_nameless").into(),
            };
        }
        let count = u64::try_from(self.things.len()).unwrap_or(u64::MAX);
        Text::new("add_component.asks_several").count(count, &[])
    }
}

fn has(thing: &ThingInfo, kind: &str) -> bool {
    thing.parts.iter().any(|part| part.as_str() == kind)
}

/// Whether a part for a camera does something on a thing. Some of them also work on a light probe.
fn can_use(thing: &ThingInfo, kind: &str) -> bool {
    let parts: Vec<_> = thing.parts.iter().map(SceneText::as_str).collect();
    is_camera(&thing.parts) || misplaced(kind, &parts).is_none()
}

fn is_camera(parts: &[SceneText]) -> bool {
    parts.iter().any(|part| CAMERAS.contains(&part.as_str()))
}

fn shown(name: Option<&SceneText>) -> Option<SharedString> {
    let name = Foreign::from(name?.as_str().to_owned());
    Some(name.to_string().into())
}

/// Asks what the things have and what the engine can read, and shows the window.
fn open(project: &Entity<Project>, window: &mut Window, cx: &mut App) {
    let Some((scene, chosen)) = selected(project, cx) else {
        return;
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
    let types = bevy_names::to_add().map(|(kind, _)| kind.into()).collect();
    let known = engine.ask_about(&scene, DescribeTypes { types });
    let lately = used(cx);
    let project = project.clone();
    window
        .spawn(cx, async move |cx| {
            let tree = match tree {
                Some(tree) => tree.answer().await.unwrap_or_default(),
                None => Vec::new(),
            };
            let chosen: HashSet<ThingNumber> = chosen.into_iter().collect();
            let things = tree.into_iter().map(|one| one.info);
            let things: Vec<_> = things.filter(|one| chosen.contains(&one.thing)).collect();
            let known = match known {
                Some(known) => known.await.ok(),
                None => None,
            };
            let lately = lately.await;
            let target = Target {
                project,
                scene,
                things,
                known: known.map(|known| {
                    let types = known.types.into_iter();
                    types
                        .map(|one| (one.name.as_str().to_owned(), one))
                        .collect()
                }),
            };
            // Fails when the window closed in the meantime.
            drop(cx.update(|window, cx| {
                cx.default_global::<OnItsWay>().0.remove(&id);
                if target.things.is_empty() {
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
        UsedFile::new(&folders).read().unwrap_or_else(|error| {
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
        if let Err(error) = UsedFile::new(&folders).add(kind) {
            tracing::warn!(%error, "a used component was not kept");
        }
    };
    tasks::on_own_thread("the used components", write, cx).detach();
}

/// Goes on with a part that a person chose: asks what has to be asked, or adds it.
fn choose(kind: &'static str, part: &'static PartName, target: Target, window: &Window, cx: &App) {
    let needs_camera = part.is_for_camera() && target.has_no_camera(kind);
    let needs = manifest::look(part, &target.project, cx);
    window
        .spawn(cx, async move |cx| {
            let adding = Adding {
                kind,
                part,
                needs: needs.await,
            };
            let asks = needs_camera
                || adding.needs != Needs::Nothing
                || !part.code.is_empty()
                || part.before.is_some()
                || part.computer().is_some()
                || target.missing(kind, part).is_some();
            if !asks {
                let things = target.getting(kind, part);
                add(adding, &target, things, None, cx).await;
                return;
            }
            let cameras = if needs_camera {
                Some(cameras(kind, &target, cx).await)
            } else {
                None
            };
            // Fails when the window closed in the meantime.
            drop(cx.update(|window, cx| question::ask(adding, target, cameras, window, cx)));
        })
        .detach();
}

/// Finds the cameras of the scene that do not have a part, in the order of the tree.
async fn cameras(kind: &str, target: &Target, cx: &AsyncApp) -> Cameras {
    let asked = target.project.read_with(cx, |project, cx| {
        project.engine().read(cx).scenes().read(cx).ask(ReadTree {
            scene: target.scene.clone(),
        })
    });
    let tree = match asked {
        Some(asked) => asked.answer().await.unwrap_or_default(),
        None => Vec::new(),
    };
    let all = tree.into_iter().map(|one| one.info);
    let all = all.filter(|one| is_camera(&one.parts));
    let (have, free): (Vec<_>, Vec<_>) = all.partition(|one| has(one, kind));
    let free = free.into_iter().map(|one| Camera {
        thing: one.thing,
        name: shown(one.name.as_ref()),
        parts: one.parts,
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
    cx: &mut AsyncApp,
) {
    if missing.as_ref().is_some_and(Missing::needs_shapes)
        && let Err(why) = shapes::bring_shapes(&target.project.downgrade(), cx).await
    {
        cx.update(|cx| shapes::tell(why.into(), cx));
        return;
    }
    if let Needs::Change(change) = adding.needs {
        let written = cx.update(|cx| manifest::write(change, &target.project, cx));
        if let Err(problem) = written.await {
            cx.update(|cx| manifest::tell(&problem, cx));
            return;
        }
    }
    let mut edits = missing.map_or_else(Vec::new, |it| it.edits(adding.kind, target));
    edits.push(SceneEdit::AddPart {
        things,
        part: adding.kind.into(),
    });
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
    match answer {
        Ok(edited) if edited.step.is_some() => cx.update(|cx| remember(adding.kind, cx)),
        Ok(_) => {}
        Err(error) => cx.update(|cx| tell_not_changed(&error, cx)),
    }
}
