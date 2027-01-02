// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The whole sky in one step: a thing for the sky, a sun when there is none, and what each camera needs to show it.

use std::collections::{HashMap, HashSet};

use gpui_kit::component::notification::NotificationType;
use gpui_kit::{App, AsyncApp, Entity, Window};
use wrensmith_bsn::{Limits, PartKind, read_part};
use wrensmith_desk::Ask;
use wrensmith_link::message::{
    PathInProject, ReadThing, ReadTree, SceneEdit, Select, SelectHow, SelectWhat, ThingContent,
    ThingHolder, ThingInfo, ThingNumber, ThingPlace,
};
use wrensmith_project::features::Wanted;
use wrensmith_project::scenes;
use wrensmith_scene::{Document, file};

use super::chosen::{CAMERA, has};
use super::manifest::{self, Needs};
use super::{Adding, Target, What, question, things};
use crate::bevy_names::{self, PartName};
use crate::inspector::written_value;
use crate::language::Text;
use crate::messages::{self, Message, Topic, Words, words};
use crate::project::Project;
use crate::scenes::add::{ANSWERS, sun};
use crate::tasks;

/// The sky itself.
pub(super) const SKY: &str = "bevy_light::atmosphere::Atmosphere";
/// What each camera needs: the one that shows the sky, and the one that lets the sky light things.
const ON_CAMERAS: [&str; 2] = [
    "bevy_pbr::atmosphere::AtmosphereSettings",
    "bevy_light::probe::AtmosphereEnvironmentMapLight",
];
const SUN: &str = "bevy_light::directional_light::DirectionalLight";

/// A light from pictures. Bevy would draw the one of the sky into them, and the game ends.
const OWN_LIGHTS: [&str; 2] = [
    "bevy_light::probe::EnvironmentMapLight",
    "bevy_light::probe::GeneratedEnvironmentMapLight",
];
/// Says when a camera draws, and where.
const DRAWS: &str = "bevy_camera::camera::Camera";
const TARGET: &str = "bevy_camera::camera::RenderTarget";

/// How a camera draws, as the file says it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Eye {
    order: i64,
    is_off: bool,
    /// It has a part of the window or a picture for itself.
    is_apart: bool,
}

impl Eye {
    fn of(camera: &ThingContent) -> Self {
        let value = |way: &str| written_value(camera, DRAWS, way);
        let order = value("order").and_then(|order| order.parse().ok());
        Self {
            order: order.unwrap_or_default(),
            is_off: value("is_active").is_some_and(|is_on| is_on == "false"),
            is_apart: value("viewport").is_some_and(|part| !part.ends_with("None"))
                || camera
                    .thing
                    .parts
                    .iter()
                    .any(|part| part.as_str() == TARGET),
        }
    }

    /// Whether it draws over the picture of another one, such as the weapon in the hand of a player. Its own sky would
    /// hide that picture.
    fn is_on_top(self, all: &HashMap<ThingNumber, Self>) -> bool {
        let is_below = |other: &Self| !other.is_off && !other.is_apart && other.order < self.order;
        !self.is_apart && all.values().any(is_below)
    }
}

/// What a scene has for a sky.
#[derive(Debug, Default, PartialEq)]
struct Found {
    sky: Option<ThingNumber>,
    /// Whether a sky comes with another scene that is in this one.
    is_inside: bool,
    has_sun: bool,
    /// Whether a camera shows the sky, once it has what it lacks.
    is_seen: bool,
    /// The cameras that lack each of [`ON_CAMERAS`].
    lacking: [Vec<ThingNumber>; 2],
}

impl Found {
    fn of(things: &[ThingInfo], eyes: &HashMap<ThingNumber, Eye>) -> Self {
        let mut found = Self::default();
        for one in things {
            if has(&one.parts, SKY) && found.sky.is_none() {
                found.sky = Some(one.thing);
            }
            found.has_sun |= has(&one.parts, SUN);
            if !has(&one.parts, CAMERA) {
                continue;
            }
            let eye = eyes.get(&one.thing).copied().unwrap_or_default();
            if !has(&one.parts, ON_CAMERAS[0]) && eye.is_on_top(eyes) {
                continue;
            }
            found.is_seen = true;
            let has_light = OWN_LIGHTS.iter().any(|light| has(&one.parts, light));
            for (part, lacking) in ON_CAMERAS.iter().zip(&mut found.lacking) {
                let keeps_its_own = has_light && *part == ON_CAMERAS[1];
                if !has(&one.parts, part) && !keeps_its_own {
                    lacking.push(one.thing);
                }
            }
        }
        found
    }

