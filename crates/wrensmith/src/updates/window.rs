// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The window about a new version. It lies over the window that a person works in.

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use gpui_kit::assets::IconName;
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::dialog::DialogId;
use gpui_kit::component::label::Label;
use gpui_kit::component::progress::Progress;
use gpui_kit::component::text::{MarkdownExtensions, TextView, TextViewStyle};
use gpui_kit::component::{ActiveTheme, Icon, Sizable, StyledExt, WindowExt, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, AnyWindowHandle, App, AppContext, Context, Div, Entity, FocusHandle, Hsla,
    ImageSource, InteractiveElement, IntoElement, ParentElement, Rems, Render, Role, ScrollHandle,
    SharedString, StatefulInteractiveElement, Styled, Subscription, Task, Window, div, rems,
};
use wrensmith_ui_open::{Address, is_page, open_address, open_page};
use wrensmith_update::{Fits, Keeper, Offer, Problem, State, Step};

use super::notes::{Note, Notes};
use super::{Updating, restart, the, words};
use crate::language::Text;
use crate::layouts::give_back;
use crate::pieces::{button, link, path, text, tip};
use crate::preferences;
use crate::project::Stage;
use crate::theme::{TextSizes, scaled};
use crate::window::single::{self, Single};
use crate::window::{keep_focus, reading};
use crate::{home, messages, projects, tools};

/// Every version with its files and its text.
const RELEASES: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases");
/// Says how to tell us about something dangerous.
const SECURITY: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/security/policy");

const MINUTE: Duration = Duration::from_mins(1);

/// The width with the changes of a version, and with one or two sentences.
const WIDE: f32 = 740.;
const NARROW: f32 = 600.;

/// In a window that is lower than this, the heading scrolls with the changes. Otherwise nobody could read
/// them with large text.
const LOW: Rems = Rems(25.);

/// The side of the mark at the start.
const MARK: Rems = Rems(2.5);

/// Shows the window over the one in front, or brings it to the front.
pub(super) fn show(cx: &mut App) {
    let updating = the(cx);
    if let Some((window, _)) = updating.read(cx).shown {
        let front = window.update(cx, |_, window, _| window.activate_window());
        if front.is_ok() {
            return;
        }
    }
    let Some(window) = place(cx) else {
        return;
    };
    let shown = window.update(cx, |_, window, cx| open_in(window, &updating, cx));
    if let Ok(dialog) = shown {
        updating.update(cx, |updating, cx| {
            updating.shown = Some((window, dialog));
            updating.note_seen(cx);
        });
    }
}

/// Returns the window that a person works in. The About window is too small for another one.
fn place(cx: &App) -> Option<AnyWindowHandle> {
    let mut open = cx.windows();
    open.retain(|window| !single::is(Single::About, window.window_id(), cx));
    // The one in front can be a window that closes at this moment.
    let front = cx.active_window().filter(|window| open.contains(window));
    front
        .or_else(|| home::window(cx))
        .or_else(|| open.first().copied())
}

fn open_in(window: &mut Window, updating: &Entity<Updating>, cx: &mut App) -> DialogId {
    let before = window.focused(cx);
    let view = cx.new(|cx| UpdateWindow::new(updating, window, cx));
    let back = std::rc::Rc::new(give_back(before));
    let (updating, safe) = (updating.clone(), view.read(cx).safe.clone());
    let dialog = window.open_dialog(cx, move |dialog, _, cx| {
        let is_wide = Shown::of(&Known::by(updating.read(cx))).is_wide();
        let (view, updating) = (view.clone(), updating.clone());
        let back = std::rc::Rc::clone(&back);
        dialog
            .p_0()
            .gap_0()
            .width(scaled(if is_wide { WIDE } else { NARROW }, cx))
            .content(move |content, _, _| {
                content
                    .min_h_0()
                    .overflow_hidden()
                    .p_0()
                    .child(view.clone())
            })
            // The buttons say what they do. Enter elsewhere in the window does nothing.
            .on_ok(|_, _, _| false)
            .on_close(move |event, window, cx| {
                back(event, window, cx);
                updating.update(cx, |updating, _| updating.shown = None);
            })
    });
    safe.focus(window, cx);
    dialog
}

