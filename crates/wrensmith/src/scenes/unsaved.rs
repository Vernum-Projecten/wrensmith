// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The question before unsaved work goes: with a tab, with a project, with the whole app, or with a restart for a new
//! version.
//!
//! Nothing closes before every scene in the question is saved, or the person gave up its work. Work that a scene kept
//! from an earlier time is no part of it, and stays for the next time.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::button::ButtonVariants;
use gpui_kit::component::dialog::{DialogFooter, DialogId};
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme, Sizable, StyledExt, WindowExt, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyWindowHandle, App, AppContext, AsyncWindowContext, Context, Entity, FocusHandle,
    FutureExt as _, Global, InteractiveElement, IntoElement, ParentElement, Render, SharedString,
    Styled, Subscription, Task, WeakEntity, Window, div,
};
use wrensmith_desk::{DeskError, UnsavedScene};
use wrensmith_link::message::{PathInProject, Refusal, SceneFile};
use wrensmith_project::Foreign;

use super::gone;
use super::name;
use super::open::{Deciding, NotSaved, OpenScenes, Opened, send_typed, until_done};
use crate::engine::when_all_went;
use crate::language::Text;
use crate::layouts::give_back;
use crate::pieces::{WithTip, button, mark, muted, text};
use crate::process;
use crate::project::Project;
use crate::projects;
use crate::theme::{TextSizes, scaled};

/// How long the work may take to go.
const GOES: Duration = Duration::from_secs(5);

/// How long the last edits have to come into their scenes before the question. The answer about the work does not wait
/// for a slow disk, and this does.
const COMES: Duration = Duration::from_secs(2);

/// What happens when nothing unsaved is left.
type Then = Box<dyn FnOnce(&mut Window, &mut App)>;

/// What closes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Closes {
    Tab(PathInProject),
    Project,
    App,
    /// The app, which then starts again with a new version.
    Restart,
}

impl Closes {
    const fn title(&self) -> Text {
        match self {
            Self::Tab(_) | Self::Project => Text::new("unsaved.title"),
            Self::App => Text::new("unsaved.title_quit"),
            Self::Restart => Text::new("unsaved.title_restart"),
        }
    }

    const fn save(&self) -> Text {
        match self {
            Self::Tab(_) | Self::Project => Text::new("unsaved.save"),
            Self::App => Text::new("unsaved.save_quit"),
            Self::Restart => Text::new("unsaved.save_restart"),
        }
    }

    const fn without(&self) -> Text {
        match self {
            Self::Tab(_) | Self::Project => Text::new("unsaved.without"),
            Self::App => Text::new("unsaved.without_quit"),
            Self::Restart => Text::new("unsaved.without_restart"),
        }
    }

    /// Whether the question is about this scene.
    fn has(&self, scene: &PathInProject) -> bool {
        match self {
            Self::Tab(own) => own == scene,
            _ => true,
        }
    }
}

/// One project in the question. Agents wait as long as this is there.
struct Asked {
    project: Entity<Project>,
    scenes: Entity<OpenScenes>,
    deciding: Deciding,
    /// How many edits no scene took before this question.
    refused: usize,
}

/// One scene with work that no file has.
struct Row {
    /// The place of its project in the question.
    of: usize,
    /// The work that the person sees in the question.
    seen: UnsavedScene,
    how: How,
}