    /// Notes what another scene brings along.
    fn note_inside(&mut self, parts: &[String]) {
        let has = |kind: &str| parts.iter().any(|part| part == kind);
        self.is_inside |= has(SKY);
        self.has_sun |= has(SUN);
        self.is_seen |= has(ON_CAMERAS[0]);
    }

    const fn has_sky(&self) -> bool {
        self.sky.is_some() || self.is_inside
    }

    /// Returns what the cameras still need.
    fn for_cameras(&self) -> Vec<SceneEdit> {
        let all = ON_CAMERAS.iter().zip(&self.lacking);
        let all = all.filter(|(_, things)| !things.is_empty());
        all.map(|(part, things)| SceneEdit::AddPart {
            things: things.clone(),
            part: (*part).into(),
        })
        .collect()
    }

    /// Returns everything that makes a sky. It is a thing of its own, because it is the middle of the planet, and
    /// everything that stands in the scene would be there otherwise.
    fn edits(&self) -> Vec<SceneEdit> {
        let add = |things| SceneEdit::Add {
            place: ThingPlace::LastIn(ThingHolder::Top),
            things,
        };
        let sky = add(format!("#Sky {SKY}").into());
        let sun = (!self.has_sun).then(|| add(sun()));
        let all = [sky].into_iter().chain(sun);
        all.chain(self.for_cameras()).collect()
    }

    /// Says what a person would look for in vain.
    fn lines(&self, is_new: bool) -> Vec<Words> {
        let sky = match self.sky {
            _ if is_new => None,
            Some(_) => Some(Text::new("add_component.sky.is_selected")),
            None => Some(Text::new("add_component.sky.is_inside")),
        };
        let no_camera = (!self.is_seen).then(|| Text::new("add_component.sky.no_camera"));
        sky.into_iter().chain(no_camera).map(words).collect()
    }
}

/// Asks the desk something about a scene, or nothing when the project closed in the meantime.
async fn ask<Q: Ask>(target: &Target, question: Q, cx: &AsyncApp) -> Option<Q::Answer> {
    let asked = target.project.read_with(cx, |project, cx| {
        project.engine().read(cx).scenes().read(cx).ask(question)
    });
    asked?.answer().await.ok()
}

async fn find(target: &Target, cx: &AsyncApp) -> Found {
    find_with(target, &[], cx).await
}

/// Finds what the scene has, with these things as cameras too.
async fn find_with(target: &Target, new_cameras: &[ThingNumber], cx: &AsyncApp) -> Found {
    let mut all = things(target, cx).await;
    for one in &mut all {
        if new_cameras.contains(&one.thing) && !has(&one.parts, CAMERA) {
            one.parts.push(CAMERA.into());
        }
    }
    let mut eyes = HashMap::new();
    for one in all.iter().filter(|one| has(&one.parts, CAMERA)) {
        let read = ReadThing {
            scene: target.scene.clone(),
            thing: one.thing,
        };
        let content = ask(target, read, cx).await;
        eyes.insert(one.thing, content.as_ref().map_or_default(Eye::of));
    }
    let mut found = Found::of(&all, &eyes);
    let parts = all.iter().flat_map(|one| &one.parts);
    let parts = parts.map(|part| part.as_str().to_owned()).collect();
    for parts in inside(parts, target, cx).await {
        found.note_inside(&parts);
    }
    found
}

/// Returns the parts of everything in the other scenes that these parts name, and in the scenes in those.
async fn inside(parts: Vec<String>, target: &Target, cx: &AsyncApp) -> Vec<Vec<String>> {
    let root = target.project.read_with(cx, |it, _| it.root().clone());
    let places = |parts: &[String]| -> Vec<PathInProject> {
        let files = parts.iter().filter_map(|part| other_scene(part));
        let places = files.filter_map(|file| {
            let place = root.resolve(format!("{}/{file}", scenes::ASSETS)).ok()?;
            PathInProject::new(&place).ok()
        });
        places.collect()
    };
    let mut waiting = places(&parts);
    let mut done = HashSet::from([target.scene.clone()]);
    let mut all = Vec::new();
    while let Some(scene) = waiting.pop() {
        if !done.insert(scene.clone()) {
            continue;
        }
        let tree = ReadTree {
            scene: scene.clone(),
        };
        // Only an open scene is on the desk, and it can be newer than its file.
        let parts: Vec<String> = if let Some(tree) = ask(target, tree, cx).await {
            let parts = tree.iter().flat_map(|one| &one.info.parts);
            parts.map(|part| part.as_str().to_owned()).collect()
        } else {
            let root = root.clone();
            let read = move || {
                let text = file::read(&scene.resolve(&root).ok()?).ok()?;
                let document = Document::read(&text).ok()?;
                let things = document.all_things().into_iter();
                let things = things.filter_map(|thing| document.thing(thing));
                let keys = things.flat_map(|thing| {
                    let parts = thing.parts().map(|part| part.key().raw().to_owned());
                    parts.collect::<Vec<_>>()
                });
                Some(keys.collect())
            };
            let read = cx.update(|cx| tasks::on_own_thread("another scene", read, cx));
            read.await.unwrap_or_default()
        };
        waiting.extend(places(&parts));
        all.push(parts);
    }
    all
}