/// Closes the window. GPUI Kit tells `on_close` only about a close that did not come from the app.
fn close(updating: &Entity<Updating>, window: &mut Window, cx: &mut App) {
    let shown = updating.update(cx, |updating, _| updating.shown.take());
    if let Some((_, dialog)) = shown {
        window.close_dialog_by_id(dialog, cx);
    }
}

/// What the app knows, as long as the window is drawn.
struct Known {
    state: State,
    keeper: Keeper,
    cannot_look: bool,
}

impl Known {
    fn by(updating: &Updating) -> Self {
        Self {
            state: updating.state().clone(),
            keeper: updating.keeper(),
            cannot_look: updating.cannot_look(),
        }
    }
}

/// What the window is about.
enum Shown<'a> {
    Checking,
    Newest(SystemTime),
    /// The file about versions has nothing for this system.
    NothingHere,
    /// A new version, with what a person can do below its changes.
    New(&'a Arc<Offer>, Foot<'a>),
    /// What went wrong, and the version that it is about.
    Failed(Step, Option<&'a Problem>, Option<&'a Offer>),
}

enum Foot<'a> {
    /// The app gets it and installs it.
    Install,
    /// A person downloads the new package.
    Download(&'a str),
    /// It is updated where it came from.
    Elsewhere,
    /// It runs from the disk image, where nothing can be replaced.
    Unmoved,
    TooOld {
        oldest: &'a str,
        present: &'a str,
    },
    Loading(wrensmith_update::Amount),
    Preparing,
    Ready,
}

impl<'a> Shown<'a> {
    fn of(known: &'a Known) -> Self {
        if known.cannot_look {
            return Self::Failed(Step::Check, None, None);
        }
        match &known.state {
            State::Newest { checked } => Self::Newest(*checked),
            State::Offered(offer) | State::Declined(offer) => {
                Self::New(offer, Foot::of(offer, known.keeper))
            }
            State::Downloading { offer, amount } => Self::New(offer, Foot::Loading(*amount)),
            State::Preparing(offer) => Self::New(offer, Foot::Preparing),
            State::Ready(offer) => Self::New(offer, Foot::Ready),
            // Nothing is wrong, and another try finds the same.
            State::Failed {
                step: Step::Check,
                problem,
                ..
            } if matches!(**problem, Problem::NothingFits(_)) => Self::NothingHere,
            State::Failed {
                step,
                problem,
                offer,
            } => Self::Failed(*step, Some(problem), offer.as_deref()),
            // A check begins in the moment in which somebody opens the window without an answer.
            _ => Self::Checking,
        }
    }

    const fn is_wide(&self) -> bool {
        matches!(self, Self::New(..))
    }
}

impl<'a> Foot<'a> {
    fn of(offer: &'a Offer, keeper: Keeper) -> Self {
        if let Fits::Needs { oldest, present } = &offer.fits {
            return Self::TooOld { oldest, present };
        }
        match (keeper, &offer.deb) {
            (Keeper::App, _) => Self::Install,
            (Keeper::Unmoved, _) => Self::Unmoved,
            (Keeper::DebPackage, Some(address)) => Self::Download(address),
            _ => Self::Elsewhere,
        }
    }
}

/// The mark, the two lines beside it, and the colour of the mark.
struct Heading {
    icon: IconName,
    title: SharedString,
    what: SharedString,
    colour: Hsla,
}