enum How {
    Waits,
    IsSaving,
    /// A whole sentence says why.
    Failed(SharedString),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Stage {
    /// The person decides.
    Asks,
    Saves,
    /// The work goes, and there is no way back.
    Goes,
}

/// The window with the question. There is one at a time, also when a person asks twice for the end.
struct Open(AnyWindowHandle);

impl Global for Open {}

/// Calls `then` at once when nothing in this project is unsaved. Else it asks first, and never calls it when the
/// person stays.
pub(crate) fn ask(
    project: &Entity<Project>,
    closes: Closes,
    window: &mut Window,
    cx: &mut App,
    then: impl FnOnce(&mut Window, &mut App) + 'static,
) {
    open(vec![project.clone()], closes, window, cx, Box::new(then));
}

/// Ends the app, after the question when any project has unsaved work.
pub(crate) fn quit(cx: &mut App) {
    // The window that asks for it is busy until then.
    cx.defer(|cx| end(Closes::App, process::quit, cx));
}

/// Starts the app again with the new version, after the same question.
pub(crate) fn restart(cx: &mut App) {
    cx.defer(|cx| end(Closes::Restart, process::restart, cx));
}

fn end(closes: Closes, go: fn(&mut App), cx: &mut App) {
    let mut open_ones = projects::the(cx).read(cx).all_open();
    open_ones.retain(|(project, _)| can_have_work(project, &closes, cx));
    let front = cx.active_window();
    let has = |window: &AnyWindowHandle| open_ones.iter().any(|(_, its)| its == window);
    let first = open_ones.first().map(|(_, window)| *window);
    let Some(window) = front.filter(has).or(first) else {
        go(cx);
        return;
    };
    let all = open_ones.into_iter().map(|(project, _)| project).collect();
    let asked = window.update(cx, |_, window, cx| {
        window.activate_window();
        open(all, closes, window, cx, Box::new(move |_, cx| go(cx)));
    });
    if asked.is_err() {
        // The person can ask once more, and no work is lost meanwhile.
        tracing::warn!("the app did not end, because its question found no window");
    }
}

fn scenes_of(project: &Entity<Project>, cx: &App) -> Entity<OpenScenes> {
    project.read(cx).engine().read(cx).scenes().clone()
}

/// Whether a scene is open that can have work. Only the desk knows of an edit that is still on its way.
fn can_have_work(project: &Entity<Project>, closes: &Closes, cx: &App) -> bool {
    let scenes = scenes_of(project, cx).read(cx);
    scenes.all_open().any(|(scene, _)| closes.has(scene))
}

fn open(
    projects: Vec<Entity<Project>>,
    closes: Closes,
    window: &mut Window,
    cx: &mut App,
    then: Then,
) {
    let (mut waits, mut no_value) = (Vec::new(), Vec::new());
    let own = window.window_handle();
    let all_open = projects::the(cx).read(cx).all_open().into_iter();
    let here = all_open.into_iter().find(|(_, window)| *window == own);
    let here = here.map(|(project, _)| project);
    let with_work = projects.into_iter().filter_map(|project| {
        if !can_have_work(&project, &closes, cx) {
            return None;
        }
        let scenes = scenes_of(&project, cx);
        // A field in this window can say something, and gives the focus back.
        let is_here = here.as_ref() == Some(&project);
        let refused = scenes.update(cx, |scenes, _| {
            drop(scenes.take_not_taken());
            scenes.refused_edits()
        });
        let sent = send_typed(&scenes, is_here.then_some(&mut *window), cx);
        waits.extend(sent.wait);
        no_value.extend(sent.no_value);
        // What the person did right behind a click belongs to their work too.
        let engine = project.read(cx).engine().clone();
        waits.extend(until_done(vec![when_all_went(&engine, cx)], cx));
        let deciding = scenes.read(cx).deciding()?;
        Some(Asked {
            project,
            scenes,
            deciding,
            refused,
        })
    });
    let asked: Vec<_> = with_work.collect();
    if asked.is_empty() {
        then(window, cx);
        return;
    }
    let other = cx.try_global::<Open>().map(|Open(window)| *window);
    if let Some(other) = other.filter(|other| cx.windows().contains(other)) {
        // Fails for the window that is busy now, and that one is in front already.
        drop(other.update(cx, |_, window, _| window.activate_window()));
        let_go(asked, cx);
        return;
    }
    cx.set_global(Open(window.window_handle()));
    let question = cx.new(|cx| {
        cx.on_release(|this: &mut Question, cx| {
            let_go(std::mem::take(&mut this.asked), cx);
        })
        .detach();
        Question {
            closes,
            asked,
            rows: Vec::new(),
            no_value,
            not_taken: Vec::new(),
            is_on_its_way: false,
            stage: Stage::Asks,
            news: None,
            then: Some(then),
            save: cx.focus_handle(),
            dialog: None,
            work: None,
        }
    });
    window
        .spawn(cx, async move |cx| {
            let is_on_its_way = !finish_edits(&question.downgrade(), waits, cx).await;
            let rows = look(&question.downgrade(), cx).await;
            // Fails when the window closed in the meantime.
            drop(cx.update(|window, cx| {
                question.update(cx, |question, cx| {
                    question.note_refusals(cx);
                    question.rows = rows;
                    question.is_on_its_way = is_on_its_way;
                });
                show(&question, window, cx);
            }));
        })
        .detach();
}

/// Lets the agents go on. The last one of a desk waits for the disk, so this happens in the background.
fn let_go(asked: Vec<Asked>, cx: &App) {
    let deciding: Vec<_> = asked.into_iter().map(|asked| asked.deciding).collect();
    cx.background_executor()
        .spawn(async move { drop(deciding) })
        .detach();
}

/// Waits until the last edits are in their scenes, and before that for `first`. Returns whether they came in time.
async fn finish_edits(
    question: &WeakEntity<Question>,
    first: Vec<Task<()>>,
    cx: &AsyncWindowContext,
) -> bool {
    let clock = cx.background_executor().clone();
    let done = async {
        // Such as the file of a colour, which the desk knows nothing of.
        for one in first {
            one.await;
        }
        let all = question.read_with(cx, |this, _| {
            let all = this.asked.iter().map(|asked| asked.deciding.finish_edits());
            all.collect::<Vec<_>>()
        });
        let all = all.unwrap_or_default();
        for one in all {
            // A desk that is closed has none any more.
            drop(one.answer().await);
        }
    };
    let is_done = done.with_timeout(COMES, &clock).await.is_ok();
    if !is_done {
        tracing::warn!("the last edits did not come into their scenes in time");
    }
    is_done
}

/// Asks the desks what is unsaved now.
async fn look(question: &WeakEntity<Question>, cx: &mut AsyncWindowContext) -> Vec<Row> {
    let asks = question.read_with(cx, |this, _| {
        let asks = this.asked.iter().map(|asked| asked.deciding.unsaved());
        (this.closes.clone(), asks.collect::<Vec<_>>())
    });
    let Ok((closes, asks)) = asks else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    for (of, unsaved) in asks.into_iter().enumerate() {
        // A desk that is closed has nothing unsaved any more.
        let unsaved = unsaved.answer().await.unwrap_or_default();
        let unsaved = unsaved.into_iter().filter(|seen| closes.has(seen.scene()));
        rows.extend(unsaved.map(|seen| Row {
            of,
            seen,
            how: How::Waits,
        }));
    }
    rows
}

fn show(question: &Entity<Question>, window: &mut Window, cx: &mut App) {
    let asked = question.read(cx);
    let has_words = !asked.no_value.is_empty() || !asked.not_taken.is_empty();
    if asked.rows.is_empty() && !has_words && !asked.is_on_its_way {
        is_over(cx);
        question.update(cx, |question, cx| question.go(window, cx));
        return;
    }
    let buttons = cx.new(|cx| Buttons {
        _changes: cx.observe(question, |_, _, cx| cx.notify()),
        question: question.clone(),
    });
    let before = window.focused(cx);
    let (shown, is_new) = (question.clone(), Cell::new(true));
    let gives_back = Rc::new(give_back(before));
    let dialog = window.open_dialog(cx, move |dialog, window, cx| {
        let question = &shown;
        if is_new.replace(false) {
            question.read(cx).save.clone().focus(window, cx);
        }
        let (stays, gives_back) = (question.clone(), Rc::clone(&gives_back));
        dialog
            .title(SharedString::from(question.read(cx).closes.title()))
            .width(scaled(560., cx))
            .overlay_closable(false)
            .child(question.clone())
            .footer(buttons.clone())
            // The buttons say what they do. Enter elsewhere in the dialog does nothing.
            .on_ok(|_, _, _| false)
            .on_cancel(move |_, _, cx| stays.read(cx).stage != Stage::Goes)
            .on_close(move |event, window, cx| {
                is_over(cx);
                gives_back(event, window, cx);
            })
    });
    question.update(cx, |question, _| question.dialog = Some(dialog));
}

fn is_over(cx: &mut App) {
    if cx.has_global::<Open>() {
        cx.remove_global::<Open>();
    }
}

struct Question {
    closes: Closes,
    asked: Vec<Asked>,
    rows: Vec<Row>,
    /// What stands in a field and cannot be saved.
    no_value: Vec<SharedString>,
    /// Edits that came too late to save, because the scene refused them.
    not_taken: Vec<SharedString>,
    /// An edit has not reached its scene, because the 3D view or a disk is busy.
    is_on_its_way: bool,
    stage: Stage,
    /// What a person has to know about the last try.
    news: Option<Text>,
    then: Option<Then>,
    save: FocusHandle,
    dialog: Option<DialogId>,
    /// Dropping it takes back what did not begin yet.
    work: Option<Task<()>>,
}

impl Question {
    fn save_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        (self.stage, self.news) = (Stage::Saves, None);
        cx.notify();
        if !self.is_on_its_way {
            self.save_rows(window, cx);
            return;
        }
        self.work = Some(cx.spawn_in(window, async move |this, cx| {
            if !finish_edits(&this, Vec::new(), cx).await {
                drop(this.update_in(cx, |this, window, cx| {
                    this.asks_again(Text::new("unsaved.still_busy"), window, cx);
                }));
                return;
            }
            let rows = look(&this, cx).await;
            drop(this.update_in(cx, |this, window, cx| {
                (this.is_on_its_way, this.rows) = (false, rows);
                if this.note_refusals(cx) {
                    this.asks_again(Text::new("unsaved.not_taken"), window, cx);
                } else {
                    this.save_rows(window, cx);
                }
            }));
        }));
    }

