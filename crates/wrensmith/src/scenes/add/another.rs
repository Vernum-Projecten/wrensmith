// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A list with only the models of the project, for a thing whose own model is missing or broken.

use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::command::{Command, CommandGroup, CommandItem, CommandState};
use gpui_kit::component::{ActiveTheme, Sizable, WindowExt, h_flex, v_flex};
use gpui_kit::{
    App, AppContext, Entity, Focusable, InteractiveElement, ParentElement, SharedString, Styled,
    Window, div,
};
use wrensmith_link::message::{
    EditScene, PathInProject, ReadThing, SceneAuthor, SceneCommand, SceneEdit, SceneText,
    ThingContent, ThingNumber,
};
use wrensmith_project::scenes;

use super::files::{File, Files, Shelf};
use super::{about_files, look_for_files};
use crate::language::Text;
use crate::layouts::give_back;
use crate::palette;
use crate::project::Project;
use crate::scenes::reasons;
use crate::theme::{TextSizes, scaled};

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
        list_of(&state, &files, window, cx)
            .empty(|_, _, _| super::nothing(Text::new("unseen.no_model")))
            .group(group)
            .on_confirm(move |index, window, cx| {
                if let Some(file) = found.get(index.row) {
                    window.close_dialog(cx);
                    broken.take(file, cx);
                }
            })
    });
}

/// Opens a list where a person looks, and gives the focus back when it closes.
fn in_dialog(
    list: &Entity<CommandState>,
    window: &mut Window,
    cx: &mut App,
    build: impl Fn(&mut Window, &mut App) -> Command + 'static,
) {
    let (before, build) = (window.focused(cx), Rc::new(build));
    let field = list.downgrade();
    window.open_dialog(cx, move |dialog, window, cx| {
        let build = Rc::clone(&build);
        dialog
            .close_button(false)
            .on_close(give_back(before.clone()))
            .p_0()
            .width(scaled(560., cx))
            .margin_top(palette::top(window, cx))
            .content(move |content, window, cx| {
                let list = build(window, cx);
                content.child(div().id("add").test_support().child(list))
            })
    });
    // The dialog takes the focus when it is there.
    window.on_next_frame(move |window, cx| {
        if let Some(field) = field.upgrade() {
            field.focus_handle(cx).focus(window, cx);
        }
    });
}

/// Builds the list without anything in it. Below it stands what is known about the files.
fn list_of(
    list: &Entity<CommandState>,
    files: &Entity<Shelf>,
    window: &Window,
    cx: &App,
) -> Command {
    let found = files.read(cx).found.as_ref();
    let is_missing = found.is_some_and(|found| found.missing.is_some());
    // What is said below the list needs room too, also with large text in a small window.
    let said = scaled(if is_missing { 90. } else { 0. }, cx);
    let height = (palette::height(window, cx) - said).max(scaled(40., cx));
    let files = files.clone();
    let asks = Text::new("unseen.which");
    Command::new(list)
        .large()
        .bordered(false)
        .rounded(cx.theme().radius_lg)
        .highlight_matches(true)
        .placeholder(asks)
        .aria_label(asks)
        .max_h(height)
        .footer(move |state, _, cx| {
            let words = [Text::new("add.arrows"), Text::new("unseen.enter")];
            let keys = h_flex()
                .flex_row_dir(cx)
                .flex_wrap()
                .gap_x_4()
                .gap_y_2()
                .px_4()
                .py_2()
                .border_t_1()
                .border_color(cx.theme().border)
                .text_small()
                .text_color(cx.theme().muted_foreground)
                .children(words.map(SharedString::from));
            let about = about_files(&files, &state.focus_handle(cx), cx);
            v_flex().child(about).child(keys)
        })
}

fn items(files: &[File]) -> impl Iterator<Item = CommandItem> {
    files.iter().map(|file| {
        CommandItem::new()
            .label(file.label())
            .icon(file.sign())
            .keywords([SharedString::from(Text::new("add.from_project"))])
    })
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
