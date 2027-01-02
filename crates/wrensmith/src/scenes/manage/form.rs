// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The window that asks for the name of a new scene.

use std::cell::Cell;
use std::path::Path;

use gpui_kit::base::TestSupportExt;
use gpui_kit::base::actions::{Cancel, Confirm};
use gpui_kit::component::button::ButtonVariants;
use gpui_kit::component::dialog::{DialogFooter, DialogId};
use gpui_kit::component::input::{Input, InputEvent, InputState, SelectAll};
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::radio::{Radio, RadioGroup};
use gpui_kit::component::{ActiveTheme, WindowExt, v_flex};
use gpui_kit::{
    AnyElement, App, AppContext, Context, Entity, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, SharedString, Styled, Subscription, Task, Window, div,
};
use wrensmith_link::message::PathInProject;
use wrensmith_project::{Saving, scenes, shapes};

use super::name::{self, Problem};
use super::{Known, files_changed};
use crate::language::Text;
use crate::layouts::give_back;
use crate::panels::documents::{self, Open};
use crate::pieces::{WithTip, button, text};
use crate::project::Project;
use crate::scenes::SCENE;
use crate::tasks;
use crate::theme::{TextSizes, scaled};

/// The name that a new scene gets when a person chooses none.
const NAME: &str = "new-scene";
/// The folder of the scenes in our templates.
const FOLDER: &str = "scenes";

/// What a new scene has.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Start {
    Deep,
    Flat,
    Empty,
}

impl Start {
    const ALL: [Self; 3] = [Self::Deep, Self::Flat, Self::Empty];

    const fn id(self) -> &'static str {
        match self {
            Self::Deep => "deep",
            Self::Flat => "flat",
            Self::Empty => "empty",
        }
    }

    const fn words(self) -> Text {
        match self {
            Self::Deep => Text::new("scene_file.start.deep"),
            Self::Flat => Text::new("scene_file.start.flat"),
            Self::Empty => Text::new("scene_file.start.empty"),
        }
    }

    const fn text(self) -> &'static str {
        match self {
            // The same camera and sun as in the template of a project.
            Self::Deep => include_str!("deep.bsn"),
            Self::Flat => include_str!("flat.bsn"),
            Self::Empty => "",
        }
    }
}

pub(super) struct Form {
    project: Entity<Project>,
    start: Start,
    name: Entity<InputState>,
    folder: Entity<InputState>,
    taken: Vec<PathInProject>,
    /// Why the last try did not work.
    failed: Option<SharedString>,
    work: Option<Task<()>>,
    dialog: Option<DialogId>,
    _changes: [Subscription; 2],
}

impl Form {
    pub(super) fn open(
        project: Entity<Project>,
        known: Known,
        folder: Option<String>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let beside = known.first.as_ref().or_else(|| known.taken.first());
        let usual = || beside.map_or(FOLDER, name::folder).to_owned();
        let folder = folder.unwrap_or_else(usual);
        let taken = known.taken;
        let name = name::free(&folder, NAME, &taken);
        let start = if known.is_flat {
            Start::Flat
        } else {
            Start::Deep
        };
        let form = cx.new(|cx| {
            let [name, folder] = [name, folder].map(|text| {
                cx.new(|cx| InputState::new(window, cx).default_value(SharedString::from(text)))
            });
            Self {
                _changes: [&name, &folder].map(|input| cx.subscribe(input, Self::changed)),
                project,
                start,
                name,
                folder,
                taken,
                failed: None,
                work: None,
                dialog: None,
            }
        });
        let buttons = cx.new(|cx| Buttons {
            _changes: cx.observe(&form, |_, _, cx| cx.notify()),
            form: form.clone(),
        });
        let (before, is_new) = (window.focused(cx), Cell::new(true));
        let shown = form.clone();
        let dialog = window.open_dialog(cx, move |dialog, window, cx| {
            if is_new.replace(false) {
                shown.read(cx).name.focus_handle(cx).focus(window, cx);
                // The first letter then replaces the name.
                window.on_next_frame(|window, cx| window.dispatch_action(Box::new(SelectAll), cx));
            }
            let goes = shown.clone();
            dialog
                .title(SharedString::from(Text::new("scene_file.new_title")))
                .width(scaled(440., cx))
                .child(shown.clone())
                .footer(buttons.clone())
                .on_close(give_back(before.clone()))
                .on_ok(move |_, window, cx| {
                    goes.update(cx, |form, cx| form.go(window, cx));
                    // It closes when the disk is done.
                    false
                })
        });
        form.update(cx, |form, _| form.dialog = Some(dialog));
    }

    fn changed(&mut self, _: Entity<InputState>, event: &InputEvent, cx: &mut Context<Self>) {
        if matches!(event, InputEvent::Change) {
            self.failed = None;
            cx.notify();
        }
    }

    fn scene(&self, cx: &App) -> Result<PathInProject, Problem> {
        let [folder, name] = [&self.folder, &self.name].map(|input| input.read(cx).value());
        name::scene(&folder, &name, &self.taken)
    }

    fn why_not(&self, cx: &App) -> Option<Text> {
        if self.work.is_some() {
            return Some(Text::new("scene_file.works"));
        }
        self.scene(cx).err().map(Problem::words)
    }

    fn go(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (None, Ok(scene)) = (&self.work, self.scene(cx)) else {
            return;
        };
        self.make(self.start, scene, window, cx);
        cx.notify();
    }