impl Heading {
    fn of(shown: &Shown<'_>, keeper: Keeper, cx: &App) -> Self {
        let good = cx.theme().success;
        match shown {
            Shown::Checking => Self {
                icon: IconName::ArrowDownToLine,
                title: Text::new("updates.checking.title").into(),
                what: Text::new("updates.checking.what").with(&[("version", words::VERSION)]),
                colour: good,
            },
            Shown::Newest(checked) => Self {
                icon: IconName::Check,
                title: Text::new("updates.newest.title").into(),
                what: words::newest(*checked, SystemTime::now()),
                colour: good,
            },
            Shown::New(offer, _) => {
                let version = offer.version.to_string();
                Self {
                    icon: IconName::ArrowDownToLine,
                    title: Text::new("updates.new.title").with(&[("version", &version)]),
                    what: words::about(offer, keeper != Keeper::Elsewhere),
                    colour: good,
                }
            }
            Shown::NothingHere => {
                let what = if preferences::current(cx).looks_for_updates() {
                    Text::new("updates.nothing_here.what_and_tells")
                } else {
                    Text::new("updates.nothing_here.what")
                };
                Self {
                    icon: IconName::Check,
                    title: Text::new("updates.nothing_here.title").into(),
                    what: what.with(&[("version", words::VERSION)]),
                    colour: good,
                }
            }
            Shown::Failed(step, ..) => Self {
                icon: IconName::TriangleAlert,
                title: if *step == Step::Check {
                    Text::new("updates.problem.check").into()
                } else {
                    Text::new("updates.problem.title").into()
                },
                what: Text::new("updates.problem.works_as_before").into(),
                colour: cx.theme().warning,
            },
        }
    }

    fn draw(self, cx: &App) -> Div {
        h_flex()
            .flex_row_dir(cx)
            .flex_shrink_0()
            .items_start()
            .gap_3()
            .p_5()
            .child(
                h_flex()
                    .flex_shrink_0()
                    .size(MARK)
                    .justify_center()
                    .rounded(cx.theme().radius_lg)
                    .bg(self.colour.opacity(0.2))
                    .child(Icon::new(self.icon).text_color(self.colour)),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(text("title", self.title).text_lg().font_semibold())
                    .child(text("what", self.what).text_color(cx.theme().muted_foreground)),
            )
            // The button that closes the window stands there.
            .child(div().flex_shrink_0().w_4())
    }
}

struct UpdateWindow {
    updating: Entity<Updating>,
    scroll: ScrollHandle,
    /// Holds the focus while no button does.
    focus: FocusHandle,
    /// The button that changes nothing has the focus first.
    safe: FocusHandle,
    /// What the new version changed, for the offer that it belongs to.
    notes: Option<(Arc<Offer>, Notes)>,
    /// Counts the time again that has passed since the check.
    _clock: Task<()>,
    _changes: [Subscription; 2],
}

impl UpdateWindow {
    fn new(updating: &Entity<Updating>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (focus, safe) = (cx.focus_handle(), cx.focus_handle());
        Self {
            _changes: [
                cx.observe(updating, |_, _, cx| cx.notify()),
                // A button goes away with its state.
                keep_focus(&focus, window, cx),
            ],
            updating: updating.clone(),
            notes: None,
            _clock: cx.spawn(async |this, cx| {
                loop {
                    cx.background_executor().timer(MINUTE).await;
                    if this.update(cx, |_, cx| cx.notify()).is_err() {
                        return;
                    }
                }
            }),
            scroll: ScrollHandle::new(),
            focus,
            safe,
        }
    }

    /// Reads the notes of another offer once, because they can be long.
    fn read_notes(&mut self, state: &State) {
        let Some(offer) = state.offer() else {
            return;
        };
        let is_known = self
            .notes
            .as_ref()
            .is_some_and(|(of, _)| Arc::ptr_eq(of, offer));
        if !is_known {
            self.notes = Some((Arc::clone(offer), Notes::of(offer)));
        }
    }