/// Returns the file of a part such as `:"house.bsn"`.
fn other_scene(part: &str) -> Option<String> {
    if !part.starts_with([':', '@']) {
        return None;
    }
    match read_part(part, Limits::default()).ok()?.kind {
        PartKind::Scene { file, .. } => Some(file.into_owned()),
        _ => None,
    }
}

/// Whether a part makes a camera that can show the sky.
pub(super) fn is_for(kind: &str) -> bool {
    kind == CAMERA
}

/// Gives new cameras what they need, so that they show the sky that the scene has.
pub(super) async fn for_new_cameras(
    target: &Target,
    cameras: &[ThingNumber],
    cx: &AsyncApp,
) -> Vec<SceneEdit> {
    let mut found = find_with(target, cameras, cx).await;
    for lacking in &mut found.lacking {
        lacking.retain(|thing| cameras.contains(thing));
    }
    if found.has_sky() {
        found.for_cameras()
    } else {
        Vec::new()
    }
}

/// Writes what a new camera needs, as in a scene file.
pub(in crate::scenes) async fn with_new_camera(
    project: &Entity<Project>,
    scene: &PathInProject,
    cx: &AsyncApp,
) -> String {
    let target = Target::of_scene(project.clone(), scene.clone());
    if find(&target, cx).await.has_sky() {
        ON_CAMERAS.join(" ")
    } else {
        String::new()
    }
}

/// Returns what the crates of the game need for a sky.
fn wanted() -> Vec<Wanted> {
    let kinds = [SKY].into_iter().chain(ON_CAMERAS);
    let parts: Vec<&PartName> = kinds.filter_map(bevy_names::part).collect();
    bevy_names::wanted(&parts)
}

/// Adds the sky, after the person saw the lines that the game gets for it. The scene has one sky, so a second one
/// leads to the first.
pub(in crate::scenes) fn add(
    project: Entity<Project>,
    scene: PathInProject,
    window: &Window,
    cx: &mut App,
) {
    add_to(Target::of_scene(project, scene), window, cx);
}

pub(super) fn add_to(target: Target, window: &Window, cx: &mut App) {
    let change = super::begins(&target, cx);
    let needs = manifest::look(wanted(), &target.project, cx);
    window
        .spawn(cx, async move |cx| {
            let found = find(&target, cx).await;
            let edits = if found.has_sky() {
                select(found.sky, &target, cx).await;
                let title = Text::new("add_component.sky.is_there");
                let lines = found.lines(false);
                // Fails when the window closed in the meantime.
                drop(cx.update(|_, cx| tell(title, lines, cx)));
                found.for_cameras()
            } else {
                found.edits()
            };
            let adding = Adding {
                what: What::Sky(edits),
                needs: needs.await,
            };
            if adding.needs == Needs::Nothing {
                super::add(adding, &target, Vec::new(), None, change, cx).await;
                return;
            }
            // Nothing changes before the answer.
            drop(change);
            // Fails when the window closed in the meantime.
            drop(cx.update(|window, cx| question::ask(adding, target, None, window, cx)));
        })
        .detach();
}

fn tell(title: Text, lines: Vec<Words>, cx: &mut App) {
    let message = Message {
        topic: Topic::NotAdded,
        kind: NotificationType::Info,
        title: words(title),
        lines,
        offers: Vec::new(),
        on_close: None,
    };
    messages::show(message, cx);
}

/// Selects the sky that just came, and says when no camera shows it.
pub(super) async fn is_added(target: &Target, cx: &AsyncApp) {
    let found = find(target, cx).await;
    select(found.sky, target, cx).await;
    let lines = found.lines(true);
    if !lines.is_empty() {
        cx.update(|cx| tell(Text::new("add_component.sky.not_seen"), lines, cx));
    }
}

