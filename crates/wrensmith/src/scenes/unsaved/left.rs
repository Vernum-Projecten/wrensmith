// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The unsaved work of a project whose place another folder has now. It stands in the question about that folder, and can
//! be saved anywhere else. Nothing here reads or writes the new folder by itself.

use std::cell::Cell;
use std::path::PathBuf;

use async_channel::Receiver;
use gpui_kit::base::ElementExt;
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::{StyledExt, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    App, Context, FocusHandle, IntoElement, ParentElement, Render, ScrollHandle, SharedString,
    Styled, Task, Window, div,
};
use wrensmith_desk::SceneCopy;
use wrensmith_link::message::PathInProject;

use super::How;
use super::copy::{self, Copy, choose};
use super::rows::{About, draw, folder_of, list};
use crate::language::Text;
use crate::pieces::{WithTip, at_start, button, text};
use crate::scenes::open::LeftWork;
use crate::window::{questions, reading};

/// One scene that no file has as it is.
struct Row {
    work: SceneCopy,
    how: How,
    copy: Option<Copy>,
    /// Each place that a copy went to. On a disk that gives no answer it can still come there much later.
    places: Vec<PathBuf>,
    save: FocusHandle,
}

/// How the question with this work stands.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Question {
    NotShown,
    IsShown,
    /// The app gave the focus to the words, and it goes on from there by itself when the work comes.
    WaitsForWork,
}

/// The scenes with unsaved work, each with a button that saves it elsewhere.
pub(crate) struct Left {
    /// The place where the project was.
    root: PathBuf,
    rows: Vec<Row>,
    work: LeftWork,
    /// The scenes that do not come back by themselves. Nothing as long as nobody knows it, also after a mistake.
    not_kept: Option<Vec<PathInProject>>,
    /// Closes when it is known what becomes of the work.
    ends: Receiver<()>,
    question: Question,
    /// What a person who leaves wants as soon as that is known. Only their last wish counts.
    wish: Option<Wish>,
    /// Gets the focus when there is nothing more to save.
    goes_on: FocusHandle,
    /// The words of the question. They have the focus while nobody knows yet what there is to save.
    words: FocusHandle,
    /// The row for which the person chooses a place, in a dialog of the system.
    chooses: Option<usize>,
    chosen: Option<Task<()>>,
    /// The copies on their way.
    writes: Vec<Task<()>>,
    /// The person tried to leave, and some work would be gone.
    was_held: bool,
    /// Where the words of the question are.
    scroll: ScrollHandle,
    /// The scene that the next picture of the question scrolls to. What the person hears stands right above the first one.
    shows: Cell<Option<usize>>,
    _comes: Task<()>,
}

/// Something that happens once nobody has to wait any more, such as the end of the app.
type Wish = Box<dyn FnOnce(&mut App)>;

impl Left {
    /// Gets the work from the scenes that close.
    pub(crate) fn new(
        work: LeftWork,
        root: PathBuf,
        goes_on: FocusHandle,
        cx: &mut Context<Self>,
    ) -> Self {
        let (until_then, ends) = async_channel::bounded(1);
        let left = work.clone();
        let comes = cx.spawn(async move |this, cx| {
            let copies = left.copies().await;
            // Fails when the question is gone.
            drop(this.update(cx, |this, cx| {
                this.rows = copies
                    .into_iter()
                    .map(|work| Row {
                        work,
                        how: How::Waits,
                        copy: None,
                        places: Vec::new(),
                        save: cx.focus_handle(),
                    })
                    .collect();
                cx.notify();
            }));
            let not_kept = left.not_kept().await;
            drop(this.update(cx, |this, cx| {
                this.not_kept = not_kept;
                cx.notify();
            }));
            drop(until_then);
        });
        Self {
            root,
            rows: Vec::new(),
            work,
            not_kept: None,
            ends,
            question: Question::NotShown,
            wish: None,
            goes_on,
            words: cx.focus_handle(),
            chooses: None,
            chosen: None,
            writes: Vec::new(),
            was_held: false,
            scroll: ScrollHandle::new(),
            shows: Cell::new(None),
            _comes: comes,
        }
    }

    /// Whether a scene is in no file yet.
    pub(crate) fn has_work(&self) -> bool {
        self.rows.iter().any(|row| row.copy.is_none())
    }

    /// Says what the person has to finish first. A disk that gives no answer to a copy holds nobody here.
    pub(crate) fn busy(&self) -> Option<Text> {
        self.chooses.map(|_| Text::new("unsaved.chooses"))
    }

    /// Returns a channel that closes when it is known what becomes of the work.
    pub(crate) fn ends(&self) -> Receiver<()> {
        self.ends.clone()
    }