    /// Makes the button that only closes the window.
    fn closes(&self, name: Text) -> Button {
        let updating = self.updating.clone();
        button("leave", name)
            .track_focus(&self.safe)
            .on_click(move |_, window, cx| close(&updating, window, cx))
    }

    /// Makes a button that lets the updater do something.
    fn acts(
        &self,
        id: &'static str,
        name: Text,
        act: impl Fn(&dyn super::Updater) + 'static,
    ) -> Button {
        let updating = self.updating.clone();
        button(id, name).on_click(move |_, _, cx| updating.read(cx).act(&act))
    }

    /// Makes a button that says something about this version and closes the window.
    fn declines(
        &self,
        id: &'static str,
        name: Text,
        act: impl Fn(&dyn super::Updater) + 'static,
    ) -> Button {
        let updating = self.updating.clone();
        button(id, name).on_click(move |_, window, cx| {
            updating.read(cx).act(&act);
            close(&updating, window, cx);
        })
    }

    fn skip(&self) -> Button {
        self.declines("skip", Text::new("updates.skip"), |it| it.skip())
    }

    fn later(&self) -> Button {
        let later = self.declines("leave", Text::new("updates.later"), |it| {
            it.remind_later(SystemTime::now());
        });
        later.track_focus(&self.safe)
    }

    fn try_again(&self, step: Step, has_offer: bool) -> Button {
        let updating = self.updating.clone();
        button("try-again", Text::new("updates.try_again")).on_click(move |_, _, cx| {
            updating.update(cx, |updating, cx| {
                if has_offer && step != Step::Check {
                    updating.act(|it| it.download());
                } else {
                    updating.check(cx);
                }
            });
        })
    }

    /// Returns what stands at the bottom: words or a link first, and the buttons at the end.
    fn foot(&self, shown: &Shown<'_>, cx: &mut App) -> Div {
        let releases = || {
            let link = link("releases", Text::new("updates.all_releases"), RELEASES, cx);
            v_flex().items_start().child(link)
        };
        let close = Text::new("updates.close");
        match shown {
            Shown::Checking => row(None, vec![self.closes(close)], cx),
            Shown::Newest(_) | Shown::NothingHere => {
                row(Some(releases()), vec![self.closes(close)], cx)
            }
            Shown::Failed(step, problem, offer) => {
                let again = self.try_again(*step, offer.is_some());
                let has_more = match problem {
                    Some(problem) => words::says_more_in_the_log(problem),
                    None => true,
                };
                let log = has_more.then(show_log);
                let log = log.map(|button| v_flex().items_start().child(button));
                let buttons = match problem {
                    // Nothing changes before the next start.
                    None => vec![self.closes(close)],
                    Some(Problem::DoesNotStart(_)) => {
                        vec![self.closes(close), again, self.skip().primary()]
                    }
                    // The app does not install from there, and a person can.
                    Some(Problem::OutsideOfTheProfile(_)) => {
                        vec![self.closes(close), again, download(RELEASES.to_owned())]
                    }
                    Some(_) => vec![self.closes(close), again.primary()],
                };
                row(log, buttons, cx)
            }
            Shown::New(offer, foot) => match foot {
                Foot::Install => {
                    let install = self.acts("install", Text::new("updates.install"), |it| {
                        it.download();
                    });
                    let buttons = vec![self.skip(), self.later(), install.primary()];
                    row(Some(releases()), buttons, cx)
                }
                Foot::Download(address) => {
                    let words = v_flex().child(text("how", Text::new("updates.deb")));
                    let download = download((*address).to_owned());
                    row(Some(words), vec![self.skip(), self.later(), download], cx)
                }
                Foot::Elsewhere => {
                    let words = releases();
                    let words = v_flex()
                        .child(text("how", Text::new("updates.elsewhere")))
                        .child(words);
                    row(Some(words), vec![self.skip(), self.later()], cx)
                }
                Foot::Unmoved => {
                    let words = Text::new("updates.problem.not_in_applications");
                    let words = v_flex().child(text("how", words));
                    row(Some(words), vec![self.skip(), self.closes(close)], cx)
                }
                Foot::TooOld { oldest, present } => {
                    let version = offer.version.to_string();
                    let system = &self.updating.read(cx).system;
                    let words = system.too_old(&version, oldest, present);
                    let words = v_flex().child(text("how", words));
                    row(Some(words), vec![self.skip(), self.closes(close)], cx)
                }
                Foot::Loading(amount) => {
                    let part = words::percent(*amount);
                    let bar = bar(words::long_amount(*amount), part, cx);
                    let stop =
                        self.acts("stop-download", Text::new("updates.stop"), |it| it.stop());
                    // It stands far from "Install update", so that a double click there does not stop it.
                    let both = h_flex()
                        .flex_row_dir(cx)
                        .gap_4()
                        .child(div().flex_shrink_0().child(stop))
                        .child(bar.flex_1().min_w_0());
                    row(Some(both), Vec::new(), cx)
                }
                Foot::Preparing => {
                    let bar = bar(Text::new("updates.preparing").into(), None, cx);
                    row(Some(bar), Vec::new(), cx)
                }
                Foot::Ready => self.ready(offer, cx),
            },
        }
    }

