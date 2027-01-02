// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Messages of the app itself, one at a time.
//!
//! Each [`Topic`] has at most one message. The most important one stands in the main window,
//! and the next one comes when a person closes it, so a bad start never becomes a wall of
//! messages. A message stays until it is closed or no longer true.

mod card;
#[cfg(test)]
pub(crate) mod tests;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Instant;

use gpui_kit::component::WindowExt;
use gpui_kit::component::notification::NotificationType;
use gpui_kit::{
    AnyElement, AnyWindowHandle, App, Context, FocusHandle, Global, ScrollHandle, SharedString,
    Subscription, WeakFocusHandle, Window, WindowId,
};

use crate::language::Text;
use crate::tasks;
use crate::window::questions;

pub(crate) use card::{add_items, button};

/// What a message is about, the most important first.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum Topic {
    /// A choice of the person could not be saved.
    NotSaved,
    LayoutNotSaved,
    /// A scene did not take an edit.
    NotChanged,
    /// The file of a scene went to the trash, or did not do what a person wanted.
    SceneFile,
    /// A part of the app stopped, and the rest goes on.
    PartStopped,
    /// No other program can start, so nothing can be checked or built.
    NoPrograms,
    /// The app asks about a project again next time.
    TrustNotKept,
    /// Something in a settings file does not count.
    Settings,
    /// A part of the app could not start.
    Start,
    /// Programs of the last run still run.
    Leftovers,
    /// Programs do not get everything that they get in a terminal.
    Environment,
    /// A thing did not get into the scene.
    NotAdded,
    /// The list of projects could not be saved.
    RecentNotKept,
    /// The app stopped unexpectedly before this start.
    Stopped,
}

/// Makes words while they are drawn, so that they follow the language.
pub(crate) type Words = Rc<dyn Fn() -> SharedString>;

/// Makes [`Words`] of a text without values.
pub(crate) fn words(text: Text) -> Words {
    Rc::new(move || text.into())
}

/// Something that a button does.
pub(crate) type Act = Rc<dyn Fn(&mut App)>;

/// A button of a message, beside the one that closes it.
pub(crate) struct Offer {
    /// The permanent name of the button.
    pub(crate) id: &'static str,
    pub(crate) name: Text,
    pub(crate) act: Act,
}

/// One message: what happened, and what a person can do.
pub(crate) struct Message {
    pub(crate) topic: Topic,
    pub(crate) kind: NotificationType,
    pub(crate) title: Words,
    pub(crate) lines: Vec<Words>,
    pub(crate) offers: Vec<Offer>,
    /// Runs when a person closes the message, and not when it is no longer true.
    pub(crate) on_close: Option<Act>,
}

/// The messages that nobody closed yet.
#[derive(Default)]
struct Board {
    /// The windows that can show them. The newest one does.
    places: Vec<Showing>,
    open: BTreeMap<Topic, Rc<Message>>,
    /// The message that is there now, and its window.
    shown: Option<Shown>,
}

/// The message that a person sees.
struct Shown {
    window: WindowId,
    message: Rc<Message>,
    since: Instant,
}

/// A window that can show a message.
struct Showing {
    window: AnyWindowHandle,
    /// Has the focus inside it while a person uses the card with the keyboard.
    card: FocusHandle,
    /// What had the focus before the card.
    work: WeakFocusHandle,
    /// Is around everything in the window.
    home: WeakFocusHandle,
    /// Whether the list around the card is out of the order of the Tab key.
    list_is_skipped: bool,
    /// The window draws the message itself, below its content, where it covers nothing.
    beside: Option<ScrollHandle>,
}

impl Board {
    fn place(&mut self, window: WindowId) -> Option<&mut Showing> {
        let mut places = self.places.iter_mut();
        places.find(|place| place.window.window_id() == window)
    }
}

impl Global for Board {}

/// The one card that shows the first message.
struct Card;

/// Lets a window show the messages, also those from before it opened.
///
/// `home` is around everything in the window. A closed message gives the focus back to the
/// part of it that had it, or to `home` when that part is gone.
pub(crate) fn show_in<V: 'static>(
    home: &FocusHandle,
    window: &mut Window,
    cx: &mut Context<V>,
) -> Subscription {
    add_place(home, None, window, cx)
}

/// Lets a window show messages below its content, with [`beside`], so that no button is covered.
pub(crate) fn show_beside<V: 'static>(
    home: &FocusHandle,
    window: &mut Window,
    cx: &mut Context<V>,
) -> Subscription {
    add_place(home, Some(ScrollHandle::new()), window, cx)
}