    /// Notes the edits that no scene took since the last look. Returns whether there is one.
    fn note_refusals(&mut self, cx: &mut Context<Self>) -> bool {
        let before = self.not_taken.len();
        for asked in &mut self.asked {
            let refused = asked.deciding.refused_edits();
            if refused == asked.refused {
                continue;
            }
            asked.refused = refused;
            let sentences = asked.scenes.update(cx, |it, _| it.take_not_taken());
            if sentences.is_empty() {
                self.not_taken
                    .push(Text::new("unsaved.change_not_taken").into());
            }
            self.not_taken.extend(sentences);
        }
        self.not_taken.len() > before
    }

    fn save_rows(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut on_their_way = Vec::new();
        for row in &mut self.rows {
            let Some(asked) = self.asked.get(row.of) else {
                continue;
            };
            row.how = How::IsSaving;
            let scene = row.seen.scene().clone();
            let saved = asked
                .scenes
                .update(cx, |scenes, cx| scenes.save(&scene, cx));
            on_their_way.push((row.of, scene, saved));
        }
        cx.notify();
        self.work = Some(cx.spawn_in(window, async move |this, cx| {
            let mut has_failed = false;
            for (of, scene, saved) in on_their_way {
                let saved = saved.await;
                has_failed |= saved.is_err();
                drop(this.update(cx, |this, cx| {
                    this.is_saved(of, &scene, saved.err().as_ref());
                    cx.notify();
                }));
            }
            if has_failed {
                drop(this.update_in(cx, |this, window, cx| {
                    this.asks_again(Text::new("unsaved.not_all"), window, cx);
                }));
                return;
            }
            let rows = look(&this, cx).await;
            drop(this.update_in(cx, |this, window, cx| this.look_again(rows, window, cx)));
        }));
    }

