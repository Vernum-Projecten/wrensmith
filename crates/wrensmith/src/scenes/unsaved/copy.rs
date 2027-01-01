// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A copy of the work in another place, for a scene that could not be saved.

use std::path::Path;

use gpui_kit::{Context, IntoElement, SharedString, Styled, Window};
use wrensmith_desk::DeskError;

use super::{How, NotSaved, Question, Row, Stage, look, reason};
use crate::language::Text;
use crate::pieces::{WithTip, at_start, button};
use crate::projects::{self, words};
use crate::tasks;

/// A file somewhere else that has the work of a scene.
pub(super) struct Copy {
    /// Its path as the app writes it.
    file: SharedString,
    /// The person can also choose the file of the scene itself.
    is_own_file: bool,
}

impl Copy {
    pub(super) fn words(&self) -> SharedString {
        let text = if self.is_own_file {
            Text::new("unsaved.copy.is_in")
        } else {
            Text::new("unsaved.copy.is_elsewhere")
        };
        text.with(&[("file", &self.file)])
    }
}

impl Question {
    /// Makes the button below a scene that could not be saved.
    pub(super) fn copy_button(
        &self,
        place: usize,
        row: &Row,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if !matches!(row.how, How::Failed(_)) {
            return None;
        }
        let off = (self.stage != Stage::Asks).then(|| Text::new("unsaved.wait"));
        let copy = button("save-copy", Text::new("unsaved.copy.save"))
            .off_because(off)
            .on_click(cx.listener(move |this, _, window, cx| this.save_copy(place, window, cx)));
        Some(at_start(copy, cx).mt_1())
    }

    /// Asks the system for a place, and writes the work there.
    fn save_copy(&mut self, place: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.rows.get(place) else {
            return;
        };
        let Some(asked) = self.asked.get(row.of) else {
            return;
        };
        let scene = row.seen.scene().clone();
        let root = asked.project.read(cx).root().folder().to_owned();
        let own_file = root.join(scene.as_str());
        // The folder of the project can be the one that takes nothing.
        let home = projects::the(cx).read(cx).home().map(Path::to_owned);
        let folder = home.clone().unwrap_or(root);
        let name = scene.as_str().rsplit('/').next();
        let chosen = cx.prompt_for_new_path(&folder, name);
        self.stage = Stage::Copies;
        cx.notify();
        self.work = Some(cx.spawn_in(window, async move |this, cx| {
            let file = match chosen.await {
                Ok(Ok(Some(file))) => file,
                Ok(Err(error)) => {
                    tracing::warn!(%error, "the system shows no window to choose a file");
                    let why = Text::new("unsaved.copy.no_window").into();
                    drop(this.update_in(cx, |this, window, cx| {
                        this.copy_failed(place, why, window, cx);
                    }));
                    return;
                }
                // The person closed it again.
                Ok(Ok(None)) | Err(_) => {
                    drop(this.update_in(cx, Self::decides));
                    return;
                }
            };
            // The work as it is now, which can be newer than what the question began with.
            let copy = this.update(cx, |this, cx| {
                let row = this.rows.get_mut(place)?;
                row.how = How::IsSaving;
                cx.notify();
                Some(this.asked.get(row.of)?.deciding.copy(scene))
            });
            let Ok(Some(copy)) = copy else {
                return;
            };
            let Ok(Some(copy)) = copy.answer().await else {
                // Nothing is unsaved any more.
                let rows = look(&this, cx).await;
                drop(this.update_in(cx, |this, window, cx| this.look_again(rows, window, cx)));
                return;
            };
            let (seen, to) = (copy.of().clone(), file.clone());
            let written = this.update(cx, |_, cx| {
                tasks::on_own_thread("copy of a scene", move || copy.save(&to), cx)
            });
            let Ok(written) = written else {
                return;
            };
            let written = written.await;
            drop(this.update_in(cx, |this, window, cx| match written {
                Ok(()) => {
                    if let Some(row) = this.rows.get_mut(place) {
                        let is_own_file = file == own_file;
                        let file = words::folder(&file, home.as_deref());
                        row.seen = seen;
                        row.how = How::Waits;
                        row.copy = Some(Copy { file, is_own_file });
                    }
                    if this.is_safe() {
                        this.news = Some(Text::new("unsaved.safe"));
                    }
                    this.decides(window, cx);
                }
                Err(refusal) => {
                    let why = reason(&NotSaved::Said(DeskError::Refused(refusal)));
                    let why = Text::new("unsaved.copy.failed").with(&[("reason", &why)]);
                    this.copy_failed(place, why, window, cx);
                }
            }));
        }));
    }

    fn copy_failed(
        &mut self,
        place: usize,
        why: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(row) = self.rows.get_mut(place) {
            row.how = How::Failed(why);
        }
        self.decides(window, cx);
    }

    /// Gives the question back to the person.
    fn decides(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.stage = Stage::Asks;
        self.save.focus(window, cx);
        cx.notify();
    }
}