    pub(crate) const fn goes_on(&self) -> &FocusHandle {
        &self.goes_on
    }

    pub(crate) fn is_shown(&self) -> bool {
        self.question != Question::NotShown
    }

    pub(crate) const fn stands_in_a_question(&mut self) {
        self.question = Question::IsShown;
    }

    /// Keeps what the person wants, in the place of an earlier wish. Returns whether there was none.
    pub(crate) fn wants(&mut self, wish: Wish) -> bool {
        self.wish.replace(wish).is_none()
    }

    pub(crate) const fn take_wish(&mut self) -> Option<Wish> {
        self.wish.take()
    }

    /// Whether it is known what becomes of the work.
    pub(crate) const fn is_known(&self) -> bool {
        self.not_kept.is_some()
    }

    /// Whether a scene would be gone for good, or nobody can say that it would not.
    pub(crate) fn can_be_lost(&self) -> bool {
        let is_lost = |row: &Row| match &self.not_kept {
            None => true,
            Some(not_kept) => not_kept.contains(row.work.of().scene()),
        };
        self.rows
            .iter()
            .any(|row| row.copy.is_none() && is_lost(row))
            // Nobody knows yet whether there is work.
            || (self.rows.is_empty() && self.not_kept.is_none())
    }

    /// Says that the question stays, because some work would be gone.
    pub(crate) fn holds(&mut self, cx: &mut Context<Self>) {
        self.was_held = true;
        self.shows_next();
        cx.notify();
    }

    pub(crate) const fn scroll(&self) -> &ScrollHandle {
        &self.scroll
    }

    /// Returns what the person hears about what they did.
    fn news(&self) -> Option<Text> {
        if self.has_work() {
            let is_held = self.was_held && self.can_be_lost();
            is_held.then(|| Text::new("trust.ended.save_first"))
        } else {
            Some(Text::new("unsaved.safe"))
        }
    }

    /// Gives up what has no copy, because the person said so.
    pub(crate) fn give_up(&mut self, cx: &mut Context<Self>) {
        for row in self.rows.drain(..) {
            self.work.is_settled(row.work.of().scene().clone());
        }
        self.not_kept = Some(Vec::new());
        cx.notify();
    }

    /// Gives the focus to what the person most likely needs next: the first scene without a copy, or the way on. That way can
    /// cost the work, so nothing has the focus that a key could press before the work is known.
    pub(crate) fn focus_next(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let row = self.next().and_then(|place| self.rows.get(place));
        let (question, otherwise) = if row.is_none() && self.can_be_lost() {
            (Question::WaitsForWork, &self.words)
        } else {
            (Question::IsShown, &self.goes_on)
        };
        let next = row.map_or(otherwise, |row| &row.save);
        next.focus(window, cx);
        self.question = question;
        self.shows_next();
        cx.notify();
    }

    /// Goes on with the focus when the work comes only after the question, unless the person moved it meanwhile.
    pub(crate) fn work_came(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_known = !self.rows.is_empty() || self.is_known();
        if self.question != Question::WaitsForWork || !is_known {
            return;
        }
        self.question = Question::IsShown;
        if self.words.is_focused(window) {
            self.focus_next(window, cx);
            // A key can be on its way that was not for this button.
            questions::has_changed(window, cx);
        }
    }

    pub(crate) const fn words(&self) -> &FocusHandle {
        &self.words
    }

    fn next(&self) -> Option<usize> {
        self.rows.iter().position(|row| row.copy.is_none())
    }

    fn shows_next(&self) {
        self.shows.set(Some(self.next().unwrap_or_default()));
    }

    fn save(&mut self, place: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.rows.get(place) else {
            return;
        };
        let work = row.work.clone();
        let others = self.places_of_others(place);
        let chosen = choose(work.of().scene(), self.root.clone(), &others, cx);
        self.chooses = Some(place);
        self.chosen = Some(cx.spawn_in(window, async move |this, cx| {
            let chosen = chosen.await;
            // Fails when the question is gone.
            drop(this.update_in(cx, |this, window, cx| {
                this.chooses = None;
                match chosen {
                    Ok(Some(file)) => this.write(place, file, window, cx),
                    Ok(None) => cx.notify(),
                    Err(why) => this.stands(place, How::Failed(why), cx),
                }
            }));
        }));
        cx.notify();
    }

