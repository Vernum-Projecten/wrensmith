// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a person sees when the file of an open scene is gone. The app has the last copy then.

use gpui_kit::assets::IconName;
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme, Sizable, h_flex};
use gpui_kit::{
    AnyElement, App, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, Styled, Subscription, Task, Window, div, rems,
};
use wrensmith_desk::DeskError;
use wrensmith_link::message::{Refusal, SceneFile};

use super::open::{NotSaved, OpenScenes, Opened};
use super::view::SceneView;
use super::{name, reasons};
use crate::bars::{self, Spot, StatusWords};
use crate::language::Text;
use crate::pieces::{WithTip, button, button_with_icon, mark};
use crate::project::Project;
use crate::projects;

/// A save that a person asked for in the tab.
pub(super) enum Saving {
    IsOnItsWay { _task: Task<()> },
    Failed(NotSaved),
}

impl SceneView {
    fn is_gone(&self, cx: &App) -> bool {
        let scenes = self.engine.read(cx).scenes().read(cx);
        matches!(scenes.get(&self.scene), Some(Opened::IsOpen(state)) if state.file == SceneFile::Gone)
            // The folder is away then, and the window says that in another place.
            && self.project.read(cx).gone().is_none()
    }

    /// Forgets how the last save went when the file is there.
    pub(super) fn hear_of_the_file(&mut self, _: Entity<OpenScenes>, cx: &mut Context<Self>) {
        if !self.is_gone(cx) {
            self.saving = None;
        }
        cx.notify();
    }

    /// Says above the picture that the file is gone, with a button that writes it again.
    ///
    /// The `Alert` of GPUI Kit 1.2.0 has no place for a button, and it is always an alert for a screen reader.
    pub(super) fn file_is_gone(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.is_gone(cx) {
            return None;
        }
        let name = name(&self.scene);
        let theme = cx.theme();
        let (id, colour, icon, words) = if let Some(Saving::Failed(why)) = &self.saving {
            let words = Text::new("scene.file_gone.failed");
            let words = words.with(&[("name", &name), ("reason", &reason(why))]);
            let words = LiveRegion::new("gone-failed", words).assertive();
            ("save-failed", theme.danger, IconName::CircleX, words)
        } else {
            let words = Text::new("scene.file_gone.text").with(&[("name", &name)]);
            let words = LiveRegion::new("gone-words", words);
            ("file-gone", theme.warning, IconName::TriangleAlert, words)
        };
        let save = if matches!(self.saving, Some(Saving::IsOnItsWay { .. })) {
            button("save-again", Text::new("scene.file_gone.saving"))
                .icon(Spinner::new().small())
                .off_because(Some(Text::new("scene.file_gone.is_saving")))
        } else {
            let save = Text::new("scene.file_gone.save");
            button_with_icon("save-again", IconName::Save, save, cx)
                .on_click(cx.listener(|this, _, window, cx| this.save_again(window, cx)))
        };
        // The button goes below both when there is no room beside them.
        let words = h_flex()
            .flex_row_dir(cx)
            .flex_1()
            .min_w(rems(10.))
            .max_w_full()
            .gap_2()
            .child(mark(icon).text_color(colour))
            .child(div().flex_1().min_w_0().child(words.w_full()));
        let bar = h_flex()
            .id(id)
            .test_support()
            .flex_row_dir(cx)
            .flex_wrap()
            .flex_shrink_0()
            .w_full()
            .gap_2()
            .px_3()
            .py_1()
            .bg(colour.opacity(0.1))
            .border_b_1()
            .border_color(colour)
            .child(words)
            .child(save);
        Some(bar.into_any_element())
    }

    fn save_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The button is off now, and goes with the bar.
        self.focus.focus(window, cx);
        let scenes = self.engine.read(cx).scenes().clone();
        let saved = scenes.read(cx).save(&self.scene, cx);
        let task = cx.spawn(async move |this, cx| {
            let saved = saved.await;
            // Fails when the tab closed in the meantime.
            drop(this.update(cx, |this, cx| {
                this.saving = saved.err().map(Saving::Failed);
                cx.notify();
            }));
        });
        self.saving = Some(Saving::IsOnItsWay { _task: task });
        cx.notify();
    }
}

fn reason(why: &NotSaved) -> SharedString {
    let refusal = match why {
        NotSaved::TookTooLong => return Text::new("scene.file_gone.no_answer").into(),
        NotSaved::Said(DeskError::Refused(refusal)) => refusal,
        NotSaved::Said(_) => return Text::new("scene.file_gone.unclear").into(),
    };
    match refusal {
        Refusal::NotSaved { problem, reason } => reasons::words(reason.as_ref(), problem).into(),
        Refusal::FileChanged => Text::new("scene.file_gone.made_again").into(),
        _ => Text::new("scene.file_gone.unclear").into(),
    }
}

/// The words in the bar at the bottom of the window.
struct Status {
    /// Nothing in the start screen.
    of: Option<(Entity<Project>, Entity<OpenScenes>)>,
    _changes: Option<[Subscription; 2]>,
}

pub(super) fn add(cx: &mut App) {
    bars::add(
        Spot::Saving,
        |window, cx: &mut Context<Status>| {
            let of = projects::of_window(window, cx).map(|project| {
                let scenes = project.read(cx).engine().read(cx).scenes().clone();
                (project, scenes)
            });
            let changes = of.as_ref().map(|(project, scenes)| {
                [
                    cx.observe(project, |_, _, cx| cx.notify()),
                    cx.observe(scenes, |_, _, cx| cx.notify()),
                ]
            });
            Status {
                of,
                _changes: changes,
            }
        },
        cx,
    );
}

impl Render for Status {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let of = self.of.as_ref();
        let of = of.filter(|(project, _)| project.read(cx).gone().is_none());
        let gone = of.and_then(|(_, scenes)| scenes.read(cx).not_on_the_disk());
        match gone {
            Some(scene) => {
                let words = Text::new("scene.file_gone.status").with(&[("name", &name(scene))]);
                StatusWords::new("scene-not-on-disk", words).into_any_element()
            }
            None => div().into_any_element(),
        }
    }
}