    fn ready(&self, offer: &Offer, cx: &mut App) -> Div {
        let running = running(cx);
        let count = u64::try_from(running.len()).unwrap_or(u64::MAX);
        let muted = cx.theme().muted_foreground;
        let (says, what, name) = if running.is_empty() {
            let version = offer.version.to_string();
            (
                Text::new("updates.ready.title").with(&[("version", &version)]),
                Text::new("updates.ready.on_quit").into(),
                Text::new("updates.ready.restart").into(),
            )
        } else {
            (
                Text::new("updates.ready.running").count(count, &[]),
                SharedString::from(running.join(" ")),
                Text::new("updates.ready.end_and_restart").count(count, &[]),
            )
        };
        // The person hears why it is not the newest one.
        let newer = offer.newer.as_ref().and_then(|newer| match &newer.fits {
            Fits::Needs { oldest, present } => {
                let system = &self.updating.read(cx).system;
                Some(system.too_old(&newer.version.to_string(), oldest, present))
            }
            Fits::NoDownload => {
                let version = newer.version.to_string();
                Some(Text::new("updates.no_download").with(&[("version", &version)]))
            }
            _ => None,
        });
        let mark = (count > 0).then(|| {
            let icon = Icon::new(IconName::TriangleAlert).small().flex_shrink_0();
            icon.text_color(cx.theme().warning)
        });
        let words =
            v_flex()
                .child(
                    h_flex()
                        .flex_row_dir(cx)
                        .min_w_0()
                        .gap_2()
                        .children(mark)
                        .child(text("ready", says).font_semibold()),
                )
                .child(text("running", what).text_color(muted))
                .children((count > 0).then(|| {
                    text("on-quit", Text::new("updates.ready.or_on_quit")).text_color(muted)
                }))
                .children(cfg!(target_os = "macos").then(|| {
                    let words = Text::new("updates.ready.not_from_the_dock");
                    text("not-from-the-dock", words).text_color(muted)
                }))
                .children(newer.map(|says| text("newer", says).text_color(muted)));
        let leave = if count > 0 {
            self.later()
        } else {
            self.closes(Text::new("updates.close"))
        };
        let restarts = button("restart", name)
            .primary()
            .on_click(|_, _, cx| restart(cx));
        row(Some(words), vec![self.skip(), leave, restarts], cx)
    }
}

