// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The button at the start of the status bar, and the list that opens from it.

use std::rc::Rc;
use std::time::{Duration, SystemTime};

use gpui_kit::assets::IconName;
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::button::Button;
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::popover::Popover;
use gpui_kit::component::progress::Progress;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme, Icon, Sizable, StyledExt, h_flex, v_flex};
use gpui_kit::{
    Anchor, AnyElement, App, Context, Div, Entity, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Pixels, Render, ScrollHandle, SharedString, Styled, Subscription,
    Task, WeakEntity, Window, div, rems,
};

use super::{End, Finished, Job, Says, Way, Work, the, words};
use crate::bars::{self, Spot};
use crate::language::Text;
use crate::moments;
use crate::pieces::{
    BESIDE, Flat, WithIcon, WithTip, bar_button, beside_words, button, button_with_icon, heading,
    muted, text, when_focus_goes,
};
use crate::projects;
use crate::theme::{TextSizes, bottom_bar_height, scaled};
use crate::window::reading;

/// How often the open list counts the time again.
const EVERY: Duration = Duration::from_secs(1);

/// The width of the list, in root sizes. In a narrow window it is as wide as there is room for.
const WIDTH: f32 = 31.;

/// What stays free beside and above the list, in root sizes.
const FREE: f32 = 1.;

/// In a window narrower than this, in root sizes, how far a build is needs the room of "1 running".
const NARROW: f32 = 32.;

pub(super) struct InTheBar {
    work: Entity<Work>,
    is_open: bool,
    scroll: ScrollHandle,
    /// Counts the time while the list is open.
    clock: Option<Task<()>>,
    /// The last thing that began or ended while this window was in front. A screen reader says it.
    says: SharedString,
    heard: u64,
    /// Closes the open list when the focus leaves it.
    leaves: Option<(FocusHandle, Subscription)>,
    _changes: Subscription,
}

pub(crate) fn add(cx: &mut App) {
    bars::add(
        Spot::Work,
        |window, cx: &mut Context<InTheBar>| {
            let work = the(cx);
            let heard = work.read(cx).news().0;
            let button = (window.window_handle(), cx.weak_entity());
            work.update(cx, |work, _| {
                // The other ones are of windows that closed.
                work.buttons.retain(|(_, button)| button.is_upgradable());
                work.buttons.push(button);
            });
            InTheBar {
                _changes: cx.observe_in(&work, window, |this, work, window, cx| {
                    this.hears(&work, window, cx);
                }),
                work,
                is_open: false,
                scroll: ScrollHandle::new(),
                clock: None,
                says: SharedString::default(),
                heard,
                leaves: None,
            }
        },
        cx,
    );
}

/// Opens the list in the main window in front, or in the newest one when another window is there.
pub(super) fn show(cx: &mut App) {
    // A menu acts while the window in front is busy.
    cx.defer(|cx| {
        let front = cx.active_window();
        let found = the(cx).update(cx, |work, _| {
            let mut buttons = work.buttons.iter();
            let in_front = buttons.find(|(window, _)| Some(*window) == front);
            in_front.or(work.buttons.last()).cloned()
        });
        let Some((window, button)) = found else {
            return;
        };
        // Fails when the window closes at this moment.
        drop(window.update(cx, |_, window, cx| {
            window.activate_window();
            button.update(cx, |this, cx| this.turn(true, cx))
        }));
    });
}

impl InTheBar {
    fn hears(&mut self, work: &Entity<Work>, window: &mut Window, cx: &mut Context<Self>) {
        let (number, news) = work.read(cx).news();
        if number != self.heard {
            self.heard = number;
            // Every window has this button, and one of them is enough.
            let news = news.filter(|_| window.is_window_active()).cloned();
            let own = projects::of_window(window, cx).map(|project| project.entity_id());
            if let Some(news) = news.filter(|news| news.project.is_none() || news.project != own) {
                self.says = news.words();
            }
        }
        if self.is_open {
            work.update(cx, Work::seen);
        }
        cx.notify();
    }

    fn follow_focus(&mut self, content: FocusHandle, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .leaves
            .as_ref()
            .is_none_or(|(known, _)| *known != content)
        {
            let leaves = when_focus_goes(&content, window, cx, |this, cx| this.turn(false, cx));
            self.leaves = Some((content, leaves));
        }
    }

    fn turn(&mut self, is_open: bool, cx: &mut Context<Self>) {
        self.is_open = is_open;
        self.clock = is_open.then(|| {
            cx.spawn(async |this, cx| {
                loop {
                    cx.background_executor().timer(EVERY).await;
                    if this.update(cx, |_, cx| cx.notify()).is_err() {
                        return;
                    }
                }
            })
        });
        if is_open {
            self.work.update(cx, Work::seen);
        }
        cx.notify();
    }