    fn is_saved(&mut self, of: usize, scene: &PathInProject, why_not: Option<&NotSaved>) {
        let is_it = |row: &Row| row.of == of && row.seen.scene() == scene;
        match why_not {
            None => self.rows.retain(|row| !is_it(row)),
            Some(why) => {
                if let Some(row) = self.rows.iter_mut().find(|row| is_it(row)) {
                    row.how = How::Failed(reason(why));
                }
            }
        }
    }

    /// Gives up the work in the question, and no other.
    fn give_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        (self.stage, self.news) = (Stage::Goes, None);
        cx.notify();
        self.work = Some(cx.spawn_in(window, async move |this, cx| {
            let now = look(&this, cx).await;
            let going = this.update_in(cx, |this, window, cx| {
                let is_known = |row: &Row| this.rows.iter().any(|it| it.seen == row.seen);
                if !now.iter().all(is_known) {
                    this.look_again(now, window, cx);
                    return None;
                }
                let going = now.into_iter().filter_map(|row| {
                    let asked = this.asked.get(row.of)?;
                    Some(asked.deciding.throw_away(row.seen))
                });
                Some(going.collect::<Vec<_>>())
            });
            // It is empty when nothing is unsaved any more, and then the question ends below too.
            let Ok(Some(going)) = going else {
                return;
            };
            let clock = cx.background_executor().clone();
            let all_gone = async {
                for gone in going {
                    if let Err(error) = gone.answer().await {
                        tracing::warn!(%error, "a scene did not close");
                    }
                }
                look(&this, cx).await
            };
            // A disk that gives no answer holds nobody here. The work then comes back at the next start.
            let rows = all_gone
                .with_timeout(GOES, &clock)
                .await
                .unwrap_or_default();
            drop(this.update_in(cx, |this, window, cx| this.look_again(rows, window, cx)));
        }));
    }

    /// Goes on when nothing is unsaved any more. Else newer work came, and the person decides about that too.
    fn look_again(&mut self, rows: Vec<Row>, window: &mut Window, cx: &mut Context<Self>) {
        self.rows = rows;
        if self.rows.is_empty() {
            if let Some(dialog) = self.dialog {
                window.close_dialog_by_id(dialog, cx);
            }
            is_over(cx);
            self.go(window, cx);
        } else {
            self.asks_again(Text::new("unsaved.newer"), window, cx);
        }
    }

    fn asks_again(&mut self, news: Text, window: &mut Window, cx: &mut Context<Self>) {
        (self.stage, self.news) = (Stage::Asks, Some(news));
        self.save.focus(window, cx);
        cx.notify();
    }

    fn go(&mut self, window: &Window, cx: &mut Context<Self>) {
        if let Some(then) = self.then.take() {
            window.defer(cx, then);
        }
    }

    fn row(&self, place: usize, row: &Row, cx: &App) -> impl IntoElement + use<> {
        let path = row.seen.scene().as_str();
        let folder = path.rsplit_once('/').map_or("", |(folder, _)| folder);
        let folder = Foreign::<String>::from(folder).to_string();
        let project = self.asked.get(row.of).filter(|_| self.asked.len() > 1);
        let more = match project {
            Some(asked) => {
                let project = asked.project.read(cx).name();
                Text::new("unsaved.in_project").with(&[("project", &project), ("folder", &folder)])
            }
            None => folder.into(),
        };
        let scenes = self.asked.get(row.of).map(|asked| asked.scenes.read(cx));
        let state = scenes.and_then(|scenes| scenes.get(row.seen.scene()));
        let is_gone = matches!(state, Some(Opened::IsOpen(state)) if state.file == SceneFile::Gone);
        let theme = cx.theme();
        let sign = match &row.how {
            How::Waits if is_gone => mark(IconName::TriangleAlert)
                .text_color(theme.warning)
                .into_any_element(),
            How::Waits => mark(IconName::Clapperboard)
                .text_color(theme.muted_foreground)
                .into_any_element(),
            How::IsSaving => div()
                .flex_shrink_0()
                .child(Spinner::new().small())
                .into_any_element(),
            How::Failed(_) => mark(IconName::CircleX)
                .text_color(theme.danger)
                .into_any_element(),
        };
        let says = match &row.how {
            How::Waits => None,
            How::IsSaving => Some(SharedString::from(Text::new("unsaved.is_saving"))),
            How::Failed(why) => Some(why.clone()),
        };
        h_flex()
            .id(("unsaved", place))
            .test_support()
            .flex_row_dir(cx)
            .w_full()
            .items_start()
            .gap_3()
            .p_3()
            .when(place > 0, |this| {
                this.border_t_1().border_color(theme.border)
            })
            .child(sign)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(text("name", name(row.seen.scene())).font_semibold())
                    .child(muted("folder", more, cx).text_small())
                    .children(is_gone.then(|| text("gone", Text::new("unsaved.gone")).text_small()))
                    .children(says.map(|says| text("says", says).text_small())),
            )
    }
}