fn add_place<V: 'static>(
    home: &FocusHandle,
    beside: Option<ScrollHandle>,
    window: &mut Window,
    cx: &mut Context<V>,
) -> Subscription {
    let (window_id, place) = (
        window.window_handle().window_id(),
        Showing {
            window: window.window_handle(),
            card: cx.focus_handle(),
            work: home.downgrade(),
            home: home.downgrade(),
            list_is_skipped: false,
            beside,
        },
    );
    cx.default_global::<Board>().places.push(place);
    // The window is still being made.
    cx.defer(refresh);
    cx.on_focus_out(home, window, move |_, left, _, cx| {
        if let Some(place) = cx.default_global::<Board>().place(window_id) {
            place.work = left.blurred;
        }
    })
}

/// Shows a message, in place of an earlier one about the same topic.
pub(crate) fn show(message: Message, cx: &mut App) {
    let board = cx.default_global::<Board>();
    let topic = message.topic;
    let is_error = |it: &Rc<Message>| matches!(it.kind, NotificationType::Error);
    let is_open = board.open.get(&topic).is_some_and(is_error);
    if is_open && topic == Topic::SceneFile && matches!(message.kind, NotificationType::Info) {
        // That one file went to the trash matters less than that another one did not, until the person closes that.
        return;
    }
    board.open.insert(topic, Rc::new(message));
    cx.defer(refresh);
}

/// Takes away a message that is no longer true.
pub(crate) fn withdraw(topic: Topic, cx: &mut App) {
    if cx.default_global::<Board>().open.remove(&topic).is_some() {
        cx.defer(refresh);
    }
}

/// Looks again where a message can stand, after a window closed or a dialog came or went.
pub(crate) fn look_for_a_place(cx: &mut App) {
    if cx.has_global::<Board>() {
        cx.defer(refresh);
    }
}

/// Closes a message, as a person asked.
fn close(message: &Rc<Message>, cx: &mut App) {
    let open = &mut cx.default_global::<Board>().open;
    // Its place may have a newer message already.
    if open
        .get(&message.topic)
        .is_some_and(|current| Rc::ptr_eq(current, message))
    {
        open.remove(&message.topic);
        if let Some(on_close) = &message.on_close {
            on_close(cx);
        }
        cx.defer(refresh);
    }
}

/// Draws the message that this window has to show, for a window that called [`show_beside`].
pub(crate) fn beside(window: &Window, cx: &App) -> Option<AnyElement> {
    let id = window.window_handle().window_id();
    let board = cx.try_global::<Board>()?;
    let message = &board
        .shown
        .as_ref()
        .filter(|shown| shown.window == id)?
        .message;
    let mut places = board.places.iter();
    let place = places.find(|place| place.window.window_id() == id)?;
    Some(card::beside(message, place.beside.as_ref()?, window, cx))
}

/// Returns what has the focus inside it while a person uses the card of a window.
fn card_in(window: &Window, cx: &App) -> Option<FocusHandle> {
    let id = window.window_handle().window_id();
    let mut places = cx.try_global::<Board>()?.places.iter();
    let place = places.find(|place| place.window.window_id() == id)?;
    Some(place.card.clone())
}

/// Whether a press of the mouse at this moment comes before a person could read the message.
fn is_early(window: &Window, cx: &mut App) -> bool {
    let id = window.window_handle().window_id();
    let shown = cx.default_global::<Board>().shown.as_ref();
    let since = shown.filter(|it| it.window == id).map(|it| it.since);
    since.is_some_and(|since| questions::is_too_new(since, window, cx))
}

/// Whether a key at this moment is for a message that a person could not read yet, because the one before it just
/// closed.
pub(crate) fn is_early_for_keys(window: &Window, cx: &mut App) -> bool {
    card_in(window, cx).is_some_and(|card| card.contains_focused(window, cx))
        && is_early(window, cx)
}

/// Returns how many messages wait behind the first one.
fn waiting(cx: &App) -> usize {
    let open = cx.try_global::<Board>().map_or(0, |board| board.open.len());
    open.saturating_sub(1)
}