    fn button(&self, window: &Window, cx: &App) -> Button {
        let title = Text::new("work.title");
        let open = bar_button("work", cx);
        let (sign, says) = match self.work.read(cx).says() {
            Says::Nothing => {
                return open
                    .only_icon_at_bottom(IconName::ListChecks)
                    .accessibility_label(title)
                    .with_tip(title);
            }
            Says::Running(count) => (
                spinner(cx).into_any_element(),
                Text::new("work.running").count(number(count), &[]),
            ),
            Says::Failed(count) => (
                beside_words(IconName::TriangleAlert)
                    .text_color(cx.theme().warning)
                    .into_any_element(),
                Text::new("work.failed").count(number(count), &[]),
            ),
        };
        let name = Text::new("work.button").with(&[("says", &says)]);
        let is_narrow = window.viewport_size().width < rems(NARROW).to_pixels(window.rem_size());
        let is_short = is_narrow && matches!(self.work.read(cx).says(), Says::Running(_));
        open.accessibility_label(name)
            .with_tip(title)
            .flex_shrink_0()
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .gap_1()
                    .child(sign)
                    .children((!is_short).then_some(says)),
            )
    }
}

impl Render for InTheBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.weak_entity();
        let turns = this.clone();
        let list = Popover::new("work-list")
            .anchor(Anchor::BottomLeft)
            .p_0()
            .w(width(window))
            .open(self.is_open)
            .on_open_change(move |is_open, _, cx| {
                // Fails when the window closes.
                drop(turns.update(cx, |this, cx| this.turn(*is_open, cx)));
            })
            .trigger(self.button(window, cx))
            .content(move |popover, window, cx| match this.upgrade() {
                Some(this) => {
                    let content = popover.focus_handle(cx);
                    this.update(cx, |this, cx| this.follow_focus(content, window, cx));
                    list(&this, window, cx)
                }
                None => div().into_any_element(),
            });
        h_flex().flex_shrink_0().child(list).child(
            LiveRegion::new("work-news", self.says.clone())
                .absolute()
                .size_0()
                .overflow_hidden(),
        )
    }
}

fn number(count: usize) -> u64 {
    u64::try_from(count).unwrap_or(u64::MAX)
}

fn width(window: &Window) -> Pixels {
    let rem = window.rem_size();
    rems(WIDTH)
        .to_pixels(rem)
        .min(window.viewport_size().width - rems(2. * FREE).to_pixels(rem))
}

fn height(window: &Window, cx: &App) -> Pixels {
    let free = rems(2. * FREE).to_pixels(window.rem_size());
    window.viewport_size().height - bottom_bar_height(cx) - free
}

fn list(this: &Entity<InTheBar>, window: &Window, cx: &App) -> AnyElement {
    let bar = this.read(cx);
    let work = bar.work.read(cx);
    let running: Vec<_> = work
        .running()
        .enumerate()
        .map(|(place, job)| going_on(place, job.read(cx), cx))
        .collect();
    let finished: Vec<_> = work
        .finished()
        .enumerate()
        .map(|(place, one)| earlier(place, one, this, cx))
        .collect();
    let can_clear = !finished.is_empty();
    let is_empty = running.is_empty() && !can_clear;
    let mut rows = Vec::new();
    if is_empty {
        rows.push(nothing(cx));
    }
    for (id, title, part) in [
        ("work-now", Text::new("work.now"), running),
        ("work-earlier", Text::new("work.earlier"), finished),
    ] {
        if !part.is_empty() {
            let label = div().px_4().pt_2().child(muted(id, title, cx));
            let has_line = !rows.is_empty();
            rows.push(with_line(label, has_line, cx).into_any_element());
            rows.extend(part);
        }
    }
    let scroll = bar.scroll.clone();
    reading::scrolls_with_keys(v_flex(), &scroll)
        .id("background-work")
        .test_support()
        .w_full()
        .max_h(height(window, cx))
        .text_normal()
        .child(top(this, bar, can_clear, cx))
        .child(reading::text("work-rows", &scroll, rows))
        .into_any_element()
}

/// The heading, which stays while the rows scroll.
fn top(this: &Entity<InTheBar>, bar: &InTheBar, can_clear: bool, cx: &App) -> impl IntoElement {
    let work = bar.work.downgrade();
    let clear = can_clear.then(|| {
        button("clear-work", Text::new("work.clear"))
            .small()
            .on_click(move |_, _, cx| {
                // Fails when the app ends.
                drop(work.update(cx, Work::clear));
            })
    });
    let closes = this.downgrade();
    let name = Text::new("work.close");
    let close = Button::new("close-work")
        .flat(cx)
        .only_icon(IconName::Close)
        .accessibility_label(name)
        .with_tip(name)
        .on_click(move |_, _, cx| shut(&closes, cx));
    h_flex()
        .flex_row_dir(cx)
        .flex_shrink_0()
        .px_4()
        .pt_3()
        .pb_1()
        .gap_2()
        .child(heading("work-title", Text::new("work.title")).flex_1())
        .children(clear)
        .child(close)
}