fn reason(why: &NotSaved) -> SharedString {
    match why {
        NotSaved::Said(DeskError::Refused(Refusal::FileChanged)) => {
            Text::new("unsaved.changed_outside").into()
        }
        why => gone::reason(why),
    }
}

impl Render for Question {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = self.rows.iter().enumerate();
        let rows: Vec<_> = rows.map(|(place, one)| self.row(place, one, cx)).collect();
        let list = v_flex()
            .id("unsaved-list")
            .w_full()
            .max_h(scaled(260., cx))
            .overflow_y_scrollbar()
            .border_1()
            .border_color(cx.theme().border)
            .rounded(cx.theme().radius)
            .children(rows);
        let plays = |asked: &Asked| asked.project.read(cx).is_playing();
        let ends_game = !matches!(self.closes, Closes::Tab(_)) && self.asked.iter().any(plays);
        let news = self.news.map_or_default(SharedString::from);
        let sentences = self.no_value.iter().chain(&self.not_taken);
        v_flex()
            .id("unsaved-question")
            .test_support()
            .text_normal()
            .w_full()
            .gap_3()
            // It stays without words too, so that a screen reader hears them when they come.
            .child(
                LiveRegion::new("news", news)
                    .assertive()
                    .when(self.news.is_none(), Styled::absolute),
            )
            .children((!self.rows.is_empty()).then_some(list))
            .children(
                self.is_on_its_way
                    .then(|| text("on-its-way", Text::new("unsaved.on_its_way"))),
            )
            .children(sentences.enumerate().map(|(place, words)| {
                h_flex()
                    .id(("no-value", place))
                    .test_support()
                    .flex_row_dir(cx)
                    .items_start()
                    .gap_2()
                    .child(mark(IconName::TriangleAlert).text_color(cx.theme().warning))
                    .child(text("words", words.clone()).flex_1().min_w_0())
            }))
            .children(ends_game.then(|| text("game", Text::new("unsaved.ends_game"))))
    }
}