/// Puts words at the start and buttons at the end. In a narrow window the buttons go below.
fn row(words: Option<Div>, buttons: Vec<Button>, cx: &App) -> Div {
    h_flex()
        .flex_row_dir(cx)
        .flex_wrap()
        .flex_shrink_0()
        .gap_3()
        .px_5()
        .py_3()
        .border_t_1()
        .border_color(cx.theme().border)
        .child(match words {
            Some(words) => words
                .min_w_0()
                .flex_grow(1.)
                .flex_shrink(1.)
                .flex_basis(rems(14.)),
            None => div().flex_1(),
        })
        .when(!buttons.is_empty(), |row| {
            row.child(
                h_flex()
                    .flex_row_dir(cx)
                    .flex_wrap()
                    .max_w_full()
                    .gap_2()
                    .children(buttons),
            )
        })
}

/// Opens a page from our signed file, and nothing when that is no page.
fn open_somewhere(page: &str, cx: &App) {
    if let Some(address) = Address::new(page).filter(|_| is_page(page)) {
        open_address(&address, cx);
    }
}

/// Makes the button for a person who installs the new version by hand.
fn download(address: String) -> Button {
    button("download", Text::new("updates.download"))
        .primary()
        .on_click(move |_, _, cx| open_somewhere(&address, cx))
}

/// Makes the button for the folder with the log.
fn show_log() -> Button {
    button("show-log", Text::new("stopped.show_log")).on_click(|_, _, cx| {
        if let Some(logs) = tools::folders(cx).map(|folders| folders.logs().to_owned()) {
            messages::show_file(logs, cx);
        }
    })
}

/// Shows how far something is, or only that it goes on when nobody knows that.
fn bar(says: SharedString, part: Option<u8>, cx: &App) -> Div {
    let progress = Progress::new("progress")
        .xsmall()
        .color(cx.theme().success)
        .accessibility_label(says.clone());
    let progress = match part {
        Some(part) => progress.value(f32::from(part)),
        None => progress.loading(true),
    };
    v_flex().gap_2().child(text("doing", says)).child(progress)
}

/// Names what ends with a restart. GPUI draws a window again when something changes that it read here.
fn running(cx: &mut App) -> Vec<String> {
    let projects = projects::the(cx);
    let open = projects.read(cx).all();
    let named = open.filter_map(|project| {
        let project = project.read(cx);
        let text = match project.stage() {
            Stage::Playing(_) => Text::new("updates.running.game"),
            Stage::Building(_) => Text::new("updates.running.build"),
            _ => return None,
        };
        Some(text.with(&[("name", &project.name())]).to_string())
    });
    named.collect()
}

/// Shows what one version changed. The text comes from our signed file, and still it can do nothing: HTML
/// stays text, no picture is loaded, and only a click opens a page.
fn change(place: usize, change: &Note, cx: &App) -> AnyElement {
    let markdown = TextView::markdown(("changes", place), change.text.clone())
        .markdown_extensions(MarkdownExtensions::default().raw_html(false))
        // A heading here stands below the version, so it is no larger than the text.
        .style(TextViewStyle::default().heading_font_size(|_, size| size))
        .image_source(|_| ImageSource::Custom(Arc::new(|_, _| None)))
        .link(|link, _| is_page(&link.url).then(|| link.clone()))
        // The words of a link can say something else than the page that it opens.
        .link_tooltip(|page, window, cx| tip(page.clone()).build(window, cx))
        .on_link_click(|page, _, _, cx| open_somewhere(page, cx))
        .selectable(true);
    let heading = (!change.heading.is_empty()).then(|| {
        Label::new(change.heading.clone())
            .id(("day", place))
            .text_color(cx.theme().muted_foreground)
    });
    v_flex()
        .w_full()
        .min_w_0()
        .gap_3()
        .px_5()
        .py_4()
        .when(place > 0, |this| {
            this.border_t_1().border_color(cx.theme().border)
        })
        .child(
            h_flex()
                .flex_row_dir(cx)
                .flex_wrap()
                .gap_x_3()
                .child(
                    Label::new(change.version.to_string())
                        .id(("version", place))
                        .font_semibold(),
                )
                .children(heading),
        )
        .child(markdown)
        .into_any_element()
}

