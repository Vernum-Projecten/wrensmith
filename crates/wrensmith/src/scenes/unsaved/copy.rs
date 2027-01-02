// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A copy of the work in another place, for a scene that could not be saved.

use std::path::{Path, PathBuf};
use std::{io, iter};

use gpui_kit::{Context, IntoElement, SharedString, Styled, Window};
use same_file::{Handle, is_same_file};
use wrensmith_desk::{DeskError, SceneCopy};
use wrensmith_link::message::Refusal;
use wrensmith_project::scenes::ENDING;

use super::{How, NotSaved, Question, Row, Stage, look, reason};
use crate::language::Text;
use crate::pieces::{WithTip, at_start, button};
use crate::projects::{self, words};
use crate::tasks;
use crate::window::chooser;

/// A file somewhere else that has the work of a scene.
pub(super) struct Copy {
    file: PathBuf,
    /// Its path as the app writes it.
    shown: SharedString,
    /// The project has a file of the scene, and the copy is another one.
    leaves_the_file: bool,
}

impl Copy {
    pub(super) fn words(&self) -> SharedString {
        let text = if self.leaves_the_file {
            Text::new("unsaved.copy.is_elsewhere")
        } else {
            Text::new("unsaved.copy.is_in")
        };
        text.with(&[("file", &self.shown)])
    }
}

/// Why there is no copy.
enum NoCopy {
    /// The copy of another scene is in this file, and nobody else has that work.
    Taken,
    /// The system does not say whether it is.
    Unsure,
    Refused(Refusal),
}

/// Looks whether the copy of another scene is in this file. One file can have several paths, through a link or in other
/// letters.
fn look_at_others(to: &Path, others: &[PathBuf]) -> Result<(), NoCopy> {
    if others.iter().any(|other| other == to) {
        return Err(NoCopy::Taken);
    }
    if others.is_empty() {
        return Ok(());
    }
    let unsure = |error: io::Error| {
        tracing::warn!(%error, "nobody can say whether two copies are one file");
        NoCopy::Unsure
    };
    let file = match Handle::from_path(to) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        file => file.map_err(unsure)?,
    };
    for other in others {
        if Handle::from_path(other).map_err(unsure)? == file {
            return Err(NoCopy::Taken);
        }
    }
    Ok(())
}

/// Writes a copy, and says whether the project still has another file of the scene. It waits for the disk.
fn write(copy: &SceneCopy, to: &Path, own: &Path, others: &[PathBuf]) -> Result<bool, NoCopy> {
    look_at_others(to, others)?;
    copy.save(to).map_err(NoCopy::Refused)?;
    Ok(is_same_file(to, own).is_ok_and(|is_same| !is_same))
}

/// Returns a name for a copy that no other copy has.
fn free_name(name: &str, others: &[PathBuf]) -> String {
    let (stem, ending) = name.rsplit_once('.').unwrap_or((name, ENDING));
    let is_free = |name: &String| {
        let mut names = others
            .iter()
            .filter_map(|other| other.file_name()?.to_str());
        !names.any(|other| other.to_lowercase() == name.to_lowercase())
    };
    let more = (2_u32..).map(|number| format!("{stem}-{number}.{ending}"));
    let mut names = iter::once(name.to_owned()).chain(more);
    names.find(is_free).unwrap_or_else(|| name.to_owned())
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
        // A second click brings the dialog of the system to the front, which can be behind this window.
        let is_on = self.stage == Stage::Asks || self.stage == Stage::Chooses(place);
        let off = (!is_on).then(|| Text::new("unsaved.wait"));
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
        let others = self.rows.iter().filter_map(|row| row.copy.as_ref());
        let others: Vec<_> = others.map(|copy| copy.file.clone()).collect();
        let name = scene.as_str().rsplit('/').next().unwrap_or_default();
        let chosen = chooser::ask_for_new_file(folder, free_name(name, &others), cx);
        self.stage = Stage::Chooses(place);
        cx.notify();
        self.work = Some(cx.spawn_in(window, async move |this, cx| {
            let file = match chosen.recv().await {
                Ok(Ok(Some(file))) => file,
                Ok(Err(chooser::NoDialog)) => {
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
                this.stage = Stage::Copies;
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
                let write = move || write(&copy, &to, &own_file, &others);
                tasks::on_own_thread("copy of a scene", write, cx)
            });
            let Ok(written) = written else {
                return;
            };
            let written = written.await;
            drop(this.update_in(cx, |this, window, cx| match written {
                Ok(leaves_the_file) => {
                    if let Some(row) = this.rows.get_mut(place) {
                        row.seen = seen;
                        row.how = How::Waits;
                        row.copy = Some(Copy {
                            shown: words::folder(&file, home.as_deref()),
                            file,
                            leaves_the_file,
                        });
                    }
                    if this.is_safe() {
                        this.news = Some(Text::new("unsaved.safe"));
                    }
                    this.decides(window, cx);
                }
                Err(NoCopy::Taken) => {
                    let why = Text::new("unsaved.copy.taken").into();
                    this.copy_failed(place, why, window, cx);
                }
                Err(NoCopy::Unsure) => {
                    let why = Text::new("unsaved.copy.unsure").into();
                    this.copy_failed(place, why, window, cx);
                }
                Err(NoCopy::Refused(refusal)) => {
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

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use super::{NoCopy, free_name, look_at_others};

    #[test]
    fn two_copies_get_two_names() {
        let mut others = Vec::new();
        for name in ["main.bsn", "main-2.bsn", "main-3.bsn"] {
            assert_eq!(free_name("main.bsn", &others), name);
            others.push(PathBuf::from("/home/ada").join(name.to_uppercase()));
        }
        assert_eq!(free_name("island.bsn", &others), "island.bsn");
    }

    #[test]
    fn a_file_that_cannot_be_compared_is_not_replaced() {
        let folder = tempfile::tempdir().unwrap();
        let [first, second, free] =
            ["first.bsn", "second.bsn", "free.bsn"].map(|name| folder.path().join(name));
        fs::write(&first, "#Hut").unwrap();
        fs::write(&second, "#Tree").unwrap();
        let look = |to| look_at_others(to, std::slice::from_ref(&first));
        assert!(look(&second).is_ok() && look(&free).is_ok());
        assert!(matches!(look(&first), Err(NoCopy::Taken)));
        // Another program took the copy away, and its place is still taken.
        fs::remove_file(&first).unwrap();
        assert!(matches!(look(&first), Err(NoCopy::Taken)));
        assert!(matches!(look(&second), Err(NoCopy::Unsure)));
    }
}