    /// Writes a copy. Meanwhile the person can choose another place, because this disk may never answer.
    fn write(&mut self, place: usize, file: PathBuf, window: &Window, cx: &mut Context<Self>) {
        let others = self.places_of_others(place);
        let Some(row) = self.rows.get_mut(place) else {
            return;
        };
        row.places.push(file.clone());
        let work = row.work.clone();
        self.stands(place, How::IsSaving, cx);
        self.writes.push(cx.spawn_in(window, async move |this, cx| {
            let saved = copy::save(work, file.clone(), None, others, cx).await;
            drop(this.update_in(cx, |this, window, cx| {
                let Some(row) = this.rows.get_mut(place) else {
                    return;
                };
                match saved {
                    Ok(copy) => {
                        row.copy = Some(copy);
                        this.work.is_settled(row.work.of().scene().clone());
                        this.stands(place, How::Waits, cx);
                        this.focus_next(window, cx);
                    }
                    // Another place has it already.
                    Err(_) if row.copy.is_some() => {}
                    Err(why) => {
                        row.places.retain(|place| *place != file);
                        this.stands(place, How::Failed(why), cx);
                    }
                }
            }));
        }));
    }

    /// Returns where the work of the other scenes is, or may still come.
    fn places_of_others(&self, place: usize) -> Vec<PathBuf> {
        let rows = self.rows.iter().enumerate();
        let others = rows.filter(|(other, _)| *other != place);
        others.flat_map(|(_, row)| row.places.clone()).collect()
    }

    /// Says why the button of this row is off. A second click on the one in use brings the dialog of the system to the
    /// front, which can be behind this window.
    fn waits_for(&self, place: usize) -> Option<Text> {
        let other = self.chooses.filter(|own| *own != place);
        other.map(|_| Text::new("unsaved.chooses"))
    }

    fn stands(&mut self, place: usize, how: How, cx: &mut Context<Self>) {
        if let Some(row) = self.rows.get_mut(place) {
            row.how = how;
        }
        cx.notify();
    }

    fn row(&self, place: usize, row: &Row, cx: &Context<Self>) -> impl IntoElement + use<> {
        let scene = row.work.of().scene();
        let says = match (&row.how, &row.copy) {
            (How::Waits, Some(copy)) => copy.words(),
            (How::Waits, None) => Text::new("scenes.not_saved").into(),
            (How::IsSaving, _) => Text::new("unsaved.is_saving").into(),
            (How::Failed(why), _) => why.clone(),
        };
        let about = About {
            scene,
            folder: folder_of(scene).into(),
            how: &row.how,
            has_copy: row.copy.is_some(),
            is_gone: false,
            says: Some(says),
        };
        let save = row.copy.is_none().then(|| {
            let save = button("save-copy", Text::new("unsaved.copy.save"))
                .track_focus(&row.save)
                .off_because(self.waits_for(place))
                .on_click(cx.listener(move |this, _, window, cx| this.save(place, window, cx)));
            at_start(save, cx).mt_1()
        });
        draw(place, about, save, cx)
    }

    /// Says what becomes of the scenes without a copy.
    fn later(&self) -> Option<Text> {
        let mut open = self.rows.iter().filter(|row| row.copy.is_none());
        Some(if self.not_kept.is_none() && self.has_work() {
            Text::new("trust.ended.work_not_known")
        } else if self.has_work() && self.can_be_lost() {
            Text::new("trust.ended.work_not_kept")
        } else if open.next().is_some_and(|row| row.work.goes_along()) {
            Text::new("trust.ended.work_kept")
        } else if self.has_work() {
            Text::new("trust.ended.work_stays_here")
        } else {
            return None;
        })
    }
}

impl Render for Left {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.rows.is_empty() {
            let unknown = (!self.is_known()).then(|| Text::new("trust.ended.nothing_known"));
            let unknown = unknown.map(|words| text("later", words));
            return v_flex().children(unknown).into_any_element();
        }
        let shows = self.shows.take();
        let rows = self.rows.iter().enumerate();
        let rows: Vec<_> = rows
            .map(|(place, row)| {
                let row = div().child(self.row(place, row, cx));
                let scroll = self.scroll.clone();
                row.when(shows == Some(place), |row| {
                    row.on_prepaint(move |at, window, cx| reading::shows(at, &scroll, window, cx))
                })
            })
            .collect();
        let news = self.news();
        v_flex()
            .w_full()
            .gap_3()
            .child(text("your-work", Text::new("trust.ended.your_work")).font_semibold())
            .children(self.later().map(|words| text("later", words)))
            // It is there without words too, so that a screen reader hears them when they come.
            .child(
                LiveRegion::new("news", news.map_or_default(SharedString::from))
                    .assertive()
                    .when(news.is_none(), Styled::absolute),
            )
            .child(list(rows, cx))
            .into_any_element()
    }
}