    fn make(
        &mut self,
        start: Start,
        scene: PathInProject,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let project = self.project.read(cx);
        let place = project.trusted().map(|trusted| trusted.root().clone());
        let Some((root, game)) = place.zip(project.game_folder()) else {
            self.failed = Some(Text::new("scene_file.no_folder").into());
            return;
        };
        let path = scene.as_str().to_owned();
        let write = move || {
            let why = |error: &dyn std::error::Error| {
                tracing::warn!("a scene was not made");
                Text::new("reason.not_written").with(&[("value", &shown(error))])
            };
            if start == Start::Deep {
                let assets = game.join(Path::new(scenes::ASSETS));
                shapes::bring(&root, &assets).map_err(|error| why(&error))?;
            }
            // Seen from the trusted folder, so nothing is written into another one in its place.
            match scenes::make(&root, &game.join(path), start.text()) {
                Ok(Saving::Saved) => Ok(()),
                Ok(Saving::Stopped) => Err(Problem::Taken.words().into()),
                Err(error) => Err(why(&error)),
            }
        };
        let made = tasks::on_own_thread("new scene", write, cx);
        self.work = Some(cx.spawn_in(window, async move |this, cx| {
            let made: Result<(), SharedString> = made.await;
            // Fails when the window closed in the meantime.
            drop(this.update_in(cx, |this, window, cx| match made {
                Ok(()) => {
                    files_changed(&this.project, cx);
                    this.close(window, cx);
                    let tab = documents::name(SCENE, scene.as_str());
                    window.defer(cx, move |window, cx| {
                        window.dispatch_action(Box::new(Open { tab }), cx);
                    });
                }
                Err(why) => this.did_not_work(why, cx),
            }));
        }));
    }

    fn did_not_work(&mut self, why: SharedString, cx: &mut Context<Self>) {
        (self.work, self.failed) = (None, Some(why));
        cx.notify();
    }

    fn close(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(dialog) = self.dialog {
            window.close_dialog_by_id(dialog, cx);
        }
    }

    /// Says what the name does, or what is wrong with it.
    fn hint(&self, cx: &App) -> (SharedString, bool) {
        if let Some(failed) = &self.failed {
            return (failed.clone(), true);
        }
        match self.scene(cx) {
            Err(problem) => (problem.words().into(), true),
            Ok(scene) => {
                let place = wrensmith_project::Foreign::<String>::from(scene.as_str());
                let place = place.to_string();
                let words = Text::new("scene_file.place").with(&[("place", &place)]);
                (words, false)
            }
        }
    }

    fn starts(start: Start, cx: &Context<Self>) -> AnyElement {
        let choices =
            Start::ALL.map(|start| Radio::new(start.id()).label(SharedString::from(start.words())));
        RadioGroup::vertical("scene-start")
            .selected_index(Start::ALL.iter().position(|it| *it == start))
            .children(choices)
            .on_change(cx.listener(|this, place: &usize, _, cx| {
                if let Some(chosen) = Start::ALL.get(*place) {
                    this.start = *chosen;
                    cx.notify();
                }
            }))
            .into_any_element()
    }
}

fn shown(error: &dyn std::error::Error) -> String {
    let mut words = error.to_string();
    if let Some(cause) = error.source() {
        words = format!("{words}: {cause}");
    }
    wrensmith_project::Foreign::from(words).to_string()
}

fn field(id: &'static str, name: Text, input: &Entity<InputState>, cx: &App) -> AnyElement {
    let input = Input::new(input).id(id).bg_field(cx).aria_label(name);
    v_flex()
        .id((id, 0_usize))
        .gap_1()
        .child(text("label", name))
        .child(input)
        .into_any_element()
}

impl Render for Form {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (hint, is_wrong) = self.hint(cx);
        let colour = if is_wrong {
            cx.theme().danger
        } else {
            cx.theme().muted_foreground
        };
        let name = field("scene-name", Text::new("scene_file.name"), &self.name, cx);
        let folder = Text::new("scene_file.folder");
        let folder = field("scene-folder", folder, &self.folder, cx);
        v_flex()
            .id("scene-form")
            .test_support()
            .text_normal()
            .gap_4()
            .child(
                v_flex().gap_1().child(name).child(
                    div().child(
                        LiveRegion::new("hint", hint)
                            .text_small()
                            .text_color(colour),
                    ),
                ),
            )
            .child(folder)
            .child(Self::starts(self.start, cx))
    }
}

/// The buttons below the fields. They know when the name works.
struct Buttons {
    form: Entity<Form>,
    _changes: Subscription,
}

impl Render for Buttons {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let form = self.form.read(cx);
        DialogFooter::new()
            .flex_wrap()
            .child(
                button("cancel", Text::new("unsaved.cancel"))
                    .on_click(|_, window, cx| window.dispatch_action(Box::new(Cancel), cx)),
            )
            .child(
                button("go", Text::new("scene_file.make"))
                    .primary()
                    .off_because(form.why_not(cx))
                    .on_click(|_, window, cx| {
                        window.dispatch_action(Box::new(Confirm { secondary: false }), cx);
                    }),
            )
    }
}

#[cfg(test)]
mod tests {
    use wrensmith_scene::Document;

    use super::Start;

    /// The real engine opens `all.bsn` in another test, so Bevy knows the ground.
    #[test]
    fn every_start_is_a_scene_and_its_ground_is_the_floor_of_the_shapes() {
        for (start, count) in [(Start::Deep, 3), (Start::Flat, 1), (Start::Empty, 0)] {
            assert_eq!(Document::read(start.text()).unwrap().count(), count);
        }
        let floor = include_str!("../add/all.bsn").lines();
        let floor = floor.filter(|line| line.starts_with("#Floor"));
        let parts: Vec<_> = floor
            .flat_map(|line| line.split(' ').skip(1).take(2))
            .collect();
        assert_eq!(parts.len(), 2);
        for part in parts {
            assert!(Start::Deep.text().contains(part), "{part}");
        }
    }
}