impl Render for UpdateWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let known = Known::by(self.updating.read(cx));
        self.read_notes(&known.state);
        let shown = Shown::of(&known);
        let heading = Heading::of(&shown, known.keeper, cx);
        let title = heading.title.clone();
        let mut heading = Some(heading.draw(cx).into_any_element());
        let is_low = window.viewport_size().height < LOW.to_pixels(window.rem_size());
        let body = match &shown {
            Shown::New(offer, _) if !offer.changes.is_empty() => {
                let notes = self.notes.as_ref().map(|(_, notes)| notes);
                let changes = notes.into_iter().flat_map(|notes| &notes.all);
                let changes = changes.enumerate();
                let changes = changes.map(|(place, one)| change(place, one, cx));
                let first = heading.take_if(|_| is_low);
                let mut parts = first.into_iter().chain(changes).collect::<Vec<_>>();
                if notes.is_some_and(|notes| notes.are_cut) {
                    parts.push(the_rest(cx));
                }
                let changes = reading::text("changes", &self.scroll, parts);
                Some(
                    v_flex()
                        .min_h_0()
                        .when(!is_low, Styled::border_t_1)
                        .border_color(cx.theme().border)
                        .child(changes)
                        .into_any_element(),
                )
            }
            Shown::Failed(_, problem, offer) => {
                let why = why(*problem, *offer, cx);
                // The path of a folder can be long, and the buttons stay in sight.
                let first = heading.take_if(|_| is_low);
                Some(match first {
                    Some(first) => v_flex()
                        .min_h_0()
                        .child(reading::text("changes", &self.scroll, vec![first, why]))
                        .into_any_element(),
                    None => why,
                })
            }
            _ => None,
        };
        let foot = self.foot(&shown, cx);
        reading::scrolls_with_keys(v_flex(), &self.scroll)
            .id("update-window")
            .test_support()
            // The dialog of GPUI Kit 1.2.0 takes its name only from a title without a mark.
            .role(Role::Group)
            .aria_label(title)
            .track_focus(&self.focus)
            .w_full()
            .min_h_0()
            .text_normal()
            .children(heading)
            .children(body)
            .child(foot)
    }
}

/// Leads to the page with everything, below notes that are too long.
fn the_rest(cx: &App) -> AnyElement {
    v_flex()
        .items_start()
        .px_5()
        .pb_4()
        .gap_1()
        .child(text("cut", Text::new("updates.notes_are_cut")))
        .child(link(
            "all-notes",
            Text::new("updates.all_releases"),
            RELEASES,
            cx,
        ))
        .into_any_element()
}

/// Says what went wrong and what helps.
fn why(problem: Option<&Problem>, offer: Option<&Offer>, cx: &App) -> AnyElement {
    let words = match problem {
        // Somebody can attack a person this way, so the words lead to who has to know it.
        Some(Problem::NotTrusted(_)) => {
            let words = Text::new("updates.problem.not_trusted").with(&[("page", SECURITY)]);
            TextView::markdown("why", words)
                .on_link_click(|_, _, _, cx| open_page(SECURITY, cx))
                .into_any_element()
        }
        Some(problem) => match words::about_a_folder(problem) {
            Some((what, folder, way)) => v_flex()
                .gap_2()
                .child(text("why", what))
                .child(path("folder", projects::folder_words(folder, cx), cx))
                .child(text("way", way))
                .into_any_element(),
            None => text("why", words::problem(problem, offer)).into_any_element(),
        },
        None => text("why", Text::new("updates.problem.not_known")).into_any_element(),
    };
    let words = v_flex().flex_1().min_w_0().child(words);
    // It stands below the words of the heading, and not below its mark.
    h_flex()
        .flex_row_dir(cx)
        .items_start()
        .px_5()
        .pb_5()
        .gap_3()
        .child(div().flex_shrink_0().w(MARK))
        .child(words)
        .into_any_element()
}
