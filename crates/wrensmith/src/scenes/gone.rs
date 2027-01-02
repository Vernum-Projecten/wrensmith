// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a person sees when something is wrong with the file of an open scene, or with saving it.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::Button;
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme, Sizable};
use gpui_kit::{
    AnyElement, App, Context, Entity, IntoElement, Render, SharedString, Subscription, Window, div,
    rems,
};
use wrensmith_desk::DeskError;
use wrensmith_link::message::{FileAnswer, PathInProject, Refusal, SceneFile};

use super::compare::{self, Comparing};
use super::open::{NotSaved, OpenScenes, Opened, Saving};
use super::view::SceneView;
use super::{name, reasons};
use crate::bars::{self, Spot, StatusWords};
use crate::language::Text;
use crate::pieces::{BESIDE, WithTip, button_with_icon, button_with_sign, line, spoken};
use crate::project::Project;
use crate::projects;
use crate::theme::scaled;

/// What a button of the bar does with the scene.
type Act = fn(&mut OpenScenes, &PathInProject, &mut Context<OpenScenes>);

/// The least width of the view where the buttons about a changed file stand in one row, in root sizes.
const ROOM_FOR_ALL: f32 = 42.;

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
        spoken("save-news", words)
    }

    /// Says over the picture what is wrong with the file, or with the last save, and has the buttons for it.
    ///
    /// The `Alert` of GPUI Kit 1.2.0 has no place for a button, and it is always an alert for a screen reader.
    pub(super) fn about_the_file(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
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
        let is_changed = file == SceneFile::Changed;
        let save = if is_saving {
            let sign = Spinner::new().with_size(scaled(BESIDE, cx));
            let name = Text::new("scene.file_gone.saving");
            button_with_sign("save-again", sign, name, cx)
                .off_because(Some(Text::new("scene.file_gone.is_saving")))
        } else {
            button_with_icon("save-again", IconName::Save, save_name, cx).on_click(cx.listener(
                move |this, _, window, cx| {
                    if is_changed {
                        // It counts only for the file that was compared.
                        this.focus.focus(window, cx);
                        let over = FileAnswer::KeepScene;
                        this.comparing.update(cx, |it, cx| it.answer(over, cx));
                    } else {
                        this.do_it(save, window, cx);
                    }
                },
            ))
        };
        let (looks, scroll) = ((colour, icon), &self.words);
        let buttons = if is_changed && !is_saving {
            self.about_both(save, window, cx)
        } else {
            vec![save]
        };
        Some(line(id, looks, words, scroll, buttons, window, cx))
    }

    /// Returns the buttons for a file that another program changed. With little room there is one, and its window has the
    /// others.
    fn about_both(&self, save: Button, window: &Window, cx: &Context<Self>) -> Vec<Button> {
        let compare = Text::new("scene.file_changed.compare");
        let compare = button_with_icon("compare-file", IconName::Columns2, compare, cx).on_click(
            cx.listener(|this, _, window, cx| {
                compare::show(&this.comparing, &this.focus, window, cx);
            }),
        );
        if self.room.get().width < rems(ROOM_FOR_ALL).to_pixels(window.rem_size()) {
            return vec![compare];
        }
        let comparing = self.comparing.read(cx);
        let has_choices = comparing.has_choices();
        // Nobody knows yet which contents of the file it would replace.
        let save = save.off_because(comparing.looks());
        let keep = Text::new("scene.file_changed.keep");
        let cannot = || Text::new("scene.compare.cannot");
        let why_not = comparing
            .looks()
            .or_else(|| comparing.has_failed().then(cannot));
        let keep = button_with_icon("keep-both-in-line", IconName::Merge, keep, cx)
            .loading(comparing.is_keeping())
            .off_because(why_not)
            .on_click(cx.listener(|this, _, window, cx| {
                this.focus.focus(window, cx);
                this.comparing.update(cx, Comparing::keep);
            }));
        let take = Text::new("scene.file_changed.take");
        let take = button_with_icon("take-file", IconName::RefreshCw, take, cx).on_click(
            cx.listener(|this, _, window, cx| this.do_it(OpenScenes::take_file, window, cx)),
        );
        // What nearly everybody wants comes first. With something to choose, that is the window.
        if has_choices {
            vec![compare, take, save]
        } else {
            vec![keep, compare, take, save]
        }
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