fn shut(this: &WeakEntity<InTheBar>, cx: &mut App) {
    // Fails when the window closes.
    drop(this.update(cx, |this, cx| this.turn(false, cx)));
}

fn nothing(cx: &App) -> AnyElement {
    v_flex()
        .w_full()
        .items_center()
        .px_4()
        .py_6()
        .gap_1()
        .text_center()
        .child(
            Icon::new(IconName::ListChecks)
                .size(rems(1.25))
                .text_color(cx.theme().muted_foreground),
        )
        .child(heading("nothing-runs", Text::new("work.nothing.title")))
        .child(muted("what-comes-here", Text::new("work.nothing.what"), cx))
        .into_any_element()
}

/// Only what runs has this sign, also in the button.
fn spinner(cx: &App) -> Div {
    let sign = Spinner::new().with_size(scaled(BESIDE, cx));
    div().flex_shrink_0().child(
        div()
            .id("work-turns")
            .test_support()
            .child(sign.color(cx.theme().warning)),
    )
}

/// Puts the parts of one row beside each other: a sign, the words, and at most one button.
fn row(
    id: (&'static str, u64),
    place: usize,
    sign: impl IntoElement,
    words: impl IntoElement,
    way: Option<Button>,
    cx: &App,
) -> AnyElement {
    let row = h_flex()
        .id(id)
        .test_support()
        .flex_row_dir(cx)
        .items_start()
        .flex_shrink_0()
        .px_4()
        .py_2()
        .gap_3()
        .child(div().flex_shrink_0().pt_1().child(sign))
        .child(words)
        .children(way.map(|way| div().flex_shrink_0().child(way)));
    with_line(row, place > 0, cx).into_any_element()
}

/// Draws a line above it, from one side of the list to the other.
fn with_line<E: Styled>(element: E, has_line: bool, cx: &App) -> E {
    // The text keeps free of the scroll bar, and the line does not.
    let element = element.mr_neg_3().pr_7();
    if has_line {
        element.border_t_1().border_color(cx.theme().border)
    } else {
        element
    }
}

fn going_on(place: usize, job: &Job, cx: &App) -> AnyElement {
    let number = job.number();
    let title = (job.begin().title)();
    let busy = cx
        .background_executor()
        .now()
        .saturating_duration_since(job.since());
    let what = words::going_on(job, busy);
    let bar = (!job.is_stopping()).then(|| {
        let progress = Progress::new(("work-bar", number))
            .xsmall()
            .accessibility_label(title.clone());
        match job.now().percent {
            Some(percent) => progress.value(percent),
            None => progress.loading(true),
        }
    });
    let can_stop = job.now().can_stop && !job.is_stopping();
    let stop = can_stop.then(|| {
        let act = Rc::clone(&job.begin().stop);
        let stop = Text::new("work.stop");
        button_with_icon(("stop-work", number), IconName::Square, stop, cx)
            .small()
            .described(title.clone())
            .on_click(move |_, _, cx| act(cx))
    });
    let words = v_flex()
        .flex_1()
        .min_w_0()
        .child(text("title", title).font_semibold())
        .child(muted("what", what, cx).text_small())
        .children(bar.map(|bar| div().w_full().pt_1().child(bar)));
    let id = ("work-row", number);
    row(id, place, spinner(cx), words, stop, cx)
}

fn earlier(place: usize, one: &Finished, this: &Entity<InTheBar>, cx: &App) -> AnyElement {
    let (icon, colour) = match &one.end {
        End::Done { .. } => (IconName::Check, cx.theme().success),
        End::Stopped => (IconName::Square, cx.theme().muted_foreground),
        End::Failed { .. } => (IconName::CircleX, cx.theme().danger),
    };
    let title = (one.title)();
    let way = match &one.end {
        End::Failed { way, .. } if (way.can_help)(cx) => Some(helps(one.number, way, &title, this)),
        _ => None,
    };
    let ago = moments::when_by_the_system(one.at, SystemTime::now(), cx).words;
    let words = v_flex()
        .flex_1()
        .min_w_0()
        .child(text("title", title).font_semibold())
        .child(muted("what", words::earlier(one, ago), cx).text_small());
    let sign = beside_words(icon).text_color(colour);
    let id = ("earlier-row", one.number);
    row(id, place, sign, words, way, cx)
}

/// Makes the button that helps after a failure. It leads somewhere else, so the list goes away.
fn helps(number: u64, way: &Way, title: &SharedString, this: &Entity<InTheBar>) -> Button {
    let (act, closes) = (Rc::clone(&way.act), this.downgrade());
    button(("work-way", number), way.name)
        .small()
        .described(title.clone())
        .on_click(move |_, _, cx| {
            shut(&closes, cx);
            act(cx);
        })
}
