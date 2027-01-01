// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The same list with only the models, for a thing whose own model is missing or broken.

use std::sync::Arc;

use gpui_kit::component::WindowExt;
use gpui_kit::component::command::{CommandGroup, CommandState};
use gpui_kit::{App, AppContext, Entity, Window};
use wrensmith_link::message::{
    EditScene, PathInProject, ReadThing, SceneAuthor, SceneCommand, SceneEdit, SceneText,
    ThingContent, ThingNumber,
};
use wrensmith_project::scenes;

use super::files::{File, Files};
use super::{in_dialog, items, list_of, look_for_files};
use crate::language::Text;
use crate::project::Project;
use crate::scenes::reasons;

/// A value of a thing that is this model, or a mesh or a material in it.
#[derive(Debug, Eq, PartialEq)]
struct Place {
    part: SceneText,
    /// What it takes from the model, such as `#Scene0`.
    label: String,
}

/// A thing with the model that it cannot use.
struct Broken {
    project: Entity<Project>,
    scene: PathInProject,
    thing: ThingNumber,
    places: Vec<Place>,
}

/// Lets a person choose a model in place of one that is missing or broken. That is one step of undo.
pub(crate) fn choose_another(
    project: &Entity<Project>,
    scene: PathInProject,
    thing: ThingNumber,
    model: &PathInProject,
    window: &Window,
    cx: &mut App,
) {
    let Some(path) = model.as_str().strip_prefix(scenes::ASSETS) else {
        return;
    };
    let path = path.trim_start_matches('/').to_owned();
    let opened = project.read(cx).engine().read(cx).scenes().read(cx);
    let question = ReadThing {
        scene: scene.clone(),
        thing,
    };
    let Some(content) = opened.ask(question) else {
        return;
    };
    let project = project.clone();
    window
        .spawn(cx, async move |cx| {
            let places = match content.answer().await {
                Ok(content) => places(&content, &path),
                Err(error) => {
                    drop(cx.update(|_, cx| reasons::tell_not_changed(&error, cx)));
                    return;
                }
            };
            // Fails when the window closed in the meantime.
            drop(cx.update(|window, cx| {
                if places.is_empty() {
                    reasons::say_not_changed(Text::new("unseen.file_elsewhere").into(), cx);
                    return;
                }
                let broken = Broken {
                    project,
                    scene,
                    thing,
                    places,
                };
                show(broken, path, window, cx);
            }));
        })
        .detach();
}

/// Finds where the scene itself names the model for this thing.
fn places(content: &ThingContent, model: &str) -> Vec<Place> {
    let parts = content.parts.iter();
    parts
        .filter_map(|part| {
            let (_, value) = part.text.as_str().split_once("(\"")?;
            let value = value.trim_end().strip_suffix("\")")?;
            let label = value.strip_prefix(model)?;
            (label.is_empty() || label.starts_with('#')).then(|| Place {
                part: part.key.clone(),
                label: label.to_owned(),
            })
        })
        .collect()
}

fn show(broken: Broken, model: String, window: &mut Window, cx: &mut App) {
    let files = look_for_files(&broken.project, &broken.scene, cx);
    let (list, broken) = (cx.new(|cx| CommandState::new(window, cx)), Arc::new(broken));
    let state = list.clone();
    in_dialog(&list, window, cx, move |window, cx| {
        let others = |files: &Files| -> Vec<File> {
            let all = files.all.iter();
            all.filter(|file| file.is_model() && !file.is_at(&model))
                .cloned()
                .collect()
        };
        let found = files.read(cx).found.as_ref().map_or_else(Vec::new, others);
        let broken = Arc::clone(&broken);
        let group = CommandGroup::new().items(items(&found));
        let words = [Text::new("unseen.which"), Text::new("unseen.enter")];
        list_of(&state, &files, false, words, window, cx)
            .empty(super::nothing(Text::new("unseen.no_model")))
            .group(group)
            .on_confirm(move |index, window, cx| {
                if let Some(file) = found.get(index.row) {
                    window.close_dialog(cx);
                    broken.take(file, cx);
                }
            })
    });
}

impl Broken {
    fn take(&self, file: &File, cx: &mut App) {
        let edits = self.places.iter().map(|place| SceneEdit::SetValue {
            things: vec![self.thing],
            part: place.part.clone(),
            field: "0".into(),
            value: file.with(&place.label),
        });
        let question = EditScene {
            scene: self.scene.clone(),
            command: SceneCommand {
                name: None,
                author: SceneAuthor::Person,
                edits: edits.collect(),
                gesture: None,
            },
        };
        let scenes = self.project.read(cx).engine().read(cx).scenes().clone();
        scenes.update(cx, |scenes, cx| scenes.change(question, cx));
    }
}