/// The buttons below the list. Only Cancel works while the scenes are being saved.
struct Buttons {
    question: Entity<Question>,
    _changes: Subscription,
}

impl Render for Buttons {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let question = self.question.read(cx);
        let off = match question.stage {
            Stage::Asks => None,
            Stage::Saves => Some(Text::new("unsaved.wait")),
            Stage::Goes => Some(Text::new("unsaved.goes")),
        };
        let no_way_back = off.filter(|_| question.stage == Stage::Goes);
        let (closes, save) = (question.closes.clone(), question.save.clone());
        let on = |act: fn(&mut Question, &mut Window, &mut Context<Question>)| {
            let question = self.question.clone();
            move |_: &gpui_kit::ClickEvent, window: &mut Window, cx: &mut App| {
                question.update(cx, |question, cx| act(question, window, cx));
            }
        };
        DialogFooter::new()
            .flex_row_dir(cx)
            .flex_wrap()
            .child(
                button("close-without-saving", closes.without())
                    .danger()
                    .outline()
                    .off_because(off)
                    .on_click(on(Question::give_up)),
            )
            .child(div().flex_1())
            .child(
                button("stay", Text::new("unsaved.cancel"))
                    .off_because(no_way_back)
                    .on_click(|_, window, cx| {
                        window.dispatch_action(Box::new(gpui_kit::base::actions::Cancel), cx);
                    }),
            )
            .child(
                button("save-and-close", closes.save())
                    .primary()
                    .track_focus(&save)
                    .off_because(off)
                    .on_click(on(Question::save_all)),
            )
    }
}