/// Brings the windows up to date with the board.
fn refresh(cx: &mut App) {
    let open: Vec<_> = cx
        .windows()
        .iter()
        .map(AnyWindowHandle::window_id)
        .collect();
    let now = cx.background_executor().now();
    let board = cx.default_global::<Board>();
    board
        .places
        .retain(|place| open.contains(&place.window.window_id()));
    let first = board.open.values().next();
    let shown = board.shown.as_ref();
    let shown = shown.filter(|shown| first.is_some_and(|first| Rc::ptr_eq(first, &shown.message)));
    let now_in = shown.map(|shown| shown.window);
    let windows = board.places.iter();
    let windows: Vec<_> = windows
        .map(|place| (place.window, place.beside.is_some()))
        .collect();
    // In a small window a card would cover the buttons of a dialog, so it goes to a window without one, or waits until the
    // dialog is gone. What went wrong in a dialog that stays open is said in that dialog.
    let mut is_free = |(window, is_beside): &(AnyWindowHandle, bool)| {
        let has_dialog = window.update(cx, |_, window, cx| window.has_active_dialog(cx));
        *is_beside || !has_dialog.unwrap_or(false)
    };
    // One that a person reads stays where it is, because a click for its button can be on its way.
    let now_in = now_in.and_then(|now_in| {
        let at = windows.iter().position(|it| it.0.window_id() == now_in)?;
        windows.get(at).is_some_and(&mut is_free).then_some(at)
    });
    let free = now_in.or_else(|| windows.iter().rposition(is_free));
    let waits = free.is_none();
    let board = cx.default_global::<Board>();
    let place = free.and_then(|at| board.places.get(at));
    let Some(place) = place.or(board.places.last()) else {
        return;
    };
    let (window, id) = (place.window, place.window.window_id());
    let card = place.card.clone();
    let (work, home) = (place.work.clone(), place.home.clone());
    let is_beside = place.beside.is_some();
    let first = board.open.values().next().filter(|_| !waits).cloned();
    let before = board.shown.take();
    let is_same = |before: &Shown, first: &Rc<Message>| {
        before.window == id && Rc::ptr_eq(&before.message, first)
    };
    board.shown = first.clone().map(|message| Shown {
        window: id,
        since: before
            .as_ref()
            .filter(|before| is_same(before, &message))
            .map_or(now, |before| before.since),
        message,
    });
    let old = before.as_ref().map(|before| before.window);
    if let Some(old) = old.filter(|old| *old != id)
        && let Some(old) = board.place(old).map(|place| place.window)
    {
        // NOTE: no specification governs this: our own design. A window that closes at this
        // moment takes its card with it.
        drop(old.update(cx, |_, window, cx| {
            window.remove_notification::<Card>(cx);
            window.refresh();
        }));
    }
    let before = before.filter(|before| before.window == id);
    let same = match (&first, &before) {
        (None, None) => return,
        (Some(first), Some(before)) => is_same(before, first),
        (Some(_), None) | (None, Some(_)) => false,
    };
    // NOTE: no specification governs this: our own design. A window that closes at this moment
    // hands the message on.
    drop(window.update(cx, |_, window, cx| {
        if !same
            && card.contains_focused(window, cx)
            // GPUI would look for another place near the card, where the shortcuts of the window do not work.
            && let Some(work) = (work.upgrade())
                .filter(|work| work.is_rendered(window))
                .or_else(|| home.upgrade())
        {
            work.focus(window, cx);
        }
        match first {
            // Only the number of the waiting ones changed.
            Some(_) if same => window.refresh(),
            _ if is_beside => window.refresh(),
            Some(message) => window.push_notification(card::card(message), cx),
            None => window.remove_notification::<Card>(cx),
        }
    }));
}

/// Takes the list around the card out of the order of the Tab key.
///
/// GPUI Kit makes the list a stop, to spread several notifications out. Here it has one card,
/// so a person would only see the focus disappear. It keeps its handle to itself, but it is
/// the stop before the buttons of the card. Call it after the card was drawn. No frame is
/// drawn while the focus goes there and back.
fn skip_the_list(window: &mut Window, cx: &mut App) {
    let id = window.window_handle().window_id();
    let Some(place) = cx.default_global::<Board>().place(id) else {
        return;
    };
    let card = place.card.clone();
    if place.list_is_skipped || !card.is_rendered(window) {
        return;
    }
    place.list_is_skipped = true;
    let before = window.focused(cx);
    card.focus(window, cx);
    window.focus_prev(cx);
    let found = window.focused(cx);
    match before {
        Some(before) => before.focus(window, cx),
        None => window.blur(cx),
    }
    if let Some(found) = found.filter(|found| *found != card && found.contains(&card, window)) {
        // Every handle of the list shares this.
        drop(found.tab_stop(false));
        window.refresh();
    }
}

/// Shows a path in the file manager.
type ShowFile = Rc<dyn Fn(&Path, &mut App)>;

/// Stands in for the file manager of the system, which a test cannot open.
struct FileManager(ShowFile);

impl Global for FileManager {}

/// Shows a file in the file manager, or its folder when it is gone.
pub(crate) fn show_file(file: PathBuf, cx: &mut App) {
    let find = move || {
        let mut above = file.ancestors();
        above.find(|place| place.exists()).map(Path::to_owned)
    };
    let found = tasks::on_own_thread("file", find, cx);
    let task = cx.spawn(async move |cx| {
        if let Some(place) = found.await {
            cx.update(|cx| {
                let manager = cx
                    .try_global::<FileManager>()
                    .map(|manager| Rc::clone(&manager.0));
                match manager {
                    Some(show) => show(&place, cx),
                    None => wrensmith_ui_open::show_in_folder(&place, cx),
                }
            });
        }
    });
    tasks::keep(task, cx);
}
