// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a person sees when something is wrong with the file of an open scene, or with saving it.

use gpui_kit::assets::IconName;
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme, Sizable, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, Styled, Subscription, Window, div, rems,
};
use wrensmith_desk::DeskError;
use wrensmith_link::message::{PathInProject, Refusal, SceneFile};

use super::open::{NotSaved, OpenScenes, Opened, Saving};
use super::view::SceneView;
use super::{name, reasons};
use crate::bars::{self, Spot, StatusWords};
use crate::language::Text;
use crate::pieces::{WithTip, button, button_with_icon, mark};
use crate::project::Project;
use crate::projects;
use crate::window::reading;

/// What a button of the bar does with the scene.
type Act = fn(&mut OpenScenes, &PathInProject, &mut Context<OpenScenes>);

impl SceneView {
    /// Returns what the app saw at the file of an open scene. While the folder is away, the window says that in
    /// another place.
    fn file(&self, cx: &App) -> Option<SceneFile> {
        let scenes = self.engine.read(cx).scenes().read(cx);
        match scenes.get(&self.scene) {
            Some(Opened::IsOpen(state)) if self.project.read(cx).gone().is_none() => {
                Some(state.file)
            }
            _ => None,
        }
    }

    /// Tells a screen reader how a save goes, because the bar goes without a word when it worked.
    pub(super) fn save_news(&self, cx: &App) -> impl IntoElement + use<> {
        let scenes = self.engine.read(cx).scenes().read(cx);
        let words: SharedString = match scenes.saving(&self.scene) {
            Some(Saving::IsOnItsWay { .. }) => Text::new("scene.file_gone.saving").into(),
            Some(Saving::Worked { .. }) => {
                Text::new("scene.file_gone.saved").with(&[("name", &name(&self.scene))])
            }
            Some(Saving::Failed(_)) | None => SharedString::default(),
        };
        LiveRegion::new("save-news", words)
            .absolute()
            .size_0()
            .overflow_hidden()
    }

    /// Says above the picture what is wrong with the file, or with the last save, and has the buttons for it.
    ///
    /// The `Alert` of GPUI Kit 1.2.0 has no place for a button, and it is always an alert for a screen reader.
    pub(super) fn about_the_file(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let file = self.file(cx)?;
        let scenes = self.engine.read(cx).scenes().read(cx);
        let saving = scenes.saving(&self.scene);
        let name = name(&self.scene);
        let theme = cx.theme();
        let warns = |id, words: SharedString| {
            let words = LiveRegion::new("words", words);
            (id, theme.warning, IconName::TriangleAlert, words)
        };
        let (id, colour, icon, words) = match (file, saving) {
            (SceneFile::NoScene { line: Some(line) }, _) => {
                let line = line.to_string();
                let words = Text::new("scene.file_broken.line");
                let words = words.with(&[("name", &name), ("line", &line)]);
                warns("file-broken", words)
            }
            (SceneFile::NoScene { .. }, _) => {
                let words = Text::new("scene.file_broken.text");
                warns("file-broken", words.with(&[("name", &name)]))
            }
            (SceneFile::Changed, _) => {
                let words = Text::new("scene.file_changed.text");
                warns("file-changed", words.with(&[("name", &name)]))
            }
            (_, Some(Saving::Failed(why))) => {
                let words = Text::new("scene.file_gone.failed");
                let words = words.with(&[("name", &name), ("reason", &reason(why))]);
                let words = LiveRegion::new("failed", words).assertive();
                ("save-failed", theme.danger, IconName::CircleX, words)
            }
            (SceneFile::Gone, _) => {
                let words = Text::new("scene.file_gone.text");
                warns("file-gone", words.with(&[("name", &name)]))
            }
            _ => return None,
        };
        let is_saving = matches!(saving, Some(Saving::IsOnItsWay { .. }));
        let (save_name, save): (_, Act) = match file {
            SceneFile::NoScene { .. } | SceneFile::Changed => {
                (Text::new("scene.file_changed.save"), OpenScenes::save_over)
            }
            _ => (Text::new("scene.file_gone.save"), OpenScenes::save_shown),
        };
        let save = if is_saving {
            button("save-again", Text::new("scene.file_gone.saving"))
                .icon(Spinner::new().small())
                .off_because(Some(Text::new("scene.file_gone.is_saving")))
        } else {
            button_with_icon("save-again", IconName::Save, save_name, cx)
                .on_click(cx.listener(move |this, _, window, cx| this.do_it(save, window, cx)))
        };
        let take = (file == SceneFile::Changed && !is_saving).then(|| {
            let take = Text::new("scene.file_changed.take");
            button_with_icon("take-file", IconName::RefreshCw, take, cx).on_click(
                cx.listener(|this, _, window, cx| this.do_it(OpenScenes::take_file, window, cx)),
            )
        });
        // Long words scroll, so that the button is always there. It goes below them when there is no room beside them.
        let words = reading::text(
            "file-words",
            &self.words,
            [words.w_full().into_any_element()],
        );
        let words = h_flex()
            .flex_row_dir(cx)
            .flex_1()
            .min_w(rems(10.))
            .max_w_full()
            .gap_2()
            .child(mark(icon).text_color(colour))
            .child(v_flex().flex_1().min_w_0().max_h(rems(4.)).child(words));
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
            .children(take)
            .child(save);
        Some(reading::scrolls_with_keys(bar, &self.words).into_any_element())
    }

    fn do_it(&mut self, what: Act, window: &mut Window, cx: &mut Context<Self>) {
        // The button is off now, or goes with the bar.
        self.focus.focus(window, cx);
        let scenes = self.engine.read(cx).scenes().clone();
        scenes.update(cx, |scenes, cx| what(scenes, &self.scene, cx));
    }
}

pub(super) fn reason(why: &NotSaved) -> SharedString {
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
