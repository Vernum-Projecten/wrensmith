// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The whole sky in one step: a thing for the sky, a sun when there is none, and what each camera needs to show it.

use gpui_kit::component::notification::NotificationType;
use gpui_kit::{App, AsyncApp, Entity, Window};
use wrensmith_link::message::{
    PathInProject, SceneEdit, SceneText, Select, SelectHow, SelectWhat, ThingHolder, ThingNumber,
    ThingPlace,
};
use wrensmith_project::features::Wanted;

use super::manifest::{self, Needs};
use super::{Adding, CAMERAS, Target, What, question, things};
use crate::bevy_names::{self, PartName};
use crate::language::Text;
use crate::messages::{self, Message, Topic, words};
use crate::project::Project;
use crate::scenes::add::{ANSWERS, sun};

/// The sky itself.
pub(super) const SKY: &str = "bevy_light::atmosphere::Atmosphere";
/// What each camera needs: the one that shows the sky, and the one that lets the sky light things.
const ON_CAMERAS: [&str; 2] = [
    "bevy_pbr::atmosphere::AtmosphereSettings",
    "bevy_light::probe::AtmosphereEnvironmentMapLight",
];
const SUN: &str = "bevy_light::directional_light::DirectionalLight";

/// What a scene has for a sky.
#[derive(Debug, Default, PartialEq)]
struct Found {
    sky: Option<ThingNumber>,
    has_sun: bool,
    /// The cameras that lack each of [`ON_CAMERAS`].
    lacking: [Vec<ThingNumber>; 2],
}

impl Found {
    fn note(&mut self, thing: ThingNumber, parts: &[SceneText]) {
        let has = |kind: &str| parts.iter().any(|part| part.as_str() == kind);
        if has(SKY) && self.sky.is_none() {
            self.sky = Some(thing);
        }
        self.has_sun |= has(SUN);
        if has(CAMERAS[0]) {
            for (part, lacking) in ON_CAMERAS.iter().zip(&mut self.lacking) {
                if !has(part) {
                    lacking.push(thing);
                }
            }
        }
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

    /// Returns everything that makes a sky. `on` is a thing that gets it, and without one it is a thing of its own.
    fn edits(&self, on: Option<ThingNumber>) -> Vec<SceneEdit> {
        let add = |things| SceneEdit::Add {
            place: ThingPlace::LastIn(ThingHolder::Top),
            things,
        };
        let sky = match on {
            Some(thing) => SceneEdit::AddPart {
                things: vec![thing],
                part: SKY.into(),
            },
            None => add(format!("#Sky {SKY}").into()),
        };
        let sun = (!self.has_sun).then(|| add(sun()));
        let all = [sky].into_iter().chain(sun);
        all.chain(self.for_cameras()).collect()
    }
}

async fn find(target: &Target, cx: &AsyncApp) -> Found {
    let mut found = Found::default();
    for one in things(target, cx).await {
        found.note(one.thing, &one.parts);
    }
    found
}

/// Whether a part makes a camera that can show the sky.
pub(super) fn is_for(kind: &str) -> bool {
    kind == CAMERAS[0]
}

/// Gives new cameras what they need, so that they show the sky that the scene has.
pub(super) async fn for_new_cameras(
    target: &Target,
    cameras: &[ThingNumber],
    cx: &AsyncApp,
) -> Vec<SceneEdit> {
    let mut found = Found::default();
    for one in things(target, cx).await {
        if cameras.contains(&one.thing) {
            let camera = [CAMERAS[0].into()];
            let parts: Vec<SceneText> = one.parts.iter().cloned().chain(camera).collect();
            found.note(one.thing, &parts);
        } else if one.parts.iter().any(|part| part.as_str() == SKY) {
            found.sky = Some(one.thing);
        }
    }
    if found.sky.is_some() {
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
    let has_sky = find(&target, cx).await.sky.is_some();
    if has_sky {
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
    cx: &App,
) {
    add_to(Target::of_scene(project, scene), None, window, cx);
}

/// Adds the sky to a thing, or as a thing of its own.
pub(super) fn add_to(target: Target, on: Option<ThingNumber>, window: &Window, cx: &App) {
    let needs = manifest::look(wanted(), &target.project, cx);
    window
        .spawn(cx, async move |cx| {
            let found = find(&target, cx).await;
            let edits = if found.sky.is_some() {
                select_first(&target, cx).await;
                // Fails when the window closed in the meantime.
                drop(cx.update(|_, cx| tell_it_is_there(cx)));
                found.for_cameras()
            } else {
                found.edits(on)
            };
            if edits.is_empty() {
                return;
            }
            let adding = Adding {
                what: What::Sky(edits),
                needs: needs.await,
            };
            if adding.needs == Needs::Nothing {
                super::add(adding, &target, Vec::new(), cx).await;
                return;
            }
            // Fails when the window closed in the meantime.
            drop(cx.update(|window, cx| question::ask(adding, target, None, window, cx)));
        })
        .detach();
}

fn tell_it_is_there(cx: &mut App) {
    let message = Message {
        topic: Topic::NotAdded,
        kind: NotificationType::Info,
        title: words(Text::new("add_component.sky.is_there")),
        lines: vec![words(Text::new("add_component.sky.is_selected"))],
        offers: Vec::new(),
        on_close: None,
    };
    messages::show(message, cx);
}

/// Selects the sky of the scene, so that the inspector shows it.
pub(super) async fn select_first(target: &Target, cx: &AsyncApp) {
    let Some(sky) = find(target, cx).await.sky else {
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
    use super::*;

    fn found(things: &[&[&str]]) -> Found {
        let mut found = Found::default();
        for (number, parts) in (1..).zip(things) {
            let parts: Vec<SceneText> = parts.iter().map(|part| (*part).into()).collect();
            found.note(ThingNumber(number), &parts);
        }
        found
    }

    #[test]
    fn each_camera_gets_what_it_lacks() {
        let [settings, light] = ON_CAMERAS;
        let found = found(&[
            &[CAMERAS[0]],
            &[CAMERAS[0], settings],
            &[CAMERAS[1]],
            &[CAMERAS[0], light, settings],
        ]);
        let edits = found.edits(None);
        let [SceneEdit::Add { .. }, SceneEdit::Add { .. }, rest @ ..] = edits.as_slice() else {
            panic!("{edits:?}");
        };
        let add = |things: &[u64], part: &str| SceneEdit::AddPart {
            things: things.iter().copied().map(ThingNumber).collect(),
            part: part.into(),
        };
        assert_eq!(rest, [add(&[1], settings), add(&[1, 2], light)]);
    }

    #[test]
    fn a_scene_with_a_sun_keeps_it_and_its_sky() {
        let found = found(&[&[SUN], &[SKY], &[SKY]]);
        assert_eq!(found.sky, Some(ThingNumber(2)));
        assert_eq!(found.edits(Some(ThingNumber(1))).len(), 1);
        assert_eq!(found.for_cameras(), []);
    }
}