/// Selects the sky of the scene, so that the inspector shows it.
async fn select(sky: Option<ThingNumber>, target: &Target, cx: &AsyncApp) {
    let Some(sky) = sky else {
        return;
    };
    let link = target
        .project
        .read_with(cx, |project, cx| project.engine().read(cx).link());
    if let Some(link) = link {
        let select = Select {
            scene: target.scene.clone(),
            what: SelectWhat::Things(vec![sky]),
            how: SelectHow::Only,
        };
        if let Err(error) = link.ask(select, ANSWERS).await {
            tracing::debug!(%error, "the sky is not selected");
        }
    }
}

#[cfg(test)]
mod tests {
    use wrensmith_link::message::PartInfo;

    use super::*;

    const SETTINGS: &str = ON_CAMERAS[0];
    const LIGHT: &str = ON_CAMERAS[1];

    fn thing(number: u64, parts: &[&str]) -> ThingInfo {
        ThingInfo {
            thing: ThingNumber(number),
            name: None,
            parts: parts.iter().map(|part| (*part).into()).collect(),
            lists: Vec::new(),
        }
    }

    /// Cameras for 3D with these values of `Camera`, and a sky.
    fn found(things: &[&[&str]], draws: &[(u64, &str)]) -> Found {
        let things: Vec<_> = (1..)
            .zip(things)
            .map(|(number, parts)| thing(number, parts))
            .collect();
        let cameras = things.iter().filter(|one| has(&one.parts, CAMERA));
        let eyes = cameras.map(|one| {
            let text = draws
                .iter()
                .find(|(number, _)| ThingNumber(*number) == one.thing);
            let text = format!("{DRAWS} {{ {} }}", text.map_or("", |(_, text)| text));
            let content = ThingContent {
                thing: one.clone(),
                holder: ThingHolder::Top,
                parts: vec![PartInfo {
                    key: DRAWS.into(),
                    text: text.as_str().into(),
                }],
                version: None,
            };
            (one.thing, Eye::of(&content))
        });
        Found::of(&things, &eyes.collect())
    }

    fn add(things: &[u64], part: &str) -> SceneEdit {
        SceneEdit::AddPart {
            things: things.iter().copied().map(ThingNumber).collect(),
            part: part.into(),
        }
    }

    #[test]
    fn each_camera_gets_what_it_lacks() {
        let found = found(
            &[
                &[CAMERA],
                &[CAMERA, SETTINGS],
                &[super::super::chosen::FLAT_CAMERA],
                &[CAMERA, LIGHT, SETTINGS],
                &[CAMERA, OWN_LIGHTS[0]],
            ],
            &[],
        );
        let edits = found.edits();
        let [SceneEdit::Add { .. }, SceneEdit::Add { .. }, rest @ ..] = edits.as_slice() else {
            panic!("{edits:?}");
        };
        // The last one has a light of its own, and it keeps that.
        assert_eq!(rest, [add(&[1, 5], SETTINGS), add(&[1, 2], LIGHT)]);
    }

    #[test]
    fn a_scene_with_a_sun_keeps_it_and_its_sky() {
        let found = found(&[&[SUN], &[SKY], &[SKY]], &[]);
        assert_eq!(found.sky, Some(ThingNumber(2)));
        assert_eq!(found.edits().len(), 1);
        assert_eq!(found.for_cameras(), []);
        assert!(!found.is_seen, "there is no camera");
    }

    #[test]
    fn a_camera_on_top_of_another_one_gets_no_sky() {
        let camera: &[&str] = &[CAMERA];
        let part = "order: 1, viewport: Some(bevy_camera::camera::Viewport)";
        for (draws, getting) in [
            (&[(2, "order: 1")][..], &[1][..]),
            (&[(1, "order: -1")], &[1]),
            (&[(2, "is_active: false")], &[1, 2]),
            // The one below it is switched off, or it has a part of the window for itself.
            (&[(1, "is_active: false"), (2, "order: 1")], &[1, 2]),
            (&[(2, part)], &[1, 2]),
        ] {
            let found = found(&[camera, camera], draws);
            let wanted = [add(getting, SETTINGS), add(getting, LIGHT)];
            assert_eq!(found.for_cameras(), wanted, "{draws:?}");
        }
    }

    #[test]
    fn a_part_names_the_file_of_another_scene() {
        assert_eq!(other_scene(":\"a/b.bsn\"").as_deref(), Some("a/b.bsn"));
        assert_eq!(other_scene("@\"c.bsn\"").as_deref(), Some("c.bsn"));
        for other in [SKY, "@village::House", "#"] {
            assert_eq!(other_scene(other), None);
        }
    }
}
